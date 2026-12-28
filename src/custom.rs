use crate::config::Paths;
use crate::device::{self, Device};
use crate::error::{Error, Result};
use crate::fs;
use crate::baseband;
use crate::bundle::{self, Role};
use crate::ipsw;
use crate::payloads;
use crate::keys::{self, Keys};
use crate::platform::Platform;
use crate::plist::{self, Value};
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};

// the custom IPSW builders are separate projects. rik owns the bundle, the component
// paths, the jailbreak payload list and the argument vector, and leaves the byte level
// patching to them
pub struct Request<'a> {
    pub paths: &'a Paths,
    pub platform: &'a Platform,
    pub tools: &'a Toolbox,
    pub device: &'a Device,
    pub target: &'a mut crate::restore::Target,
    pub jailbreak: bool,
    pub memory: bool,
    pub verbose: bool,
    pub stashing: bool,
    pub hacktivate: bool,
    pub disable_bbupdate: bool,
    pub dead_bb: bool,
    pub gasgauge: bool,
    pub activation_records: bool,
    pub skip_first: bool,
    pub bootargs: Option<String>,
}

// options of the restore ramdisk when its own plist gives none
const FALLBACK_ROOT_SIZE: u32 = 1000;
const SYSTEM_PARTITION: &str = "500";

fn needs_custom_image(request: &Request<'_>) -> bool {
    let jailbreak = request.jailbreak
        && (!request.device.product.starts_with("AppleTV")
            || crate::atv::can_jailbreak_image(&request.device.product, &request.target.version));
    // a4 restores and 9a406 cannot take a stock image even without changes
    jailbreak
        || request.device.proc() == 4
        || request.target.build == "9A406"
        || request.target.tethered
        || device::build_is_beta(&request.target.build)
        || request.gasgauge
        || request.hacktivate
        || request.activation_records
        || request.disable_bbupdate
}

pub fn prepare(request: &mut Request<'_>) -> Result<PathBuf> {
    request.target.version = device::validate_version(&request.target.version)?;
    request.target.build = device::validate_build(&request.target.build)?;
    let ipsw = match &request.target.ipsw {
        Some(path) => path.clone(),
        None => crate::restore::download_target(request.paths, request.platform, request.device, request.target)?,
    };
    if request.target.powder {
        return crate::powder::prepare(request);
    }
    if !needs_custom_image(request) {
        crate::ui::log("No custom IPSW is needed for this restore.");
        request.target.custom = Some(ipsw.clone());
        return Ok(ipsw);
    }
    if request.target.major() >= 10 {
        return Err(Error::new("ios 10 images cannot be modified"));
    }
    let latest = request.device.latest_image().map(|(version, _)| version).unwrap_or("");
    let product = request.device.product.as_str();
    if matches!(product, "iPhone2,1" | "iPod2,1") && request.target.version != latest && request.target.version != "4.1" {
        return Err(Error::new(format!("custom images for older versions on {product} are not ported")));
    }

    let work = request.paths.tmp.join("custom");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    let custom = request.paths.root.join(format!(
        "{}_{}_{}_custom.ipsw",
        request.device.product, request.target.version, request.target.build
    ));

    let legacy = payloads::legacy_builder(&request.target.version) || product == "iPhone2,1";
    let plan = payloads::jailbreak(
        product,
        request.device.proc(),
        &request.target.version,
        &request.target.build,
        payloads::Choices { stashing: request.stashing, openssh: true, tethered: request.target.tethered },
    );
    let apple_tv = product.starts_with("AppleTV");
    if apple_tv && request.jailbreak && !crate::atv::can_jailbreak_image(product, &request.target.version) {
        return Err(Error::new(format!("{product} cannot be jailbroken on {}", request.target.version))
            .hint("* Turn off the Jailbreak Option in Restore Options"));
    }
    let daibutsu = !legacy && !apple_tv && request.jailbreak && plan.daibutsu;
    let role = if daibutsu { Role::Daibutsu } else { Role::Plain };

    crate::ui::log(&format!("Preparing custom IPSW for {} {}", product, request.target.build));
    let keys = keys::fetch(request.paths, request.platform, product, &request.target.build)?;
    let image = Image {
        role,
        ipsw: &ipsw,
        keys: &keys,
        version: &request.target.version,
        build: &request.target.build,
        powdersn0w: !legacy,
    };
    let bundle_dir = write_bundle(request, &image, &work, &work)?;

    if daibutsu {
        let resources = request.paths.resource("jailbreak");
        let untether = if request.target.major() == 8 { "daibutsu/untether.tar" } else { "aquila_7.tar" };
        fs::copy(&resources.join("daibutsu/bin.tar"), &work.join("bin.tar"))?;
        fs::copy(&resources.join(untether), &work.join("untether.tar"))?;
        let script = payloads::reboot_script(product, &request.target.version, &request.target.build);
        fs::write_string(&work.join("reboot.sh"), &script)?;
    }

    let mut args: Vec<String> = vec![ipsw.display().to_string(), "temp.ipsw".into()];
    if daibutsu {
        args.push("-daibutsu".into());
    }
    if request.memory {
        args.push("-memory".into());
    }
    args.extend(["-ramdiskgrow".into(), "10".into()]);
    args.extend(["-S".into(), SYSTEM_PARTITION.into()]);
    let update_baseband = request.device.has_baseband() && !request.disable_bbupdate;
    if update_baseband {
        args.push("-bbupdate".into());
    }
    if request.jailbreak && plan.punchd {
        args.push("-punchd".into());
    }
    if device::build_is_beta(&request.target.build) {
        args.push(beta_system_version(request, &work)?);
    }
    if request.disable_bbupdate && !request.dead_bb && request.device.has_baseband() {
        args.push(saved_tar(request, "baseband")?);
    }
    if request.activation_records {
        args.push(saved_tar(request, "activation")?);
    }
    if request.hacktivate {
        if let Some(extra) = hacktivate(request, &bundle_dir)? {
            args.push(extra);
        }
    }
    if request.jailbreak {
        let names = if apple_tv { atv_payloads(request)? } else { plan.files.clone() };
        for file in jailbreak_payloads(request, &names, &work)? {
            args.push(file.display().to_string());
        }
    }

    let builder = if legacy { "ipsw" } else { "powdersn0w" };
    let command = request.tools.command(builder)?.args(&args);
    crate::ui::log(&format!("Preparing custom IPSW with {}: {}", builder, command.display()));
    command.cwd(&work).run_streamed()?;
    let output = work.join("temp.ipsw");
    if !output.is_file() {
        return Err(Error::new("the custom IPSW was not created").hint("* Try again with the memory option disabled"));
    }

    if update_baseband && request.device.proc() >= 5 && request.target.version != latest {
        replace_baseband(request, &work)?;
    }
    if request.target.major() == 4 && !legacy {
        patch_boot_chain(request, &ipsw, &keys, &work)?;
    } else if product == "iPhone2,1" && request.target.major() >= 5 {
        patch_boot_chain(request, &ipsw, &keys, &work)?;
    }
    if request.gasgauge || device::build_is_beta(&request.target.build) {
        multipatch(request, &ipsw, &work)?;
    }

    fs::copy(&output, &custom)?;
    request.target.custom = Some(custom.clone());
    crate::ui::log(&format!("Custom IPSW saved at {}", custom.display()));
    Ok(custom)
}

pub(crate) fn add_to_image(work: &Path, members: &[&str]) -> Result<()> {
    CommandSpec::new("zip").args(["-r0", "temp.ipsw"]).args(members).cwd(work).run_streamed()
}

fn restore_plist_name(restore: &Value, key: &str) -> Result<String> {
    let name = restore
        .path(key)
        .and_then(Value::as_str)
        .ok_or_else(|| Error::new(format!("Restore.plist has no {key}")))?;
    // the name is used as a path below the work folder
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        return Err(Error::new(format!("Restore.plist has an unsafe file name: {name}")));
    }
    Ok(name.to_string())
}

pub(crate) fn decrypt(request: &Request<'_>, work: &Path, input: &str, output: &str, key: &keys::Key, extra: &[&str]) -> Result<()> {
    let mut command = request.tools.command("xpwntool")?.args([input, output]);
    if !key.iv.is_empty() {
        command = command.args(["-iv", &key.iv, "-k", &key.key]);
    }
    command.args(extra).cwd(work).run_streamed()
}

fn hfsplus(request: &Request<'_>, work: &Path, args: &[&str]) -> Result<()> {
    request.tools.command("hfsplus")?.args(args).cwd(work).run_streamed()
}

fn root_size(request: &Request<'_>, ipsw: &Path, keys: &Keys, ramdisk: &str, work: &Path) -> Result<u32> {
    if request.target.major() <= 3 {
        return Ok(bundle::root_size_of_old_systems(&request.device.product, request.device.proc()));
    }
    ipsw::extract_member(ipsw, ramdisk, &work.join(ramdisk))?;
    decrypt(request, work, ramdisk, "Ramdisk.raw", keys.require("RestoreRamdisk")?, &[])?;
    let model = &request.device.model;
    for name in [format!("options.{model}.plist"), "options.plist".to_string()] {
        let extracted = work.join(&name);
        // hfsplus reports a missing file only by not writing it
        hfsplus(request, work, &["Ramdisk.raw", "extract", &format!("usr/local/share/restore/{name}")])?;
        if fs::size(&extracted) > 0 {
            let size = plist::parse(&fs::read(&extracted)?)?.get("SystemPartitionSize").and_then(Value::as_i64);
            if let Some(size) = size {
                return u32::try_from(size).map_err(|_| Error::new("the system partition size is out of range"));
            }
        }
    }
    crate::ui::warn("No options.plist. Using fallback root size");
    Ok(FALLBACK_ROOT_SIZE)
}

// the ipsw one bundle describes, a restore with a base has two
pub(crate) struct Image<'a> {
    pub role: Role,
    pub ipsw: &'a Path,
    pub keys: &'a Keys,
    pub version: &'a str,
    pub build: &'a str,
    pub powdersn0w: bool,
}

// the bundle goes to work/FirmwareBundles, the files read out of the ipsw stay in scratch so
// that a second image cannot pick up the ones of the first
pub(crate) fn write_bundle(request: &Request<'_>, image: &Image<'_>, work: &Path, scratch: &Path) -> Result<PathBuf> {
    let Image { role, ipsw, keys, version, build, powdersn0w } = *image;
    let device = request.device;
    fs::create_dir(scratch)?;
    let restore_file = scratch.join("Restore.plist");
    ipsw::extract_member(ipsw, "Restore.plist", &restore_file)?;
    let restore = plist::parse(&fs::read(&restore_file)?)?;
    let ramdisk = restore_plist_name(&restore, "RestoreRamDisks.User")?;
    let rootfs = restore_plist_name(&restore, "SystemRestoreImages.User")?;

    let manifest = if ipsw::archive_has(ipsw, "BuildManifest.plist") {
        let file = scratch.join("BuildManifest.plist");
        ipsw::extract_member(ipsw, "BuildManifest.plist", &file)?;
        Some(plist::parse(&fs::read(&file)?)?)
    } else {
        None
    };
    let resources = request.paths.resource(format!(
        "firmware/FirmwareBundles/Down_{}_{}_{}.bundle",
        device.product, version, build
    ));
    let files = if resources.is_dir() { fs::list_dir(&resources)? } else { Vec::new() };
    let names: Vec<String> = files.iter().map(|path| fs::file_name(path)).collect();
    let data_ark = uses_data_ark(request);
    let generated = bundle::generate(&bundle::Input {
        role,
        product: &device.product,
        model: &device.model,
        proc: device.proc(),
        version,
        build,
        target_version: &request.target.version,
        target_build: &request.target.build,
        base_build: &request.target.base_build,
        latest_version: device.latest_image().map(|(version, _)| version).unwrap_or(""),
        ipsw_name: &ipsw.display().to_string(),
        keys,
        manifest: manifest.as_ref().and_then(|value| value.path("BuildIdentities.0.Manifest")),
        ramdisk: &ramdisk,
        rootfs: &rootfs,
        root_size: root_size(request, ipsw, keys, &ramdisk, scratch)?,
        sha1: &fs::sha1(ipsw)?,
        jailbreak: request.jailbreak,
        hacktivate: request.hacktivate,
        hacktivate_data: data_ark,
        powdersn0w,
        beta: device::build_is_beta(&request.target.build),
        other: request.target.other,
        old_bootrom: false,
        drav6: request.target.drav6,
        patches: (!names.is_empty()).then_some(names.as_slice()),
    })?;

    let dir = work.join("FirmwareBundles").join(&generated.name);
    fs::create_dir(&dir)?;
    let member = format!("Firmware/all_flash/all_flash.{}ap.production/manifest", device.model);
    let all_flash = dir.join("manifest");
    if ipsw::archive_has(ipsw, &member) {
        ipsw::extract_member(ipsw, &member, &all_flash)?;
    } else {
        fs::write_string(&all_flash, "")?;
    }
    if generated.copy_patches {
        for file in &files {
            fs::copy(file, &dir.join(fs::file_name(file)))?;
        }
    }
    if !generated.manifest_lines.is_empty() {
        let mut text = fs::read_string(&all_flash)?;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        for line in &generated.manifest_lines {
            text.push_str(line);
            text.push('\n');
        }
        fs::write_string(&all_flash, &text)?;
    }
    fs::write_string(&dir.join("Info.plist"), &plist::write_xml(&generated.info))?;
    if let Some(config) = bundle::config(
        role,
        &request.target.version,
        request.jailbreak,
        request.verbose,
        request.bootargs.as_deref(),
    ) {
        fs::write_string(&work.join("FirmwareBundles/config.plist"), &plist::write_xml(&config))?;
    }
    Ok(dir)
}

pub(crate) fn saved_tar(request: &Request<'_>, kind: &str) -> Result<String> {
    let ecid = request.device.ecid.ok_or_else(|| Error::new(format!("the ECID is needed to find the saved {kind}")))?;
    let tar = request.paths.saved.join(&request.device.product).join(format!("{kind}-{ecid}.tar"));
    // building without it would give an image that loses the data
    fs::ensure_file(&tar)?;
    Ok(tar.display().to_string())
}

fn uses_data_ark(request: &Request<'_>) -> bool {
    let version = request.target.version.as_str();
    let product = request.device.product.as_str();
    (product == "iPhone3,3" && version.starts_with("4.2"))
        || (product == "iPhone2,1" && version.starts_with("3.0"))
        || (request.device.proc() == 1 && version.starts_with("3.") && version != "3.1.3")
        || request.target.major() == 7
        || device::build_is_beta(&request.target.build)
}

// puts the lockdownd patch into the bundle, or returns the archive that activates by data_ark
pub(crate) fn hacktivate(request: &Request<'_>, bundle_dir: &Path) -> Result<Option<String>> {
    if uses_data_ark(request) {
        let tar = request.paths.resource("jailbreak/hacktivate_dap.tar");
        fs::ensure_file(&tar)?;
        return Ok(Some(tar.display().to_string()));
    }
    let version = &request.target.version;
    let mut product = request.device.product.as_str();
    if request.device.proc() >= 4 && product != "iPhone2,1" && !version.starts_with("3.2") {
        product = "iPhone2,1";
    }
    let prefix = format!("Down_{product}_{version}_");
    let patch = fs::list_dir(&request.paths.resource("firmware/FirmwareBundles"))?
        .into_iter()
        .filter(|dir| fs::file_name(dir).starts_with(&prefix))
        .map(|dir| dir.join("lockdownd.patch"))
        .find(|patch| patch.is_file())
        .ok_or_else(|| Error::new("there is no lockdownd patch for this device and version"))?;
    fs::copy(&patch, &bundle_dir.join("lockdownd.patch"))?;
    Ok(None)
}

pub(crate) fn beta_system_version(request: &Request<'_>, work: &Path) -> Result<String> {
    let year = 2007 + request.target.major().min(9);
    let entry = |key: &str, value: &str| (key.to_string(), Value::String(value.to_string()));
    let value = Value::Dict(vec![
        entry("ProductBuildVersion", &request.target.build),
        entry("ProductCopyright", &format!("1983-{year} Apple Inc.")),
        entry("ProductName", "iPhone OS"),
        entry("ProductVersion", &request.target.version),
    ]);
    let dir = work.join("System/Library/CoreServices");
    fs::create_dir(&dir)?;
    fs::write_string(&dir.join("SystemVersion.plist"), &plist::write_xml(&value))?;
    CommandSpec::new("tar").args(["-cf", "systemversion.tar", "System"]).cwd(work).run_streamed()?;
    Ok("systemversion.tar".to_string())
}

// the apple tv archives are downloaded, their full paths pass through the resource folder join
fn atv_payloads(request: &Request<'_>) -> Result<Vec<String>> {
    let dir = std::path::absolute(crate::atv::prepare(request.paths, request.platform)?)
        .map_err(|e| Error::new(format!("cannot resolve the atv folder: {e}")))?;
    let (own, shared) = crate::atv::image_payloads(&request.target.version);
    let own = own.iter().map(|name| dir.join(name).display().to_string());
    Ok(own.chain(shared.iter().map(|name| name.to_string())).collect())
}

pub(crate) fn jailbreak_payloads(request: &Request<'_>, names: &[String], work: &Path) -> Result<Vec<PathBuf>> {
    let resources = request.paths.resource("jailbreak");
    let mut files = Vec::new();
    for name in names {
        let source = resources.join(name);
        // a silently missing archive would build an image that cannot boot
        fs::ensure_file(&source)?;
        match name.strip_suffix(".gz") {
            Some(plain) => {
                fs::copy(&source, &work.join(name))?;
                CommandSpec::new("gzip").arg("-df").arg(work.join(name)).cwd(work).run_streamed()?;
                files.push(work.join(plain));
            }
            None => files.push(source),
        }
    }
    Ok(files)
}

// the target baseband is too old to be signed, the image gets the newest one and its digests
pub(crate) fn replace_baseband(request: &Request<'_>, work: &Path) -> Result<()> {
    let product = request.device.product.as_str();
    let Some((name, sha1)) = baseband::firmware(product) else {
        return Ok(());
    };
    let member = format!("Firmware/{name}");
    let manifest_file = work.join("BuildManifest.plist");
    fs::remove_file(&manifest_file)?;
    ipsw::extract_member(&work.join("temp.ipsw"), "BuildManifest.plist", &manifest_file)?;
    let mut manifest = plist::parse(&fs::read(&manifest_file)?)?;
    let identity = manifest_identity(&manifest, &format!("{}ap", request.device.model))?;
    baseband::rewrite_manifest(&mut manifest, identity, product)?;
    fs::write_string(&manifest_file, &plist::write_xml(&manifest))?;

    let cache = request.paths.saved.join("baseband").join(name);
    if !cache.is_file() || fs::verify_sha1(&cache, sha1).is_err() {
        let (_, build) = request
            .device
            .latest_image()
            .ok_or_else(|| Error::new("no signed version is known for this device"))?;
        let release = ipsw::release(request.paths, request.platform, product, build)?;
        fs::create_dir(&request.paths.saved.join("baseband"))?;
        let download = work.join("baseband.download");
        fs::remove_file(&download)?;
        request
            .tools
            .command("pzb")?
            .args(["-g", &member, "-o", "baseband.download", &release.url])
            .cwd(work)
            .run_streamed()?;
        fs::verify_sha1(&download, sha1)?;
        fs::copy(&download, &cache)?;
    }
    fs::copy(&cache, &work.join(&member))?;
    add_to_image(work, &[&member, "BuildManifest.plist"])
}

// ios 4 and the 3gs boot the restore only with patched ibss and ibec in the image
fn patch_boot_chain(request: &Request<'_>, ipsw: &Path, keys: &Keys, work: &Path) -> Result<()> {
    for component in ["iBSS", "iBEC"] {
        let member = format!("Firmware/dfu/{component}.{}ap.RELEASE.dfu", request.device.model);
        let original = format!("{component}.orig");
        let decrypted = format!("{component}.dec");
        let patched = format!("{component}.patched");
        ipsw::extract_member(ipsw, &member, &work.join(&original))?;
        decrypt(request, work, &original, &decrypted, keys.require(component)?, &[])?;
        let mut command = request.tools.command("iBoot32Patcher")?.args([decrypted.as_str(), patched.as_str(), "--rsa", "--debug"]);
        if component == "iBEC" && request.target.major() >= 5 {
            command = command.arg("--ticket");
        }
        command.args(["-b", "rd=md0 -v amfi=0xff cs_enforcement_disable=1 pio-error=0"]).cwd(work).run_streamed()?;
        fs::create_dir(&work.join("Firmware/dfu"))?;
        request.tools.command("xpwntool")?.args([patched.as_str(), member.as_str(), "-t", original.as_str()]).cwd(work).run_streamed()?;
        add_to_image(work, &[&member])?;
    }
    Ok(())
}

// restores through a newer restore ramdisk, for third party batteries (error 29) and betas
fn multipatch(request: &Request<'_>, ipsw: &Path, work: &Path) -> Result<()> {
    let product = request.device.product.as_str();
    let model = request.device.model.as_str();
    let target = request.target.major();
    let (version, build) = multipatch_source(product, &request.target.version, &request.target.build, request.gasgauge);
    let use_ticket = !(matches!(target, 3 | 4));
    let options = if matches!(target, 3 | 4) && !(product == "iPad1,1" && target == 4) {
        "options.plist".to_string()
    } else {
        format!("options.{model}.plist")
    };

    let manifest_file = work.join("BuildManifest.plist");
    fs::remove_file(&manifest_file)?;
    ipsw::extract_member(&work.join("temp.ipsw"), "BuildManifest.plist", &manifest_file)?;
    let mut manifest = plist::parse(&fs::read(&manifest_file)?)?;
    let identity = manifest_identity(&manifest, &format!("{model}ap"))?;
    let manifest_path = |manifest: &Value, component: &str| -> Result<String> {
        manifest
            .path(&format!("BuildIdentities.{identity}.Manifest.{component}.Info.Path"))
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty() && !path.split('/').any(|part| part == ".."))
            .map(str::to_string)
            .ok_or_else(|| Error::new(format!("the manifest has no {component}")))
    };
    let ramdisk = manifest_path(&manifest, "RestoreRamDisk")?;

    ipsw::extract_member(&work.join("temp.ipsw"), &ramdisk, &work.join("ramdisk2.orig"))?;
    request.tools.command("xpwntool")?.args(["ramdisk2.orig", "ramdisk2.dec"]).cwd(work).run_streamed()?;
    hfsplus(request, work, &["ramdisk2.dec", "extract", "multipatched"])?;
    if fs::size(&work.join("multipatched")) > 0 {
        crate::ui::log("Already multipatched");
        return Ok(());
    }

    for (component, name) in [("RestoreDeviceTree", "RestoreDeviceTree"), ("RestoreKernelCache", "RestoreKernelCache")] {
        let entry = manifest
            .path_mut(&format!("BuildIdentities.{identity}.Manifest.{component}.Info"))
            .ok_or_else(|| Error::new(format!("the manifest has no {component}")))?;
        entry.dict_set("Path", Value::String(format!("Downgrade/{name}")));
    }
    fs::write_string(&manifest_file, &plist::write_xml(&manifest))?;
    add_to_image(work, &["BuildManifest.plist"])?;

    let keys = keys::fetch(request.paths, request.platform, product, build)?;
    let cache = request.paths.saved.join(product).join(build);
    fs::create_dir(&cache)?;
    fs::create_dir(&work.join("Downgrade"))?;
    fs::create_dir(&work.join("Firmware/dfu"))?;
    let all_flash = format!("Firmware/all_flash/all_flash.{model}ap.production");
    for component in ["iBSS", "iBEC", "DeviceTree", "Kernelcache", "RestoreRamdisk"] {
        let key = keys.require(component)?;
        let file = match key.filename.find(".dmg") {
            Some(at) => key.filename[..at + 4].to_string(),
            None => key.filename.clone(),
        };
        let member = match component {
            "iBSS" | "iBEC" => format!("Firmware/dfu/{file}"),
            "DeviceTree" => format!("{all_flash}/{file}"),
            _ => file.clone(),
        };
        let local = work.join(&file);
        let cached = cache.join(&file);
        if version == request.target.version {
            ipsw::extract_member(ipsw, &member, &local)?;
        } else if cached.is_file() {
            fs::copy(&cached, &local)?;
        } else {
            let release = ipsw::release(request.paths, request.platform, product, build)?;
            request.tools.command("pzb")?.args(["-g", &member, "-o", &file, &release.url]).cwd(work).run_streamed()?;
            fs::copy(&local, &cached)?;
        }
        match component {
            "DeviceTree" | "Kernelcache" => {
                let output = if component == "DeviceTree" {
                    "Downgrade/RestoreDeviceTree"
                } else {
                    "Downgrade/RestoreKernelCache"
                };
                decrypt(request, work, &file, output, key, &["-decrypt"])?;
                add_to_image(work, &[output])?;
            }
            _ => {
                let original = format!("{component}.orig");
                let decrypted = format!("{component}.dec");
                fs::copy(&local, &work.join(&original))?;
                decrypt(request, work, &original, &decrypted, key, &[])?;
                if component == "RestoreRamdisk" {
                    continue;
                }
                let patched = format!("{component}.patched");
                let mut command = request
                    .tools
                    .command("iBoot32Patcher")?
                    .args([decrypted.as_str(), patched.as_str(), "--rsa", "--debug"]);
                if component == "iBEC" && use_ticket {
                    command = command.arg("--ticket");
                }
                command
                    .args(["-b", "rd=md0 -v nand-enable-reformat=1 amfi=0xff amfi_get_out_of_my_way=1 cs_enforcement_disable=1 pio-error=0"])
                    .cwd(work)
                    .run_streamed()?;
                request.tools.command("xpwntool")?.args([patched.as_str(), member.as_str(), "-t", original.as_str()]).cwd(work).run_streamed()?;
                let mut members = vec![member.clone()];
                if request.target.major() >= 8 {
                    let copy = format!("Firmware/dfu/{component}.{model}.RELEASE.dfu");
                    fs::copy(&work.join(&member), &work.join(&copy))?;
                    members.push(copy);
                }
                add_to_image(work, &members.iter().map(String::as_str).collect::<Vec<_>>())?;
            }
        }
    }

    let new_ramdisk = "RestoreRamdisk.dec";
    hfsplus(request, work, &[new_ramdisk, "grow", "30000000"])?;
    let replace = |from: &str, to: &str| -> Result<()> {
        hfsplus(request, work, &[new_ramdisk, "rm", to])?;
        hfsplus(request, work, &[new_ramdisk, "add", from, to])?;
        hfsplus(request, work, &[new_ramdisk, "chmod", "755", to])
    };
    let asr_patch = request
        .paths
        .resource(format!("firmware/FirmwareBundles/Down_{product}_{version}_{build}.bundle/asr.patch"));
    if asr_patch.is_file() {
        hfsplus(request, work, &[new_ramdisk, "extract", "usr/sbin/asr"])?;
        let patch = asr_patch.display().to_string();
        request.tools.command("bspatch")?.args(["asr", "asr.patched", &patch]).cwd(work).run_streamed()?;
        replace("asr.patched", "usr/sbin/asr")?;
    } else if request.gasgauge {
        replace(&request.paths.resource("patch/asr").display().to_string(), "usr/sbin/asr")?;
        if version == "6.1.3" {
            replace(&request.paths.resource("patch/re").display().to_string(), "usr/local/bin/restored_external")?;
        }
    } else {
        hfsplus(request, work, &["ramdisk2.dec", "extract", "usr/sbin/asr"])?;
        replace("asr", "usr/sbin/asr")?;
    }

    let options_path = format!("usr/local/share/restore/{options}");
    hfsplus(request, work, &["ramdisk2.dec", "extract", &options_path])?;
    let mut settings = plist::parse(&fs::read(&work.join(&options))?)?;
    if request.target.tethered {
        settings.dict_set("FlashNOR", Value::Bool(false));
    }
    if request.disable_bbupdate && settings.get("UpdateBaseband").is_none() {
        settings.dict_set("UpdateBaseband", Value::Bool(false));
    }
    fs::write_string(&work.join("options2.plist"), &plist::write_xml(&settings))?;
    hfsplus(request, work, &[new_ramdisk, "rm", &options_path])?;
    hfsplus(request, work, &[new_ramdisk, "add", "options2.plist", &options_path])?;

    // daibutsu replaces reboot in the ramdisk it boots, the new one needs the same
    let daibutsu = request.jailbreak
        && payloads::uses_daibutsu(product, request.device.proc(), &request.target.version);
    if daibutsu {
        hfsplus(request, work, &[new_ramdisk, "untar", "bin.tar"])?;
        hfsplus(request, work, &[new_ramdisk, "mv", "sbin/reboot", "sbin/reboot_"])?;
        hfsplus(request, work, &[new_ramdisk, "add", "reboot.sh", "sbin/reboot"])?;
        hfsplus(request, work, &[new_ramdisk, "chmod", "755", "sbin/reboot"])?;
        hfsplus(request, work, &[new_ramdisk, "chown", "0:0", "sbin/reboot"])?;
    }
    fs::write_string(&work.join("multipatched"), "multipatched\n")?;
    hfsplus(request, work, &[new_ramdisk, "add", "multipatched", "multipatched"])?;
    request
        .tools
        .command("xpwntool")?
        .args([new_ramdisk, ramdisk.as_str(), "-t", "RestoreRamdisk.orig"])
        .cwd(work)
        .run_streamed()?;
    add_to_image(work, &[&ramdisk])
}

// which restore ramdisk a multipatched image borrows
fn multipatch_source<'a>(product: &str, version: &'a str, build: &'a str, gasgauge: bool) -> (&'a str, &'a str) {
    if gasgauge {
        return match product {
            "iPhone5,3" | "iPhone5,4" | "iPad3,4" | "iPad3,5" | "iPad3,6" => ("7.1.2", "11D257"),
            _ => ("6.1.3", "10B329"),
        };
    }
    match version {
        _ if version.starts_with("4.3") => ("4.3.5", "8L1"),
        _ if version.starts_with('5') => ("5.1.1", "9B206"),
        _ if version.starts_with('6') => ("6.1.3", "10B329"),
        _ if version.starts_with('7') => ("7.1.2", "11D257"),
        _ if version.starts_with('8') => ("8.4.1", "12H321"),
        _ if version.starts_with('9') => ("9.3.5", "13G36"),
        _ if device::build_is_beta(build) => ("4.2.1", "8C148"),
        _ => (version, build),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipatch_borrows_the_last_ramdisk_of_the_major_version() {
        assert_eq!(multipatch_source("iPhone4,1", "5.0.1", "9A405", false), ("5.1.1", "9B206"));
        assert_eq!(multipatch_source("iPhone4,1", "8.0", "12A365", true), ("6.1.3", "10B329"));
        assert_eq!(multipatch_source("iPhone5,3", "8.0", "12A365", true), ("7.1.2", "11D257"));
    }

    #[test]
    fn refuses_file_names_that_leave_the_work_folder() {
        let restore = plist::parse(b"<dict><key>a</key><string>../x</string><key>b</key><string>ok.dmg</string></dict>").unwrap();
        assert!(restore_plist_name(&restore, "a").is_err());
        assert_eq!(restore_plist_name(&restore, "b").unwrap(), "ok.dmg");
    }
}

pub fn build_for_device(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &mut crate::restore::Target,
    opts: &crate::options::Options,
) -> Result<PathBuf> {
    let mut request = Request {
        paths,
        platform,
        tools,
        device,
        target,
        jailbreak: opts.jailbreak,
        memory: opts.memory,
        verbose: opts.verbose,
        stashing: opts.stashing,
        hacktivate: opts.hacktivate,
        disable_bbupdate: opts.disable_bbupdate,
        dead_bb: opts.dead_bb,
        gasgauge: opts.gasgauge_patch,
        activation_records: opts.activation_records,
        skip_first: opts.skip_first,
        bootargs: opts.bootargs.clone(),
    };
    prepare(&mut request)
}

// the a7 10.3.3 ota restore uses pre-patched ibss and ibec images. the patches are
// shipped as bspatch files, so the rust side only extracts, patches and stores them
pub fn prepare_1033(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &crate::restore::Target,
) -> Result<(PathBuf, PathBuf)> {
    let _ = platform;
    if device.proc() != 7 || target.version != "10.3.3" {
        return Err(Error::new("the 10.3.3 image patches are only for a7 devices"));
    }
    let ipsw = target
        .ipsw
        .as_ref()
        .ok_or_else(|| Error::new("the 10.3.3 IPSW is missing"))?;
    let base = if device.product.starts_with("iPhone6,") { "iphone6" } else { "ipad4" };
    let work = paths.tmp.join("1033");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    let mut names = vec![
        format!("iBSS.{}.RELEASE", base),
        format!("iBEC.{}.RELEASE", base),
    ];
    if device.product.starts_with("iPad4,") {
        names.push(format!("iBSS.{}b.RELEASE", base));
        names.push(format!("iBEC.{}b.RELEASE", base));
    }
    let mut saved = Vec::new();
    for name in &names {
        let member = format!("Firmware/dfu/{}.im4p", name);
        let original = work.join(format!("{}.orig", name));
        ipsw::extract_member(ipsw, &member, &original)?;
        let patched = work.join(format!("{}.im4p", name));
        let patch = paths.resource(format!("patch/1033/{}.patch", name));
        if !patch.is_file() {
            return Err(Error::new(format!("missing patch {}", patch.display())));
        }
        tools.run(
            "bspatch",
            &[&original.display().to_string(), &patched.display().to_string(), &patch.display().to_string()],
        )?;
        if !patched.is_file() {
            return Err(Error::new(format!("patching {} failed", name)));
        }
        saved.push(patched);
    }
    fs::create_dir(&paths.saved.join(&device.product))?;
    let (ibss, ibec) = if device.product.starts_with("iPad4,4") || device.product.starts_with("iPad4,5") {
        (saved[2].clone(), saved[3].clone())
    } else {
        (saved[0].clone(), saved[1].clone())
    };
    fs::copy(&ibss, &paths.saved.join(&device.product).join("iBSS.im4p"))?;
    fs::copy(&ibec, &paths.saved.join(&device.product).join("iBEC.im4p"))?;
    Ok((ibss, ibec))
}


// a tethered boot supplies its own boot chain, so the restore must leave NOR intact
pub fn prepare_tethered(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &crate::restore::Target,
) -> Result<PathBuf> {
    device::validate_product(&device.product)?;
    let version = device::validate_version(&target.version)?;
    let build = device::validate_build(&target.build)?;
    let ipsw = target
        .ipsw
        .as_ref()
        .ok_or_else(|| Error::new("the target IPSW is missing"))?;
    let custom = paths.root.join(format!("{}_{}_{}_tethered.ipsw", device.product, version, build));
    fs::copy(ipsw, &custom)?;
    let work = paths.tmp.join("tethered");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    let manifest = work.join("BuildManifest.plist");
    ipsw::extract_member(ipsw, "BuildManifest.plist", &manifest)?;
    let value = plist::parse(&fs::read(&manifest)?)?;
    let identity = manifest_identity(&value, &format!("{}ap", device.model))?;
    let ramdisk_name = value
        .path(&format!("BuildIdentities.{}.Manifest.RestoreRamDisk.Info.Path", identity))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::new("the restore ramdisk path is missing from the manifest"))?;
    let keys = keys::fetch(paths, platform, &device.product, &build)?;
    let key = keys
        .get("RestoreRamdisk")
        .ok_or_else(|| Error::new("the restore ramdisk key is missing"))?;
    let original = work.join(ramdisk_name);
    ipsw::extract_member(ipsw, ramdisk_name, &original)?;
    let raw = work.join("ramdisk.raw");
    tools.run("xpwntool", &[&original.display().to_string(), &raw.display().to_string(), "-iv", &key.iv, "-k", &key.key])?;
    let options = if device.product == "iPad1,1" && target.major() == 4 {
        format!("options.{}.plist", device.model)
    } else if target.major() <= 4 {
        "options.plist".to_string()
    } else {
        format!("options.{}.plist", device.model)
    };
    let extracted = work.join(&options);
    let _ = tools.run("hfsplus", &[&raw.display().to_string(), "extract", &format!("usr/local/share/restore/{}", options)]);
    if !extracted.is_file() {
        return Err(Error::new("the restore ramdisk has no options plist"));
    }
    let mut options_value = plist::parse(&fs::read(&extracted)?)?;
    if !options_value.dict_set("FlashNOR", Value::Bool(false)) {
        return Err(Error::new("the options plist is not a dictionary"));
    }
    fs::write_string(&extracted, &plist::write_xml(&options_value))?;
    tools.run("hfsplus", &[&raw.display().to_string(), "rm", &format!("usr/local/share/restore/{}", options)])?;
    tools.run("hfsplus", &[&raw.display().to_string(), "add", &extracted.display().to_string(), &format!("usr/local/share/restore/{}", options)])?;
    tools.run("xpwntool", &[&raw.display().to_string(), &original.display().to_string(), "-t", &original.display().to_string()])?;
    CommandSpec::new("zip")
        .args(["-r0"])
        .arg(&custom)
        .arg(ramdisk_name)
        .cwd(&work)
        .run_streamed()?;
    crate::ui::log(&format!("Tethered IPSW saved at {}", custom.display()));
    Ok(custom)
}

fn manifest_identity(manifest: &Value, device_class: &str) -> Result<usize> {
    let identities = manifest
        .get("BuildIdentities")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::new("the manifest has no BuildIdentities"))?;
    for (index, identity) in identities.iter().enumerate() {
        let class = identity.path("Info.DeviceClass").and_then(Value::as_str).unwrap_or("");
        if class == device_class {
            return Ok(index);
        }
    }
    Err(Error::new(format!("no BuildIdentity for {}", device_class)))
}
