// tethered restore and boot of a12 and a13 devices after usbliter8, a port of
// resources/modules/a12a13.sh, which is based on surrealra1n by pwnerblu and contributors.
// the restore installs the signed base with the system, firmware and ramdisk of the target
use crate::config::Paths;
use crate::device::{self, Device};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::keys;
use crate::platform::Platform;
use crate::plist::{self, Value};
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};

// restored_external is taken from the iphone x ramdisk of the same major version
const DONOR: &str = "https://updates.cdn-apple.com";

fn donor(major: u32, minor: u32) -> (&'static str, &'static str) {
    match major {
        17 if minor >= 4 => ("096-18092-354.dmg", "2024WinterFCS/fullrestores/052-61449/211A56A4-2B9B-4054-A190-73227405F1C7/iPad_64bit_TouchID_ASTC_17.4_21E219_Restore.ipsw"),
        17 if minor >= 1 => ("097-22998-092.dmg", "2023FallFCS/fullrestores/042-07636/DBDB5860-91CF-4757-B7BD-6402D4445AF2/iPad_64bit_TouchID_ASTC_17.1_21B74_Restore.ipsw"),
        17 => ("097-83622-002.dmg", "2023FallFCS/fullrestores/042-49474/5DF24914-F32D-4940-830F-3D8C8860A75B/iPad_64bit_TouchID_ASTC_17.0_21A329_Restore.ipsw"),
        16 => ("098-08863-001.dmg", "2022FallFCS/fullrestores/012-65861/0A0400A0-2174-4D49-91B7-43FC9DE24272/iPhone10,3,iPhone10,6_16.0_20A362_Restore.ipsw"),
        15 => ("018-79907-001.dmg", "2021FallFCS/fullrestores/002-02910/AF984499-D03A-43E7-9472-6D16BA756E5E/iPhone10,3,iPhone10,6_15.0_19A346_Restore.ipsw"),
        14 => ("048-58904-639.dmg", "2020SummerFCS/fullrestores/001-46617/B62CA88B-EB85-4A5A-9440-7E0B90B02006/iPhone10,3,iPhone10,6_14.0_18A373_Restore.ipsw"),
        _ => ("048-96245-001.dmg", "2019FallFCS/fullrestores/061-08721/B905C96C-C875-11E9-8C18-F4CC329DFA63/iPhone10,3,iPhone10,6_13.0_17A577_Restore.ipsw"),
    }
}

// the firmware file names that differ between boards
#[derive(Debug, PartialEq, Eq)]
pub struct Parts {
    pub family: &'static str,
    pub board: &'static str,
    aop: &'static str,
    isp: &'static str,
    gfx: &'static str,
    ane: &'static str,
    ave: &'static str,
    kernel2: &'static str,
    mtfw: &'static str,
    codec: Option<&'static str>,
    haptics: Option<&'static str>,
    leap: Option<&'static str>,
    wireless: Option<&'static str>,
}

pub fn parts(product: &str) -> Option<Parts> {
    let a12 = |family, board, aop, isp, kernel2, mtfw| Parts {
        family,
        board,
        aop,
        isp,
        gfx: "armfw_g11p.im4p",
        ane: "h11_ane_fw_quin.im4p",
        ave: "AppleAVE2FW_H11.im4p",
        kernel2,
        mtfw,
        codec: None,
        haptics: None,
        leap: None,
        wireless: None,
    };
    let ipad = |board, mtfw| a12("ipad11", board, "ipad11aop", "adc-petra-j2x.im4p", "kernelcache.release.ipad11x", mtfw);
    let xs = |board, mtfw, codec, haptics| Parts {
        codec: Some(codec),
        haptics: Some(haptics),
        wireless: Some("WirelessPower.iphone11.im4p"),
        ..a12("iphone11", board, "iphone11aop", "adc-petra-d3x.im4p", "kernelcache.release.iphone11x", mtfw)
    };
    let a13 = |family, board, aop, isp, mtfw, codec, haptics: Option<&'static str>, leap: Option<&'static str>, wireless| Parts {
        gfx: "armfw_g12p.im4p",
        ane: "h12_ane_fw_metis.im4p",
        ave: "AppleAVE2FW_H12.im4p",
        codec: Some(codec),
        haptics,
        leap,
        wireless: Some(wireless),
        ..a12(family, board, aop, isp, "kernelcache.release.iphone12x", mtfw)
    };
    // the two later ipads with these chips have their own boards and no suffix in their names
    let ipad9 = |mtfw| a12("ipad11b", "ipad11b", "ipad11baop", "adc-petra-j17x.im4p", "kernelcache.release.ipad11x", mtfw);
    let ipad10 = |mtfw| Parts {
        gfx: "armfw_g12p.im4p",
        ane: "h12_ane_fw_metis.im4p",
        ave: "AppleAVE2FW_H12.im4p",
        ..a12("ipad12p", "ipad12p", "ipad12paop", "adc-zelus-j18x.im4p", "kernelcache.release.ipad12x", mtfw)
    };
    Some(match product {
        "iPad11,6" => ipad9("J171a_Multitouch.im4p"),
        "iPad11,7" => ipad9("J172a_Multitouch.im4p"),
        "iPad12,1" => ipad10("J181_Multitouch.im4p"),
        "iPad12,2" => ipad10("J182_Multitouch.im4p"),
        "iPad11,1" => ipad("j210", "J210_Multitouch.im4p"),
        "iPad11,2" => ipad("j210", "J211_Multitouch.im4p"),
        "iPad11,3" => ipad("j217", "J217_Multitouch.im4p"),
        "iPad11,4" => ipad("j217", "J218_Multitouch.im4p"),
        "iPhone11,2" => xs("d321", "D321_Multitouch.im4p", "D321_CallanFirmware.im4p", "D321_HapticAssets.im4p"),
        "iPhone11,4" => xs("d331", "D331_Multitouch.im4p", "D331_CallanFirmware.im4p", "D331_HapticAssets.im4p"),
        "iPhone11,6" => xs("d331p", "D331P_Multitouch.im4p", "D331P_CallanFirmware.im4p", "D331P_HapticAssets.im4p"),
        "iPhone11,8" => Parts {
            codec: Some("N841_CallanFirmware.im4p"),
            haptics: Some("N841_HapticAssets.im4p"),
            wireless: Some("WirelessPower.iphone11b.im4p"),
            ..a12("iphone11b", "n841", "iphone11baop", "adc-petra-n84.im4p", "kernelcache.release.iphone11x", "N841_Multitouch.im4p")
        },
        "iPhone12,1" => a13("iphone12b", "n104", "iphone12baop", "adc-zelus-n104.im4p", "N104_Multitouch.im4p",
            "N104_AudioCodecFirmware.im4p", Some("N104_HapticAssets.im4p"), Some("N104_LeapHapticsFirmware.im4p"), "WirelessPower.iphone12b.im4p"),
        "iPhone12,3" => a13("iphone12", "d421", "iphone12aop", "adc-zelus-d4x.im4p", "D421_Multitouch.im4p",
            "D421_AudioCodecFirmware.im4p", Some("D421_HapticAssets.im4p"), Some("D421_LeapHapticsFirmware.im4p"), "WirelessPower.iphone12.im4p"),
        "iPhone12,5" => a13("iphone12", "d431", "iphone12aop", "adc-zelus-d4x.im4p", "D431_Multitouch.im4p",
            "D431_AudioCodecFirmware.im4p", Some("D431_HapticAssets.im4p"), Some("D431_LeapHapticsFirmware.im4p"), "WirelessPower.iphone12.im4p"),
        "iPhone12,8" => a13("iphone12c", "d79", "iphone12caop", "adc-zelus-d79.im4p", "D79_Multitouch.im4p",
            "D79_AudioCodecFirmware.im4p", None, None, "WirelessPower.iphone12c.im4p"),
        _ => return None,
    })
}

pub fn supports(product: &str, version: &str) -> bool {
    let mut numbers = version.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let release = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    let lowest = if device::proc_for(product) == 13 { (16, 0) } else { (14, 0) };
    parts(product).is_some() && release >= lowest && release.0 <= 17 && release <= (17, 7)
}

pub fn boot_folder(paths: &Paths, product: &str, version: &str, build: &str) -> PathBuf {
    paths.saved.join(product).join(format!("boot_{version}_{build}"))
}

// the saved boot files, one folder for every restored version
pub fn boot_folders(paths: &Paths, product: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::list_dir(&paths.saved.join(product))
        .unwrap_or_default()
        .into_iter()
        .filter(|dir| dir.join("iBSS.boot").is_file())
        .map(|dir| fs::file_name(&dir))
        .filter(|name| name.starts_with("boot_"))
        .collect();
    names.sort();
    names
}

// the erase identity of this board, an ipsw carries several boards and variants
fn identity(manifest: &Value, board: &str) -> Result<usize> {
    let identities = manifest
        .get("BuildIdentities")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::new("the manifest has no BuildIdentities"))?;
    identities
        .iter()
        .position(|entry| {
            let text = |key: &str| entry.path(key).and_then(Value::as_str).unwrap_or("");
            let variant = text("Info.Variant");
            text("Info.DeviceClass") == board
                && (variant.starts_with("Customer Erase Install") || variant.starts_with("Developer Erase Install"))
        })
        .ok_or_else(|| Error::new(format!("the manifest has no erase identity for {board}")))
}

fn member(manifest: &Value, index: usize, component: &str) -> Result<String> {
    manifest
        .path(&format!("BuildIdentities.{index}.Manifest.{component}.Info.Path"))
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty() && !path.starts_with('/') && !path.split('/').any(|part| part == ".."))
        .map(str::to_string)
        .ok_or_else(|| Error::new(format!("the manifest has no {component}")))
}

struct Build<'a> {
    tools: &'a Toolbox,
    work: PathBuf,
    target: PathBuf,
    base: PathBuf,
}

impl Build<'_> {
    fn tool(&self, name: &str, args: &[&str]) -> Result<()> {
        crate::restore::stop_requested()?;
        self.tools.command(name)?.args(args).cwd(&self.work).run_streamed()
    }

    // a file of the target takes the place the base manifest names
    fn take(&self, from: &str, to: &str) -> Result<()> {
        let source = self.target.join(from);
        fs::ensure_file(&source)?;
        let dest = self.base.join(to);
        fs::remove_file(&dest)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir(parent)?;
        }
        std::fs::rename(&source, &dest).map_err(|e| Error::io(&dest, "move the firmware file", e))
    }

    // some releases do not ship these
    fn take_optional(&self, from: &str, to: &str) -> Result<()> {
        if !self.target.join(from).is_file() {
            crate::ui::warn(&format!("The target IPSW has no {from}"));
            return Ok(());
        }
        self.take(from, to)
    }

    fn resign(&self, original: &str, patched: &str) -> Result<()> {
        let entitlements = self.tools.command("ldid")?.args(["-e", original]).cwd(&self.work).run_capture()?;
        fs::write(&self.work.join("ents.plist"), &entitlements)?;
        self.tool("ldid", &["-Sents.plist", patched])
    }
}

pub struct Sources<'a> {
    pub target: &'a Path,
    pub base: &'a Path,
    pub version: &'a str,
    pub build: &'a str,
}

const TOOLS: [&str; 12] = [
    "img4", "iBootPatch", "iBootpatch2", "Kernel64Patcher2", "pwnagetool", "sepfix", "kerneldiff",
    "asr64_patcher", "ldid", "restoredpatcher", "ipx_restored_patcher", "trustcache",
];

// writes the custom ipsw and the two boot chain files under saved/
pub fn prepare(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device, sources: &Sources<'_>) -> Result<PathBuf> {
    let product = device.product.as_str();
    let Sources { version, build, .. } = *sources;
    if !device.usbliter8() || !supports(product, version) {
        return Err(Error::new(format!("a tethered restore of {product} to iOS {version} is not supported")));
    }
    let parts = parts(product).ok_or_else(|| Error::new(format!("{product} is not supported")))?;
    let boot = boot_folder(paths, product, version, build);
    let custom = paths.root.join(format!("{product}_{version}_{build}_CustomT.ipsw"));
    if custom.is_file() && boot.join("iBSS.boot").is_file() && boot.join("iBSS.patch").is_file() {
        crate::ui::log("Found existing custom IPSW and boot files");
        return Ok(custom);
    }
    let major = device::version_major(version);
    let minor: u32 = version.split('.').nth(1).and_then(|part| part.parse().ok()).unwrap_or(0);
    for name in TOOLS {
        tools.path(name)?;
    }
    let ramdisk_tool = if (major, minor) >= (16, 1) { "apfs-tool" } else { "hfsplus" };
    tools.path(ramdisk_tool)?;
    if major >= 17 {
        tools.path("apfs-tool")?;
        tools.path("dtpatcher")?;
    }

    let work = paths.tmp.join("a12a13");
    fs::remove_dir(&work)?;
    let job = Build { tools, work: work.clone(), target: work.join("target"), base: work.join("base") };
    fs::create_dir(&work)?;
    crate::ui::log("Extracting the target IPSW");
    ipsw::extract_all(sources.target, &job.target)?;
    crate::ui::log("Extracting the base IPSW");
    ipsw::extract_without(sources.base, &job.base, &["*.aea", "*.dmg"])?;
    fs::create_dir(&boot)?;

    let keys = keys::fetch(paths, platform, product, build)?;
    let ibss = keys.require("iBSS")?;
    let ibss_member = format!("target/Firmware/dfu/iBSS.{}.RELEASE.im4p", parts.board);
    job.tool("img4", &["-i", &ibss_member, "-o", "iBSS.raw", "-k", &format!("{}{}", ibss.iv, ibss.key)])?;
    let patched = boot.join("iBSS.patch").display().to_string();
    job.tool("iBootPatch", &["iBSS.raw", &patched])?;
    job.tool("iBootPatch", &["-v", "-b", "-v", "iBSS.raw", "iBSS.patchboot"])?;
    job.tool("iBootpatch2", &["iBSS.patchboot", &boot.join("iBSS.boot").display().to_string()])?;
    let ibec = format!("base/Firmware/dfu/iBEC.{}.RELEASE.im4p", parts.board);
    job.tool("img4", &["-i", &patched, "-o", &ibec, "-A", "-T", "ibec"])?;

    let target_manifest = plist::parse(&fs::read(&job.target.join("BuildManifest.plist"))?)?;
    let base_manifest_file = job.base.join("BuildManifest.plist");
    let mut base_manifest = plist::parse(&fs::read(&base_manifest_file)?)?;
    let board = format!("{}ap", device.model);
    let target_id = identity(&target_manifest, &board)?;
    let base_id = identity(&base_manifest, &board)?;
    let system = member(&target_manifest, target_id, "OS")?;
    let base_system = member(&base_manifest, base_id, "OS")?;
    let ramdisk = member(&target_manifest, target_id, "RestoreRamDisk")?;
    let base_ramdisk = member(&base_manifest, base_id, "RestoreRamDisk")?;
    let app = member(&base_manifest, base_id, "Cryptex1,AppOS")?;
    let os = member(&base_manifest, base_id, "Cryptex1,SystemOS")?;
    let kernel = format!("kernelcache.release.{}", parts.family);
    if major >= 16 {
        let entry = base_manifest
            .path_mut(&format!("BuildIdentities.{base_id}.Manifest.KernelCache.Info"))
            .ok_or_else(|| Error::new("the base manifest has no KernelCache"))?;
        entry.dict_set("Path", Value::String(parts.kernel2.to_string()));
        fs::write_string(&base_manifest_file, &plist::write_xml(&base_manifest))?;
    } else {
        // the base manifest lists the cryptexes, older systems have none
        fs::write(&job.base.join(&app), b"")?;
        fs::write(&job.base.join(&os), b"")?;
    }

    crate::ui::log("Moving the target firmware into the base");
    // 17.5 renamed the always on processor firmware to the name the base uses
    let release = format!("Firmware/AOP/aopfw-{}.RELEASE.im4p", parts.aop);
    if (major, minor) >= (17, 5) {
        job.take(&release, &release)?;
    } else {
        job.take(&format!("Firmware/AOP/aopfw-{}.im4p", parts.aop), &release)?;
    }
    for (folder, file) in [("agx", parts.gfx), ("ane", parts.ane), ("isp_bni", parts.isp)] {
        let path = format!("Firmware/{folder}/{file}");
        job.take(&path, &path)?;
    }
    let tree = format!("Firmware/all_flash/DeviceTree.{board}.im4p");
    // ios 17 patches this tree again below
    fs::copy(&job.target.join(&tree), &job.base.join(&tree))?;
    for name in [parts.codec, parts.haptics, parts.leap].into_iter().flatten() {
        let path = format!("Firmware/{name}");
        job.take_optional(&path, &path)?;
    }
    if let Some(name) = parts.wireless {
        let path = format!("Firmware/WirelessPower/{name}");
        job.take_optional(&path, &path)?;
    }
    let io = "Firmware/SmartIOFirmware_ASCv2.im4p";
    let ave = format!("Firmware/ave/{}", parts.ave);
    if major == 13 {
        job.take("Firmware/SmartIOFirmwareT8030.im4p", io)?;
        job.take("Firmware/ave/AppleAVE2FW.im4p", &ave)?;
    } else {
        job.take(io, io)?;
        job.take(&ave, &ave)?;
        for kind in ["root_hash", "mtree"] {
            job.take_optional(&format!("Firmware/{system}.{kind}"), &format!("Firmware/{base_system}.{kind}"))?;
        }
    }
    // ios 16 of the xs does not start the newer digitizer firmware
    if !(major >= 16 && parts.family == "iphone11") {
        let path = format!("Firmware/{}", parts.mtfw);
        job.take_optional(&path, &path)?;
    }
    job.take(&system, &base_system)?;
    job.take(&format!("Firmware/{system}.trustcache"), &format!("Firmware/{base_system}.trustcache"))?;
    if major >= 16 {
        let target_app = member(&target_manifest, target_id, "Cryptex1,AppOS")?;
        let target_os = member(&target_manifest, target_id, "Cryptex1,SystemOS")?;
        for (from, to) in [(&target_os, &os), (&target_app, &app)] {
            job.take(from, to)?;
            job.take(&format!("Firmware/{from}.trustcache"), &format!("Firmware/{to}.trustcache"))?;
            job.take_optional(&format!("Firmware/{from}.root_hash"), &format!("Firmware/{to}.root_hash"))?;
        }
    }

    crate::ui::log("Patching the kernel");
    let target_kernel = format!("target/{kernel}");
    job.tool("img4", &["-i", &target_kernel, "-o", "kernel.raw"])?;
    let flags: &[&str] = match major {
        13 => &["-b13", "-n"],
        14 => &["-b"],
        15 => &["-we"],
        _ => &["-we", "-d"],
    };
    let mut args = vec!["kernel.raw", "kernelboot.patch"];
    args.extend_from_slice(flags);
    job.tool("Kernel64Patcher2", &args)?;
    if matches!(major, 14 | 15) {
        fs::copy(&work.join("kernelboot.patch"), &work.join("kernelboot.patc"))?;
        fs::remove_file(&work.join("kernelboot.patch"))?;
        job.tool("sepfix", &["kernelboot.patc", "kernelboot.patch"])?;
    }
    job.tool("kerneldiff", &["kernel.raw", "kernelboot.patch", "kernelboot.diff"])?;
    if major >= 16 {
        job.tool("img4", &["-i", "kernelboot.patch", "-o", &format!("base/{}", parts.kernel2), "-A", "-T", "krnl", "-J"])?;
        job.take(&kernel, &kernel)?;
    } else {
        job.tool("img4", &["-i", &target_kernel, "-o", &format!("base/{kernel}"), "-T", "krnl", "-J", "-P", "kernelboot.diff"])?;
    }

    if major >= 17 {
        crate::ui::log("Patching the device tree");
        job.tool("img4", &["-i", &format!("target/{tree}"), "-o", "DeviceTree.raw"])?;
        job.tool("dtpatcher", &["DeviceTree.raw", "DeviceTree.patch"])?;
        job.tool("img4", &["-i", "DeviceTree.patch", "-o", &format!("base/{tree}"), "-A", "-T", "dtre"])?;
    }

    crate::ui::log("Patching the restore ramdisk");
    job.tool("img4", &["-i", &format!("target/{ramdisk}"), "-o", "ramdisk.raw"])?;
    let image = "ramdisk.raw";
    let replace = |from: &str, to: &str| -> Result<()> {
        job.tool(ramdisk_tool, &[image, "rm", to])?;
        job.tool(ramdisk_tool, &[image, "add", from, to])?;
        job.tool(ramdisk_tool, &[image, "chmod", "755", to])
    };
    job.tool(ramdisk_tool, &[image, "extract", "usr/sbin/asr", "asr"])?;
    job.tool("asr64_patcher", &["asr", "asr_patched"])?;
    job.resign("asr", "asr_patched")?;
    replace("asr_patched", "usr/sbin/asr")?;
    let mut trusted = vec!["asr_patched"];

    if major >= 14 {
        job.tool(ramdisk_tool, &[image, "extract", "usr/lib/libimg4.dylib", "libimg4.dylib"])?;
        // 17.4 loads the library under another name
        let library = if (major, minor) >= (17, 4) {
            job.tool("Kernel64Patcher2", &["libimg4.dylib", "libimg4.patch", "-li"])?;
            "usr/lib/libimage4.dylib"
        } else {
            job.tool("libimg4_patcher", &["libimg4.dylib", "libimg4.patch"])?;
            "usr/lib/libimg4.dylib"
        };
        job.tool("ldid", &["-Sents.plist", "libimg4.patch"])?;
        replace("libimg4.patch", library)?;
        trusted.push("libimg4.patch");
    }

    let needs_restored = major >= 16
        || ((product.starts_with("iPhone11,") || product.starts_with("iPhone12,")) && product != "iPhone12,8");
    if needs_restored {
        let (name, url) = donor(major, minor);
        let cached = paths.saved.join(product).join(name);
        if fs::size(&cached) == 0 {
            job.tool("pzb", &["-g", name, "-o", name, &format!("{DONOR}/{url}")])?;
            fs::ensure_file(&work.join(name))?;
            fs::copy(&work.join(name), &cached)?;
        }
        job.tool("img4", &["-i", &cached.display().to_string(), "-o", "ramdisk2.raw"])?;
        let reader = if major >= 17 { "apfs-tool" } else { "hfsplus" };
        job.tool(reader, &["ramdisk2.raw", "extract", "usr/local/bin/restored_external", "restored_external"])?;
        if major >= 16 {
            // -c skips the validation of the cryptex install
            job.tool("restoredpatcher", &["restored_external", "restored_patch", "-c"])?;
            if matches!(product, "iPhone12,1" | "iPhone12,3" | "iPhone12,5") {
                fs::copy(&work.join("restored_patch"), &work.join("restored_patc"))?;
                job.tool("ipx_restored_patcher", &["restored_patc", "restored_patch"])?;
            }
        } else {
            job.tool("ipx_restored_patcher", &["restored_external", "restored_patch"])?;
        }
        job.resign("restored_external", "restored_patch")?;
        replace("restored_patch", "usr/local/bin/restored_external")?;
        trusted.push("restored_patch");
    }

    job.tool("img4", &["-i", &format!("target/Firmware/{ramdisk}.trustcache"), "-o", "trustcache.raw"])?;
    for file in trusted {
        job.tool("trustcache", &["append", "trustcache.raw", file])?;
    }
    job.tool("img4", &["-i", "trustcache.raw", "-o", &format!("base/Firmware/{base_ramdisk}.trustcache"), "-A", "-T", "rtsc"])?;
    job.tool("img4", &["-i", image, "-o", &format!("base/{base_ramdisk}"), "-A", "-T", "rdsk"])?;

    crate::ui::log("Packing the custom IPSW");
    fs::remove_dir(&job.target)?;
    let packed = work.join("custom.ipsw");
    CommandSpec::new("zip").arg("-r0").arg(&packed).arg(".").cwd(&job.base).run_streamed()?;
    // a rename leaves no partial image behind, a copy is for a tmp folder on another disk
    if std::fs::rename(&packed, &custom).is_err() {
        fs::copy(&packed, &custom)?;
    }
    fs::remove_dir(&work)?;
    crate::ui::log(&format!("Custom IPSW saved at {}", custom.display()));
    Ok(custom)
}

// sends one of the saved boot chain files to a device in pwned dfu
pub fn send(platform: &Platform, tools: &Toolbox, file: &Path) -> Result<()> {
    fs::ensure_file(file)?;
    crate::ui::log(&format!("Sending {}", fs::file_name(file)));
    crate::restore::pwnagetool(platform, tools)?.arg("-l").arg(file).run_streamed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_usbliter8_device_has_its_parts() {
        for product in [
            "iPad11,1", "iPad11,2", "iPad11,3", "iPad11,4", "iPad11,6", "iPad11,7", "iPad12,1", "iPad12,2", "iPhone11,2", "iPhone11,4", "iPhone11,6", "iPhone11,8",
            "iPhone12,1", "iPhone12,3", "iPhone12,5", "iPhone12,8",
        ] {
            let found = parts(product).unwrap_or_else(|| panic!("{product}"));
            let model = crate::device_db::model_for_product(product).unwrap();
            // the cellular ipads boot the loader of the wifi board
            let loader = match model {
                _ if product.starts_with("iPad12,") => "ipad12p",
                _ if matches!(product, "iPad11,6" | "iPad11,7") => "ipad11b",
                "j211" => "j210",
                "j218" => "j217",
                model => model,
            };
            assert_eq!(found.board, loader, "{product}");
        }
        assert_eq!(parts("iPad8,1"), None);
        assert_eq!(parts("iPad13,1"), None);
    }

    #[test]
    fn versions_follow_the_processor() {
        assert!(supports("iPhone11,2", "14.0") && supports("iPhone11,2", "17.7"));
        assert!(!supports("iPhone11,2", "13.7") && !supports("iPhone11,2", "18.0"));
        assert!(supports("iPhone12,1", "16.0") && !supports("iPhone12,1", "15.8"));
    }

    #[test]
    fn the_erase_identity_is_picked() {
        let manifest = plist::parse(
            br#"<dict><key>BuildIdentities</key><array>
            <dict><key>Info</key><dict><key>DeviceClass</key><string>d321ap</string><key>Variant</key><string>Customer Upgrade Install (IPSW)</string></dict></dict>
            <dict><key>Info</key><dict><key>DeviceClass</key><string>d321ap</string><key>Variant</key><string>Customer Erase Install (IPSW)</string></dict>
            <key>Manifest</key><dict><key>OS</key><dict><key>Info</key><dict><key>Path</key><string>../x.dmg</string></dict></dict></dict></dict>
            </array></dict>"#,
        )
        .unwrap();
        assert_eq!(identity(&manifest, "d321ap").unwrap(), 1);
        assert!(identity(&manifest, "d331ap").is_err());
        assert!(member(&manifest, 1, "OS").is_err());
    }
}
