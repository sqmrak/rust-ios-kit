// the firmware bundle that xpwn's ipsw and powdersn0w read, field for field as
// ipsw_prepare_bundle of the original script writes it
use crate::error::{Error, Result};
use crate::keys::Keys;
use crate::plist::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Plain,
    // daibutsu ramdisk, ios 7 and 8
    Daibutsu,
    // ios 3.x and 4.0, iboot and kernel patches included
    Old,
    // the two halves of a powdersn0w restore
    Base,
    Target,
}

#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    pub role: Role,
    pub product: &'a str,
    pub model: &'a str,
    pub proc: u8,
    // of the ipsw this bundle describes, the base one for Role::Base
    pub version: &'a str,
    pub build: &'a str,
    // of the restore as a whole
    pub target_version: &'a str,
    pub target_build: &'a str,
    pub base_build: &'a str,
    pub latest_version: &'a str,
    pub ipsw_name: &'a str,
    pub keys: &'a Keys,
    // BuildIdentities.0.Manifest of the ipsw, absent on the oldest ones
    pub manifest: Option<&'a Value>,
    // RestoreRamDisks.User and SystemRestoreImages.User of Restore.plist
    pub ramdisk: &'a str,
    pub rootfs: &'a str,
    pub root_size: u32,
    pub sha1: &'a str,
    pub jailbreak: bool,
    pub hacktivate: bool,
    // hacktivation by data_ark.plist, no lockdownd patch
    pub hacktivate_data: bool,
    pub powdersn0w: bool,
    pub beta: bool,
    pub other: bool,
    pub old_bootrom: bool,
    pub drav6: bool,
    // file names in resources/firmware/FirmwareBundles/Down_<product>_<version>_<build>.bundle
    pub patches: Option<&'a [String]>,
}

#[derive(Debug)]
pub struct Bundle {
    pub name: String,
    pub info: Value,
    // lines appended to the all_flash manifest of the bundle
    pub manifest_lines: Vec<String>,
    pub copy_patches: bool,
}

pub fn major(version: &str) -> u32 {
    version.split('.').next().and_then(|part| part.parse().ok()).unwrap_or(0)
}

fn text(value: impl Into<String>) -> Value {
    Value::String(value.into())
}

fn dict(entries: Vec<(&str, Value)>) -> Value {
    Value::Dict(entries.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
}

const COMMCENTER: &str = "System/Library/Frameworks/CoreTelephony.framework/Support/CommCenter";

// the cdma iphone 4 keeps the ios 7 baseband, without the patch ios 4.2 cannot activate
pub fn commcenter_patch(product: &str, version: &str, build: &str, other: bool) -> Option<&'static str> {
    let needed = product == "iPhone3,3" && version.starts_with("4.2") && !other;
    let patch = if matches!(build, "8E200" | "8E303") {
        "CommCenter.n92.8E200.patch"
    } else {
        "CommCenter.n92.8E401.patch"
    };
    needed.then_some(patch)
}

pub fn root_size_of_old_systems(product: &str, proc: u8) -> u32 {
    if product == "iPod2,1" {
        450
    } else if proc == 1 {
        420
    } else {
        750
    }
}

fn manifest_name(input: &Input, component: &str) -> Option<String> {
    let path = input.manifest?.path(&format!("{component}.Info.Path"))?.as_str()?;
    path.rsplit('/').next().map(str::to_string)
}

fn component_name(input: &Input, manifest_component: &str, image: &str) -> String {
    let name = manifest_name(input, manifest_component)
        .or_else(|| input.keys.get(image).map(|key| key.filename.clone()))
        .unwrap_or_default();
    // the key pages list root file systems as name.dmg.encrypted
    match name.find(".dmg") {
        Some(at) => name[..at + 4].to_string(),
        None => name,
    }
}

fn all_flash(model: &str) -> String {
    format!("Firmware/all_flash/all_flash.{model}ap.production")
}

fn has_patch(input: &Input, name: &str) -> bool {
    input.patches.is_some_and(|list| list.iter().any(|item| item == name))
}

// one entry of Firmware or FirmwarePatches
fn key_entry(input: &Input, component: &str) -> (String, Value) {
    let image = match component {
        "KernelCache" | "RestoreKernelCache" => "Kernelcache",
        "RestoreDeviceTree" => "DeviceTree",
        "WTF2" => "WTF2",
        other => other,
    };
    let manifest_component = if component == "RestoreRamdisk" { "RestoreRamDisk" } else { component };
    let mut name = component_name(input, manifest_component, image);
    let key = input.keys.get(image);
    let iv = key.map(|k| k.iv.clone()).unwrap_or_default();
    let secret = key.map(|k| k.key.clone()).unwrap_or_default();
    let model = input.model;

    if component.starts_with("iB") && name.is_empty() {
        let extension = if component == "iBoot" { "img3" } else { "dfu" };
        let board = if major(input.version) >= 8 { model.to_string() } else { format!("{model}ap") };
        name = format!("{image}.{board}.RELEASE.{extension}");
    }

    let mut out: Vec<(&str, Value)> = Vec::new();
    let keys = |out: &mut Vec<(&str, Value)>| {
        out.push(("IV", text(&iv)));
        out.push(("Key", text(&secret)));
    };
    let mut title = component;
    match component {
        "iBSS" | "iBEC" => {
            out.push(("File", text(format!("Firmware/dfu/{name}"))));
            if !iv.is_empty() && !secret.is_empty() {
                keys(&mut out);
            }
            let with_ap = format!("{component}.{model}ap.RELEASE.patch");
            let plain = format!("{component}.{model}.RELEASE.patch");
            if input.powdersn0w {
                out.push(("Patch", Value::Bool(true)));
            } else if has_patch(input, &with_ap) {
                out.push(("Patch", text(with_ap)));
            } else if has_patch(input, &plain) {
                out.push(("Patch", text(plain)));
            }
        }
        "iBoot" => {
            out.push(("File", text(format!("{}/{name}", all_flash(model)))));
            keys(&mut out);
            out.push(("Patch", text(format!("iBoot.{model}ap.RELEASE.patch"))));
        }
        "RestoreRamdisk" => {
            title = "Restore Ramdisk";
            if name.is_empty() {
                name = input.ramdisk.to_string();
            }
            out.push(("File", text(name)));
            keys(&mut out);
        }
        "RestoreDeviceTree" => {
            if name.is_empty() {
                name = format!("DeviceTree.{model}ap.img3");
            }
            out.push(("File", text(format!("{}/{name}", all_flash(model)))));
            keys(&mut out);
            out.push(("DecryptPath", text(format!("Downgrade/{component}"))));
        }
        "RestoreKernelCache" => {
            out.push(("File", text(name)));
            keys(&mut out);
            out.push(("DecryptPath", text(format!("Downgrade/{component}"))));
        }
        "KernelCache" => {
            out.push(("File", text(name)));
            keys(&mut out);
            if input.powdersn0w {
                out.push(("Patch", Value::Bool(true)));
            } else if has_patch(input, "kernelcache.release.patch") {
                out.push(("Patch", text("kernelcache.release.patch")));
            }
        }
        "LLB" => {
            let file = format!("LLB.{model}ap.RELEASE");
            out.push(("File", text(format!("{}/{file}.img3", all_flash(model)))));
            out.push(("Patch", text(format!("{file}.patch"))));
        }
        _ => {
            title = "WTF 2";
            out.push(("File", text("Firmware/dfu/WTF.s5l8900xall.RELEASE.dfu")));
            out.push(("Patch", text("WTF.s5l8900xall.RELEASE.patch")));
        }
    }
    if input.role != Role::Old {
        out.push(("Decrypt", Value::Bool(true)));
    }
    (title.to_string(), dict(out))
}

// one entry of FirmwarePath (base) or FirmwareReplace (target)
fn path_entry(input: &Input, component: &str, lines: &mut Vec<String>) -> Result<(String, Value)> {
    let image = match component {
        "BatteryPlugin" => "GlyphPlugin",
        "NewAppleLogo" => "AppleLogo",
        "NewRecoveryMode" => "RecoveryMode",
        "NewiBoot" => "iBoot",
        other => other,
    };
    let manifest_component = if image == "GlyphPlugin" { "BatteryPlugin" } else { image };
    let name = if image == "manifest" { String::new() } else { component_name(input, manifest_component, image) };
    if name.is_empty() && image != "manifest" {
        return Err(Error::new(format!("the firmware keys have no {image}"))
            .hint("* Check The Apple Wiki or your key source"));
    }

    let mut file = format!("{}/", all_flash(input.model));
    if input.role == Role::Target {
        match component {
            "AppleLogo" | "RecoveryMode" => {
                let renamed = if component == "AppleLogo" {
                    name.replacen("applelogo", "applelogo7", 1)
                } else {
                    name.replacen("recoverymode", "recoverymode7", 1)
                };
                file.push_str(&renamed);
                lines.push(renamed);
            }
            "NewiBoot" => {
                if input.product != "iPad1,1" {
                    let renamed = name.replacen("iBoot", "iBoot2", 1);
                    file.push_str(&renamed);
                    lines.push(renamed);
                }
            }
            "manifest" => file.push_str("manifest"),
            _ => file.push_str(&name),
        }
    } else {
        file.push_str(&name);
    }

    let mut out = vec![("File", text(file))];
    if component == "NewiBoot" {
        let key = input.keys.get("iBoot");
        out.push(("IV", text(key.map(|k| k.iv.clone()).unwrap_or_default())));
        out.push(("Key", text(key.map(|k| k.key.clone()).unwrap_or_default())));
    } else if component == "manifest" {
        out.push(("manifest", text("manifest")));
    }
    Ok((component.to_string(), dict(out)))
}

pub fn powder_exploit(product: &str, model: &str, base_build: &str, drav6: bool) -> String {
    let board = match product {
        _ if drav6 => model,
        "iPhone5,1" | "iPhone5,2" => "iphone5",
        "iPhone5,3" | "iPhone5,4" => "iphone5b",
        "iPad2,1" | "iPad2,2" | "iPad2,3" => "ipad2",
        "iPad2,5" | "iPad2,6" | "iPad2,7" => "ipad2b",
        "iPad3,1" | "iPad3,2" | "iPad3,3" => "ipad3",
        "iPad3,4" | "iPad3,5" | "iPad3,6" => "ipad3b",
        _ => model,
    };
    let build = if base_build.starts_with("11A") || base_build.starts_with("11B") {
        "11B554a"
    } else if base_build.starts_with("10") {
        base_build
    } else if base_build.starts_with("9B") {
        "9B206"
    } else if base_build.starts_with("9A") {
        "9A405"
    } else {
        "11D257"
    };
    format!("src/target/{board}/{build}/exploit")
}

// FirmwareBundles/config.plist, none for the roles that reuse an existing one
pub fn config(
    role: Role,
    version: &str,
    jailbreak: bool,
    verbose: bool,
    extra_args: Option<&str>,
    powdersn0w: bool,
) -> Option<Value> {
    let (filesystem, preferences) = match role {
        Role::Base => return None,
        Role::Target => (jailbreak && matches!(major(version), 6 | 8 | 9), true),
        _ => (false, jailbreak),
    };
    let extra = extra_args.map(str::trim).filter(|args| !args.is_empty());
    let mut bootargs = String::from(if verbose { "pio-error=0 -v" } else { "pio-error=0" });
    if let Some(extra) = extra {
        bootargs.push(' ');
        bootargs.push_str(extra);
    }
    Some(dict(vec![
        ("FilesystemJailbreak", Value::Bool(filesystem)),
        ("needPref", Value::Bool(preferences)),
        (
            "iBootPatches",
            dict(vec![
                ("debugEnabled", Value::Bool(false)),
                // powdersn0w images take them from the patched iboot unless the file system is patched
                ("bootArgsInjection", Value::Bool((verbose || extra.is_some()) && (!powdersn0w || filesystem))),
                ("bootArgsString", text(bootargs)),
            ]),
        ),
    ]))
}

pub fn generate(input: &Input) -> Result<Bundle> {
    let role = input.role;
    let model = input.model;
    let mut name = String::new();
    if role == Role::Base {
        name.push_str("BASE_");
    }
    let resources = if input.powdersn0w { None } else { input.patches };
    if resources.is_some() {
        name.push_str("Down_");
    }
    name.push_str(&format!("{}_{}_{}.bundle", input.product, input.version, input.build));

    let mut lines = Vec::new();
    let mut copy_patches = false;
    let mut needs_beta_patch = false;
    let mut options = String::from("/usr/local/share/restore/options");
    if major(input.target_version) >= 5 || (input.product == "iPad1,1" && major(input.target_version) == 4) {
        options.push('.');
        options.push_str(model);
    }
    options.push_str(".plist");

    let mut info: Vec<(&str, Value)> = vec![
        ("Filename", text(input.ipsw_name)),
        ("RootFilesystem", text(input.rootfs)),
        ("RootFilesystemKey", text(&input.keys.require("RootFS")?.key)),
        ("RootFilesystemSize", Value::Integer(i64::from(input.root_size))),
        ("RamdiskOptionsPath", text(options)),
        ("SHA1", text(input.sha1)),
    ];

    match role {
        Role::Base => {
            let exploit = powder_exploit(input.product, model, input.base_build, input.drav6);
            info.push(("RamdiskExploit", dict(vec![("exploit", text(exploit)), ("inject", text("partition"))])));
        }
        Role::Target => {
            let mut package = vec![("bootstrap", text(""))];
            if matches!(major(input.version), 8 | 9) {
                package.push(("package", text("src/ios9.tar")));
            }
            info.push(("FilesystemPackage", dict(package)));
            let ios = if input.jailbreak {
                format!("ios{}", &input.version[..input.version.len().min(1)])
            } else {
                "ios".to_string()
            };
            info.push(("RamdiskPackage", dict(vec![("package", text("src/bin.tar")), ("ios", text(ios))])));
        }
        _ if input.powdersn0w => {
            info.push(("FilesystemPackage", dict(vec![])));
            info.push(("RamdiskPackage", dict(vec![])));
        }
        _ if input.beta => {
            copy_patches = resources.is_some();
            needs_beta_patch = true;
            info.push(("RamdiskPatches", dict(vec![])));
        }
        _ if resources.is_some() && has_patch(input, "asr.patch") => {
            copy_patches = true;
            let file = |file: &str, patch: &str| dict(vec![("File", text(file)), ("Patch", text(patch))]);
            let mut patches = vec![("asr", file("usr/sbin/asr", "asr.patch"))];
            if has_patch(input, "restoredexternal.patch") {
                patches.push(("restoredexternal", file("usr/local/bin/restored_external", "restoredexternal.patch")));
            }
            info.push(("RamdiskPatches", dict(patches)));
        }
        _ if resources.is_some() => {
            copy_patches = true;
            info.push(("RamdiskPatches", dict(vec![])));
        }
        _ => {}
    }

    let patch = |file: &str, patch: &str| {
        Value::Array(vec![dict(vec![("Action", text("Patch")), ("File", text(file)), ("Patch", text(patch))])])
    };
    let mut filesystem = Vec::new();
    if input.hacktivate && !input.hacktivate_data {
        filesystem.push(("Hacktivation", patch("usr/libexec/lockdownd", "lockdownd.patch")));
    }
    if commcenter_patch(input.product, input.version, input.build, input.other).is_some() {
        filesystem.push(("CommCenter", patch(COMMCENTER, "CommCenter.patch")));
    }
    // ipsw crashes when the key is missing
    info.push(("FilesystemPatches", dict(filesystem)));

    let entries = |components: &[&str]| {
        Value::Dict(components.iter().map(|component| key_entry(input, component)).collect())
    };
    let version = input.version;
    if role == Role::Base {
        info.push(("Firmware", dict(vec![])));
    } else if role == Role::Target && major(version) == 4 {
        info.push(("Firmware", entries(&["iBSS", "RestoreDeviceTree", "RestoreKernelCache", "RestoreRamdisk"])));
    } else if needs_beta_patch {
        info.push(("FirmwarePatches", entries(&["RestoreDeviceTree", "RestoreKernelCache", "RestoreRamdisk"])));
    } else {
        let target = major(input.target_version);
        let mut list = vec!["iBSS"];
        // ios 4 and lower need no ibec patch, except on the ipad
        if !matches!(major(version), 3 | 4) || input.product == "iPad1,1" || input.product.starts_with("iPad2") {
            list.push("iBEC");
        }
        if target >= 3 {
            list.push("RestoreDeviceTree");
        }
        if role == Role::Target {
            list.push(if matches!(major(version), 5 | 7) { "RestoreKernelCache" } else { "KernelCache" });
        } else if !((input.product == "iPhone2,1" && !input.other)
            || input.old_bootrom
            || input.target_version == "8.4.4"
            || input.target_version.starts_with("3.0"))
            && target >= 3
        {
            list.push("RestoreKernelCache");
        }
        list.push("RestoreRamdisk");
        if role == Role::Old {
            if input.old_bootrom {
                list.extend(["iBoot", "KernelCache"]);
            } else if input.product == "iPod2,1" && input.target_version == "3.1.3" {
            } else if input.proc == 1 {
                if input.target_version.starts_with("3.1") || target == 4 {
                    list.push("KernelCache");
                }
                if target == 3 {
                    list.extend(["iBoot", "LLB"]);
                }
                if target <= 3 {
                    list.push("WTF2");
                }
            } else if input.target_version != input.latest_version && input.target_version != "4.1" {
                list.push("iBoot");
                if !input.target_version.starts_with("3.0") {
                    list.push("KernelCache");
                }
            }
        }
        info.push((if input.powdersn0w { "Firmware" } else { "FirmwarePatches" }, entries(&list)));
    }

    let replaced: &[&str] = match role {
        Role::Base => &[
            "AppleLogo", "BatteryCharging0", "BatteryCharging1", "BatteryFull", "BatteryLow0", "BatteryLow1",
            "BatteryPlugin", "RecoveryMode", "LLB", "iBoot",
        ],
        Role::Target => &[
            "AppleLogo", "NewAppleLogo", "BatteryCharging0", "BatteryCharging1", "BatteryFull",
            "BatteryLow0", "BatteryLow1", "BatteryPlugin", "RecoveryMode", "NewRecoveryMode", "LLB", "iBoot",
            "NewiBoot", "manifest",
        ],
        _ => &[],
    };
    if !replaced.is_empty() {
        let mut out = Vec::new();
        for component in replaced {
            out.push(path_entry(input, component, &mut lines)?);
        }
        let key = if role == Role::Base { "FirmwarePath" } else { "FirmwareReplace" };
        info.push((key, Value::Dict(out)));
    }

    if role == Role::Daibutsu {
        let key = if input.powdersn0w { "RamdiskPackage2" } else { "RamdiskPackage" };
        info.retain(|(existing, _)| *existing != key);
        info.push((key, text("./bin.tar")));
        info.push(("RamdiskReboot", text("./reboot.sh")));
        info.push(("UntetherPath", text("./untether.tar")));
        let mut board = model.to_string();
        if let Some(first) = board.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        info.push(("hwmodel", text(board)));
    }

    Ok(Bundle { name, info: dict(info), manifest_lines: lines, copy_patches })
}
