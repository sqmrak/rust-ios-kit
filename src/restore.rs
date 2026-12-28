use crate::config::Paths;
use crate::device::{self, Device, Mode};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::platform::Platform;
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Default, Clone)]
pub struct Target {
    pub version: String,
    pub build: String,
    pub signed: bool,
    pub other: bool,
    pub tethered: bool,
    pub powder: bool,
    pub drav6: bool,
    pub special: bool,
    pub base_version: String,
    pub base_build: String,
    pub base_ipsw: Option<PathBuf>,
    pub ipsw: Option<PathBuf>,
    pub custom: Option<PathBuf>,
    pub shsh: Option<PathBuf>,
    pub skip_verify: bool,
}

impl Target {
    pub fn major(&self) -> u32 {
        device::version_major(&self.version)
    }
}

pub fn pair(tools: &Toolbox) -> Result<()> {
    tools.run("idevicepair", &["pair"])
}

pub fn exit_recovery(tools: &Toolbox) -> Result<()> {
    tools.run("irecovery", &["-n"])
}

pub fn enter_recovery(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
) -> Result<()> {
    if device.mode != Mode::Normal {
        return Ok(());
    }
    if device.udid.is_empty() {
        return Err(Error::new("the device UDID is required to enter recovery mode"));
    }
    crate::ui::log("Entering recovery mode...");
    let _ = tools.run("ideviceenterrecovery", &[&device.udid]);
    wait_for_mode(tools, Mode::Recovery, 50)?;
    let _ = paths;
    let _ = platform;
    Ok(())
}

pub fn stop_requested() -> Result<()> {
    if crate::frontend::get().is_some_and(|front| front.cancelled()) {
        return Err(Error::new("Action canceled"));
    }
    Ok(())
}

pub fn wait_for_mode(tools: &Toolbox, mode: Mode, timeout_secs: u64) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(timeout_secs) {
        stop_requested()?;
        if device::find_mode(tools) == Some(mode) {
            crate::ui::log(&format!("Found device in {} mode.", mode.as_str()));
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(Error::new(format!("failed to find device in {} mode (timed out)", mode.as_str())))
}

pub fn download_target(
    paths: &Paths,
    platform: &Platform,
    device: &Device,
    target: &mut Target,
) -> Result<PathBuf> {
    target.build = device::validate_build(&target.build)?;
    target.version = device::validate_version(&target.version)?;
    let mut release = ipsw::release(paths, platform, &device.product, &target.build)?;
    if release.version.is_empty() {
        release.version = target.version.clone();
    }
    if target.version.is_empty() {
        target.version = release.version.clone();
    }
    let dir = paths.root.clone();
    let file = dir.join(format!("{}_{}_{}_Restore.ipsw", device.product, target.version, target.build));
    ipsw::download(paths, platform, &release.url, &file)?;
    if !target.skip_verify {
        ipsw::verify(paths, platform, &device.product, &target.build, &file)?;
    }
    target.ipsw = Some(file.clone());
    Ok(file)
}

pub fn restore_latest(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    custom: bool,
    update: bool,
) -> Result<()> {
    let ipsw = if custom {
        find_custom(paths, device).ok_or_else(|| Error::new("no custom IPSW was found"))?
    } else {
        find_ipsw(paths, device).ok_or_else(|| Error::new("no IPSW was found").hint("* Download or select an IPSW first"))?
    };
    restore_ipsw(paths, platform, tools, device, &ipsw, custom, update)
}

// idevicerestore takes the ticket of an unsigned version from shsh/ in its cache folder
pub fn cached_ticket_name(ecid: u64, product: &str, version: &str) -> String {
    format!("{ecid}-{product}-{version}.shsh")
}

fn place_ticket(paths: &Paths, device: &Device, target: &Target) -> Result<()> {
    let Some(blob) = &target.shsh else {
        return Ok(());
    };
    let ecid = device.ecid.ok_or_else(|| Error::new("the device ECID is needed to use a saved blob"))?;
    let dir = paths.tmp.join("shsh");
    fs::create_dir(&dir)?;
    fs::copy(blob, &dir.join(cached_ticket_name(ecid, &device.product, &target.version)))
}

pub fn restore_target(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &Target,
) -> Result<()> {
    let (ipsw, custom) = if let Some(path) = &target.custom {
        (path, target.ipsw.as_ref() != Some(path))
    } else {
        (target.ipsw.as_ref().ok_or_else(|| Error::new("no target IPSW was selected"))?, false)
    };
    place_ticket(paths, device, target)?;
    restore_ipsw(paths, platform, tools, device, ipsw, custom, false)
}

fn restore_ipsw(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    ipsw: &Path,
    custom: bool,
    update: bool,
) -> Result<()> {
    check_ipsw_file(ipsw)?;
    let ipsw = std::path::absolute(ipsw).map_err(|e| Error::io(ipsw, "resolve the IPSW path", e))?;
    if !custom {
        enter_recovery(paths, platform, tools, device)?;
    }
    // ios 3 and 4 on the ipad only restore from a patched boot chain that is already running
    if custom && device.product.starts_with("iPad") && matches!(ipsw_major(&ipsw), Some(3 | 4)) {
        if device.product == "iPad1,1" {
            let ibss = patch_ibss(paths, platform, tools, device)?;
            tools.run("irecovery", &["-f", &ibss.display().to_string()])?;
            std::thread::sleep(Duration::from_secs(1));
        }
        let member = format!("Firmware/dfu/iBEC.{}ap.RELEASE.dfu", device.model);
        let ibec = paths.tmp.join("iBEC.restore.dfu");
        ipsw::extract_member(&ipsw, &member, &ibec)?;
        tools.run("irecovery", &["-f", &ibec.display().to_string()])?;
        wait_for_mode(tools, Mode::Recovery, 30)?;
    }
    let mut args: Vec<String> = vec![];
    if !update {
        args.push("-e".into());
    }
    args.extend(["-y".into(), "--cache-path".into(), paths.tmp.display().to_string()]);
    if custom && device.proc() == 1 && device.version_major() >= 3 {
        // 3.1.3 needs its own iBSS on s5l8900; idevicerestore handles the rest
        let candidate = paths.tmp.join("iBSS.dfu");
        if candidate.is_file() {
            tools.run("irecovery", &["-f", &candidate.display().to_string()])?;
            wait_for_mode(tools, Mode::Recovery, 30)?;
        }
    }
    if custom {
        args.push("-c".into());
    }
    if crate::ui::debug() {
        args.push("-d".into());
    }
    args.push(ipsw.display().to_string());
    crate::ui::log(&format!("Running idevicerestore with command: idevicerestore {}", args.join(" ")));
    let mut command = tools.command("idevicerestore")?;
    for arg in &args {
        command = command.arg(arg);
    }
    command.cwd(&paths.tmp).run_streamed()?;
    print_restore_done(platform, device);
    Ok(())
}

// the version in a file name like iPhone3,1_4.3.3_8J2_Restore.ipsw
fn ipsw_major(path: &Path) -> Option<u32> {
    path.file_name()?.to_str()?.split('_').nth(1)?.split('.').next()?.parse().ok()
}

// futurerestore 194 for windows predates rsep, so leaving --no-rsep out keeps the same restore
// any other option it lacks changes what the restore does and has to stop it
fn known_options(args: Vec<String>, help: &str) -> Result<Vec<String>> {
    if !help.contains("--latest-sep") {
        return Err(Error::new("could not read the options of futurerestore"));
    }
    let mut kept = Vec::new();
    for arg in args {
        if arg.starts_with("--") && !help.contains(&arg) {
            if arg == "--no-rsep" {
                continue;
            }
            return Err(Error::new(format!("this futurerestore build has no {arg} option"))
                .hint("* Put a newer futurerestore.exe into the helper folder"));
        }
        kept.push(arg);
    }
    Ok(kept)
}

pub fn restore_futurerestore(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &Target,
    extra: &[String],
) -> Result<()> {
    let shsh = target
        .shsh
        .as_ref()
        .ok_or_else(|| Error::new("no SHSH blob was selected for the restore"))?;
    let ipsw = target
        .ipsw
        .as_ref()
        .ok_or_else(|| Error::new("no IPSW was selected for the restore"))?;
    let mut args: Vec<String> = Vec::new();
    // every 64 bit target other than 10.x takes the signed sep and baseband from apple
    if target.major() != 10 && device.proc() > device::PROC_32BIT {
        args.push("--latest-sep".into());
        args.push(if has_cellular(device) { "--latest-baseband" } else { "--no-baseband" }.into());
    } else {
        let firmware = prepare_bbsep(paths, platform, tools, device, target)?;
        match &firmware.baseband {
            Some((baseband, manifest)) => args.extend(["-b".into(), baseband.display().to_string(), "-p".into(), manifest.display().to_string()]),
            None => args.push("--no-baseband".into()),
        }
        if let Some((sep, manifest)) = &firmware.sep {
            args.extend(["-s".into(), sep.display().to_string(), "-m".into(), manifest.display().to_string()]);
        }
    }
    if target.major() < 16 {
        args.push("--no-rsep".into());
    }
    if crate::ui::debug() {
        args.push("-d".into());
    }
    for arg in extra {
        if !arg.is_empty() {
            args.push(arg.clone());
        }
    }
    if platform.host == crate::platform::Host::Windows {
        // usage is printed with a failing status by some builds
        let out = tools.command("futurerestore")?.arg("--help").run_capture_allow_fail()?;
        let help = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        args = known_options(args, &help)?;
    }
    args.extend(["-t".into(), shsh.display().to_string(), ipsw.display().to_string()]);
    crate::ui::log(&format!("Running futurerestore with command: futurerestore {}", args.join(" ")));
    let mut command = tools.command("futurerestore")?;
    for arg in &args {
        command = command.arg(arg);
    }
    command.cwd(&paths.tmp).run_streamed()?;
    print_restore_done(platform, device);
    Ok(())
}

pub fn has_cellular(device: &Device) -> bool {
    let name = device::name_for(&device.product);
    ["iPhone", "Cellular", "China"].iter().any(|word| name.contains(word))
}

// which signed firmware the baseband and sep of a 10.x restore come from
pub fn bbsep_source(device: &Device, target_major: u32) -> Option<BbSep> {
    let latest = device.latest_image()?;
    let other = device.use_image();
    let use_old = other.is_some_and(|other| other.0 == latest.0) || target_major == 10;
    let (version, build) = if use_old { other? } else { latest };
    let baseband = if use_old {
        device::baseband_for(&device.product)
    } else {
        device::latest_baseband_for(&device.product).or_else(|| device::baseband_for(&device.product))
    };
    Some(BbSep { version, build, baseband })
}

#[derive(Debug, PartialEq, Eq)]
pub struct BbSep {
    pub version: &'static str,
    pub build: &'static str,
    pub baseband: Option<(&'static str, &'static str)>,
}

#[derive(Default)]
struct Firmware {
    baseband: Option<(PathBuf, PathBuf)>,
    sep: Option<(PathBuf, PathBuf)>,
}

fn prepare_bbsep(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &Target,
) -> Result<Firmware> {
    let source = bbsep_source(device, target.major())
        .ok_or_else(|| Error::new(format!("no signed firmware is known for {}", device.product)))?;
    let mut firmware = Firmware::default();
    let is_64bit = device.proc() > device::PROC_32BIT;
    if source.baseband.is_none() && !is_64bit {
        return Ok(firmware);
    }
    let manifest = crate::shsh::manifest(paths, platform, tools, device, source.version, source.build)?;
    // the target IPSW already holds the files when it is the signed build itself
    let local = target.ipsw.as_deref().filter(|_| target.build == source.build);
    if let Some((name, sha1)) = source.baseband {
        let saved = paths.saved.join("baseband").join(name);
        if !(saved.is_file() && fs::sha1(&saved)?.eq_ignore_ascii_case(sha1)) {
            fs::remove_file(&saved)?;
            fetch_member(paths, platform, tools, device, source.build, local, &format!("Firmware/{}", name), &saved)?;
            fs::verify_sha1(&saved, sha1)?;
        }
        firmware.baseband = Some((saved, manifest.clone()));
    }
    if is_64bit {
        let name = format!("sep-firmware.{}.RELEASE.im4p", device.model);
        let saved = paths.saved.join(&device.product).join(format!("{}-{}", source.build, name));
        if fs::size(&saved) == 0 {
            fetch_member(paths, platform, tools, device, source.build, local, &format!("Firmware/all_flash/{}", name), &saved)?;
        }
        firmware.sep = Some((saved, manifest));
    }
    Ok(firmware)
}

// takes one file of a firmware from a local IPSW, or from the server without the rest of the archive
#[allow(clippy::too_many_arguments)]
fn fetch_member(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    build: &str,
    local: Option<&Path>,
    member: &str,
    dest: &Path,
) -> Result<()> {
    if let Some(local) = local.filter(|path| path.is_file() && ipsw::archive_has(path, member)) {
        return ipsw::extract_member(local, member, dest);
    }
    let release = ipsw::release(paths, platform, &device.product, build)?;
    let part = paths.tmp.join("member.part");
    fs::remove_file(&part)?;
    tools
        .command("pzb")?
        .args(["-g", member, "-o"])
        .arg(&part)
        .arg(&release.url)
        .cwd(&paths.tmp)
        .run_streamed()?;
    if fs::size(&part) == 0 {
        return Err(Error::new(format!("downloading {} failed", member)));
    }
    fs::copy(&part, dest)
}

pub fn find_ipsw(paths: &Paths, device: &Device) -> Option<PathBuf> {
    fs::list_dir(&paths.root).ok()?.into_iter().find(|p| {
        p.extension().and_then(|e| e.to_str()) == Some("ipsw")
            && p.file_name()
                .map(|n| n.to_string_lossy().starts_with(&device.product))
                .unwrap_or(false)
    })
}

pub fn find_custom(paths: &Paths, device: &Device) -> Option<PathBuf> {
    let name = format!("{}_custom.ipsw", device.product);
    let path = paths.root.join(name);
    path.is_file().then_some(path)
}

fn print_restore_done(platform: &Platform, device: &Device) {
    crate::ui::log("Restoring done! Read the message below if any error has occurred:");
    crate::ui::print("* For device activation, go to: Main Menu -> Attempt Activation");
    if platform.arch == "arm64" && platform.host == crate::platform::Host::MacOs {
        crate::ui::print("* Use a USB dock or hub; do not use a USB dongle.");
    }
    if device.product.starts_with("AppleTV") {
        crate::ui::print("* Unplug the USB cable to allow the Apple TV to boot.");
    }
}

pub fn pwn_dfu(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    assume_pwned: bool,
) -> Result<()> {
    if assume_pwned {
        crate::ui::warn("Pwned DFU flag detected, skipping the check.");
        return Ok(());
    }
    // the first generation is exploited by the restore tool itself
    if device.proc() == 1 {
        return Ok(());
    }
    if device.mode == Mode::Dfu {
        let pwnd = irecovery_field(tools, "PWND")?;
        if !pwnd.is_empty() {
            crate::ui::log("Device seems to be already in pwned DFU mode");
            if (7..=device::PROC_CHECKM8).contains(&device.proc()) {
                if device.proc() == 7 && pwnd == "checkm8" {
                    crate::ui::warn("Device is not pwned with ipwnder or updated gaster. Restoring and ramdisk booting will fail.");
                }
                tools.run("gaster", &["reset"])?;
            }
            return Ok(());
        }
    } else {
        if device.mode == Mode::Normal {
            enter_recovery(paths, platform, tools, device)?;
        }
        crate::dfu::enter(tools, device)?;
    }

    let tool_name = match (device.product.as_str(), device.proc()) {
        ("AppleTV2,1", _) => "primepwn",
        ("AppleTV3,2", _) => "ipwnder",
        // these need the exploit to be sent by an external board
        ("AppleTV3,1", _) | (_, 5) => return wait_for_board(tools, "checkm8-a5", "RP2040/Pi Pico"),
        (_, 12 | 13) if device.usbliter8() => return wait_for_board(tools, "usbliter8", "RP2350/Pi Pico 2"),
        (_, 4) => "primepwn",
        (_, 6) => "a6meowing",
        (_, 7..=11) => "gaster",
        _ => return Err(Error::new("this processor is not supported for pwnDFU")),
    };
    crate::ui::log(&format!("Placing device in pwnDFU mode using {}", tool_name));
    let mut command = tools.command(tool_name)?;
    if tool_name == "gaster" {
        command = command.arg("pwn");
    }
    let status = command.status()?;
    if tool_name == "gaster" {
        tools.run("gaster", &["reset"])?;
    }
    let pwnd = irecovery_field(tools, "PWND")?;
    if pwnd.is_empty() {
        // a6 lands in pwned iBSS without a PWND tag, and its SRTG is no longer iBoot
        let a6_ibss = device.proc() == 6 && !irecovery_field(tools, "SRTG")?.starts_with("iBoot");
        if a6_ibss && status == 0 {
            crate::ui::log("Found the device in pwned iBSS mode");
            return Ok(());
        }
        return Err(Error::new("failed to enter pwnDFU mode")
            .hint("* Force restart the device, enter DFU mode and try again"));
    }
    crate::ui::log("Found device in pwned DFU mode.");
    Ok(())
}

fn irecovery_field(tools: &Toolbox, key: &str) -> Result<String> {
    let text = tools.irecovery(&["-q"])?;
    Ok(device::field(&device::parse_fields(&text), key).unwrap_or("").to_string())
}

fn wait_for_board(tools: &Toolbox, exploit: &str, board: &str) -> Result<()> {
    let details = vec![
        format!("Connect the device to the {board} board and run {exploit}."),
        "Then connect it back to this computer and continue.".to_string(),
    ];
    loop {
        if !crate::ui::confirm_with_details("Is the device in pwned DFU mode now?", &details, true)? {
            return Err(Error::new("pwned DFU mode was not entered"));
        }
        match irecovery_field(tools, "PWND") {
            Ok(pwnd) if !pwnd.is_empty() => {
                crate::ui::log("Found device in pwned DFU mode.");
                return Ok(());
            }
            _ => crate::ui::warn("The device is not in pwned DFU mode yet"),
        }
    }
}

pub fn enter_kdfu(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
) -> Result<()> {
    if device.mode != Mode::Normal {
        return pwn_dfu(paths, platform, tools, device, false);
    }
    if device.proc() == 1 {
        return Err(Error::new("kDFU is not available for the S5L8900"));
    }
    crate::ui::print("* Entering kDFU needs a jailbroken device with OpenSSH installed.");
    let password = crate::ui::read_password("Enter the SSH password (press Enter for alpine): ")?;
    let password = if password.trim().is_empty() { "alpine" } else { password.trim() };
    let forward = crate::ssh::forward(tools, paths, 6414, 22)?;
    crate::ssh::wait(tools, forward.port, "root", password, std::time::Duration::from_secs(20))?;
    let pwned = patch_ibss(paths, platform, tools, device)?;
    let kloader = if device.version_major() <= 5 {
        if device.product.starts_with("iPad3,") {
            paths.resource("kloader/kloader5")
        } else {
            paths.resource("kloader/kloader_axi0mX")
        }
    } else {
        paths.resource("kloader/kloader")
    };
    if !kloader.is_file() {
        return Err(Error::new(format!("kloader is missing: {}", kloader.display())));
    }
    let work = paths.tmp.join("kdfu");
    fs::create_dir(&work)?;
    let script = work.join("kloaders");
    let target = work.join("pwnediBSS");
    let tool_name = kloader
        .file_name()
        .ok_or_else(|| Error::new("kloader has no filename"))?
        .to_string_lossy()
        .into_owned();
    fs::copy(&pwned, &target)?;
    fs::write_string(&script, &format!("chmod +x /tmp/{}\n/tmp/{} /tmp/pwnediBSS\n", tool_name, tool_name))?;
    crate::ssh::scp(tools, forward.port, "root", password, &[&kloader, &target, &script], "/tmp")?;
    crate::ui::log("Running kloader");
    let _ = crate::ssh::ssh(tools, forward.port, "root", password, "bash /tmp/kloaders");
    wait_for_mode(tools, Mode::Dfu, 60)?;
    crate::ui::log("Found the device in kDFU mode");
    Ok(())
}

pub fn patch_ibss(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    let (version, build) = device.latest_image().unwrap_or_else(|| ("10.3.3", "14G60"));
    let _ = version;
    let build = if device.product.starts_with("AppleTV") {
        "10B809".to_string()
    } else if device.proc() == 4 {
        build.to_string()
    } else {
        "12H321".to_string()
    };
    let release = ipsw::release(paths, platform, &device.product, &build)?;
    let keys = crate::keys::fetch(paths, platform, &device.product, &build)?;
    let key = keys
        .get("iBSS")
        .ok_or_else(|| Error::new(format!("iBSS key is missing for {}", build)))?;
    let work = paths.tmp.join("kdfu-patch");
    fs::create_dir(&work)?;
    let original = work.join("iBSS");
    let mut pzb = tools.command("pzb")?;
    pzb = pzb
        .args(["-g", &format!("Firmware/dfu/{}", key.filename), "-o"])
        .arg(&original)
        .arg(&release.url);
    pzb.cwd(&work).run_streamed()?;
    if !original.is_file() {
        return Err(Error::new("downloading iBSS failed"));
    }
    let dec = work.join("iBSS.dec");
    tools.run("xpwntool", &[&original.display().to_string(), &dec.display().to_string(), "-iv", &key.iv, "-k", &key.key])?;
    let patched = work.join("pwnediBSS");
    tools.run("iBoot32Patcher", &[&dec.display().to_string(), &patched.display().to_string(), "--rsa"])?;
    if !patched.is_file() {
        return Err(Error::new("patching iBSS failed"));
    }
    Ok(patched)
}

pub fn validate_shsh(path: &PathBuf) -> Result<()> {
    crate::shsh::verify_ticket(path)
}

pub fn download_only(
    paths: &Paths,
    platform: &Platform,
    device: &Device,
    version: &str,
    build: &str,
) -> Result<PathBuf> {
    let version = device::validate_version(version)?;
    let build = device::validate_build(build)?;
    let release = ipsw::release(paths, platform, &device.product, &build)?;
    let file = paths.root.join(format!("{}_{}_{}_Restore.ipsw", device.product, version, build));
    ipsw::download(paths, platform, &release.url, &file)?;
    ipsw::verify(paths, platform, &device.product, &build, &file)?;
    Ok(file)
}

pub fn local_target(paths: &Paths, product: &str, ipsw: &Path, skip_verify: bool) -> Result<Target> {
    check_ipsw_file(ipsw)?;
    let ipsw = std::path::absolute(ipsw).map_err(|e| Error::io(ipsw, "resolve the IPSW path", e))?;
    // older ipsws carry version and product metadata in Restore.plist
    let member = if ipsw::archive_has(&ipsw, "BuildManifest.plist") {
        "BuildManifest.plist"
    } else {
        "Restore.plist"
    };
    let metadata = paths.tmp.join("local-ipsw-metadata.plist");
    ipsw::extract_member(&ipsw, member, &metadata)?;
    let manifest = crate::plist::parse(&fs::read(&metadata)?)?;
    let supports_product = match manifest.get("SupportedProductTypes") {
        Some(entries) => entries.as_array().is_some_and(|products| {
            products.iter().any(|entry| entry.as_str() == Some(product))
        }),
        None => manifest.get("ProductType").and_then(crate::plist::Value::as_str) == Some(product),
    };
    if !supports_product {
        return Err(Error::new(format!("{} does not list {} in {}", ipsw.display(), product, member)));
    }
    let version = manifest.get("ProductVersion").and_then(crate::plist::Value::as_str).unwrap_or("");
    let build = manifest.get("ProductBuildVersion").and_then(crate::plist::Value::as_str).unwrap_or("");
    Ok(Target {
        version: device::validate_version(version)?,
        build: device::validate_build(build)?,
        ipsw: Some(ipsw),
        skip_verify,
        ..Target::default()
    })
}

pub fn check_ipsw_file(path: &Path) -> Result<()> {
    if path.extension().and_then(|e| e.to_str()) != Some("ipsw") {
        return Err(Error::new(format!("{} is not an IPSW", path.display())));
    }
    if !path.is_file() || fs::size(path) == 0 {
        return Err(Error::new(format!("{} is missing or empty", path.display())));
    }
    Ok(())
}

pub fn command_exists(tools: &Toolbox, name: &str) -> bool {
    tools.path(name).is_ok()
}

pub fn run_command(tools: &Toolbox, name: &str, args: &[&str]) -> Result<()> {
    tools.run(name, args)
}

pub fn command_capture(tools: &Toolbox, name: &str, args: &[&str]) -> Result<String> {
    tools.capture(name, args)
}

pub fn tool_status(tools: &Toolbox, name: &str, args: &[&str]) -> Result<i32> {
    let mut command = tools.command(name)?;
    for arg in args {
        command = command.arg(arg);
    }
    command.status()
}

pub fn run_bundled(paths: &Paths, name: &str, args: &[&str]) -> Result<()> {
    let path = paths.bin.join(name);
    CommandSpec::new(path).args(args).run_streamed()
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_old_futurerestore_loses_only_the_rsep_switch() {
        let help = "  -t, --apticket\n  --latest-sep\n  --no-baseband\n";
        let list = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        let kept = super::known_options(list(&["--latest-sep", "--no-rsep", "-t", "x"]), help).unwrap();
        assert_eq!(kept, list(&["--latest-sep", "-t", "x"]));
        assert!(super::known_options(list(&["--use-pwndfu"]), help).is_err());
        assert!(super::known_options(list(&["--latest-sep"]), "").is_err());
    }

    use super::*;

    #[test]
    fn target_major_is_read() {
        let target = Target { version: "10.3.3".into(), ..Target::default() };
        assert_eq!(target.major(), 10);
        assert_eq!(cached_ticket_name(42, "iPhone3,1", "6.1.3"), "42-iPhone3,1-6.1.3.shsh");
        assert_eq!(ipsw_major(Path::new("/x/iPad1,1_4.3.3_8J2_Restore.ipsw")), Some(4));
        assert_eq!(ipsw_major(Path::new("custom.ipsw")), None);
    }
}

// A5 has no software checkm8 path on the host. a jailbroken device can still enter
// kDFU through kloader, which then exposes the same pwned DFU state to irecovery
pub fn enter_pwned(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
) -> Result<()> {
    if device.mode == Mode::Dfu {
        return Ok(());
    }
    if device.proc() == 5 && device.mode == Mode::Normal {
        return enter_kdfu(paths, platform, tools, device);
    }
    pwn_dfu(paths, platform, tools, device, false)
}

pub fn prepare_pwned_recovery(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
) -> Result<()> {
    let _ = platform;
    if device.mode != Mode::Dfu {
        return Err(Error::new("pwned recovery needs the device in pwned DFU mode"));
    }
    let saved = paths.saved.join(&device.product);
    let ibss = saved.join("iBSS.im4p");
    let ibec = saved.join("iBEC.im4p");
    if !ibss.is_file() || !ibec.is_file() {
        return Err(Error::new("the 10.3.3 iBSS/iBEC files are missing")
            .hint("* Prepare the 10.3.3 IPSW first"));
    }
    for attempt in 1..=3 {
        crate::ui::log(&format!("Entering pwned recovery, attempt {} of 3", attempt));
        tools.run("irecovery", &["-f", &ibss.display().to_string()])?;
        std::thread::sleep(Duration::from_secs(1));
        tools.run("irecovery", &["-f", &ibec.display().to_string()])?;
        std::thread::sleep(Duration::from_secs(3));
        if wait_for_mode(tools, Mode::Recovery, 2).is_ok() {
            if device.proc() >= 10 {
                tools.run("irecovery", &["-c", "go"])?;
                std::thread::sleep(Duration::from_secs(3));
            }
            return Ok(());
        }
    }
    Err(Error::new("failed to enter pwned recovery mode")
        .hint("* Force restart the device and enter pwned DFU mode again"))
}


pub fn patch_ibec(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    let (_, build) = device.latest_image().unwrap_or_else(|| ("10.3.3", "14G60"));
    let build = if device.product.starts_with("AppleTV") {
        "10B809".to_string()
    } else if device.proc() == 4 {
        build.to_string()
    } else {
        "12H321".to_string()
    };
    let release = ipsw::release(paths, platform, &device.product, &build)?;
    let keys = crate::keys::fetch(paths, platform, &device.product, &build)?;
    let key = keys
        .get("iBEC")
        .ok_or_else(|| Error::new(format!("iBEC key is missing for {}", build)))?;
    let work = paths.tmp.join("ibec-patch");
    fs::create_dir(&work)?;
    let original = work.join("iBEC");
    let mut pzb = tools.command("pzb")?;
    pzb = pzb
        .args(["-g", &format!("Firmware/dfu/{}", key.filename), "-o"])
        .arg(&original)
        .arg(&release.url)
        .cwd(&work);
    pzb.run_streamed()?;
    if !original.is_file() {
        return Err(Error::new("downloading iBEC failed"));
    }
    let dec = work.join("iBEC.dec");
    tools.run("xpwntool", &[&original.display().to_string(), &dec.display().to_string(), "-iv", &key.iv, "-k", &key.key])?;
    let patched = work.join("iBEC.patched");
    let address = if device.proc() == 4 { "0x40000000" } else { "0x80000000" };
    tools.run(
        "iBoot32Patcher",
        &[
            &dec.display().to_string(),
            &patched.display().to_string(),
            "--rsa",
            "--ticket",
            "-b",
            "rd=md0 -v amfi=0xff cs_enforcement_disable=1",
            "-c",
            "go",
            address,
        ],
    )?;
    let dfu = work.join("pwnediBEC.dfu");
    tools.run("xpwntool", &[&patched.display().to_string(), &dfu.display().to_string(), "-t", &original.display().to_string()])?;
    if !dfu.is_file() {
        return Err(Error::new("patching iBEC failed"));
    }
    Ok(dfu)
}
