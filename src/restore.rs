use crate::config::Paths;
use crate::device::{self, Device, Mode};
use crate::error::{Error, Result};
use crate::fs;
use crate::img3::{self, Unpack};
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
    restore_ipsw(paths, platform, tools, device, &ipsw, custom, update, None)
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
    // powdersn0w images of ios 4 need the ticket of the base written to nor
    let nor_image = if custom && target.drav6 && target.major() == 4 {
        let blob = target.shsh.as_ref().ok_or_else(|| Error::new("select the SHSH blob of the base version first"))?;
        Some(apticket_image(paths, tools, device, blob)?)
    } else {
        None
    };
    restore_ipsw(paths, platform, tools, device, ipsw, custom, false, nor_image.as_deref())
}

#[allow(clippy::too_many_arguments)]
fn restore_ipsw(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    ipsw: &Path,
    custom: bool,
    update: bool,
    nor_image: Option<&Path>,
) -> Result<()> {
    check_ipsw_file(ipsw)?;
    let ipsw = std::path::absolute(ipsw).map_err(|e| Error::io(ipsw, "resolve the IPSW path", e))?;
    if !custom {
        enter_recovery(paths, platform, tools, device)?;
    }
    // ios 3 and 4 on the ipad, and the powdersn0w ipod touch 4, only restore from a patched
    // boot chain that is already running
    let chain = device.product.starts_with("iPad") || (device.product == "iPod4,1" && nor_image.is_some());
    if custom && chain && matches!(ipsw_major(&ipsw), Some(3 | 4)) {
        // the a5 of the ipad 2 already runs a pwned iBSS
        if !device.product.starts_with("iPad2,") {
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
    if let Some(image) = nor_image {
        args.extend(["--nor-image".into(), image.display().to_string()]);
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

// the ecid sits little endian in der tag 0x81 of the ticket
pub fn ticket_ecid(ticket: &[u8]) -> Option<u64> {
    let at = ticket.windows(2).position(|pair| pair == [0x81, 0x08])? + 2;
    Some(u64::from_le_bytes(ticket.get(at..at + 8)?.try_into().ok()?))
}

const SCAB_SIZE: usize = 0x1200;

// iboot ignores a short image, the padding goes inside the data tag so the header stays valid
pub fn pad_scab(image: &mut Vec<u8>) -> Result<()> {
    let bad = || Error::new("failed to pad the APTicket image");
    let word = |image: &[u8], at: usize| -> Result<usize> {
        let bytes = image.get(at..at + 4).ok_or_else(bad)?;
        Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| bad())?) as usize)
    };
    if !image.starts_with(b"3gmI") || image.len() > 0x1000 {
        return Ok(());
    }
    let end = 20 + word(image, 8)?;
    let (mut at, mut last) = (20, 0);
    while at < end {
        let size = word(image, at + 4)?;
        if size < 12 {
            return Err(bad());
        }
        last = at;
        at += size;
    }
    if at != end || end > image.len() || image.get(last..last + 4) != Some(b"ATAD".as_slice()) {
        return Err(bad());
    }
    let tag_size = word(image, last + 4)? + SCAB_SIZE - end;
    image.resize(SCAB_SIZE, 0);
    for (at, value) in [(last + 4, tag_size), (4, SCAB_SIZE), (8, SCAB_SIZE - 20)] {
        image[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    Ok(())
}

// the ticket of the base blob as an image that idevicerestore writes to nor
fn apticket_image(paths: &Paths, tools: &Toolbox, device: &Device, blob: &Path) -> Result<PathBuf> {
    let value = crate::plist::parse(&fs::read(blob)?)?;
    let Some(crate::plist::Value::Data(ticket)) = value.get("APTicket") else {
        return Err(Error::new(format!("{} has no APTicket", blob.display())));
    };
    let ecid = device.ecid.ok_or_else(|| Error::new("the device ECID is needed to check the APTicket"))?;
    if ticket_ecid(ticket) != Some(ecid) {
        return Err(Error::new("the APTicket belongs to another device"));
    }
    let work = paths.tmp.join("apticket");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    fs::write(&work.join("apticket.der"), ticket)?;
    let template = std::path::absolute(paths.resource("firmware/src/scab_template.img3"))
        .map_err(|e| Error::new(format!("cannot resolve the APTicket template: {e}")))?;
    let image = work.join("applelogoT.img3");
    img3::pack(tools, Path::new("apticket.der"), &image, &template, &work)?;
    let mut bytes = fs::read(&image)?;
    pad_scab(&mut bytes)?;
    fs::write(&image, &bytes)?;
    std::path::absolute(&image).map_err(|e| Error::io(&image, "resolve the APTicket image", e))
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
    // the apple tv chips do not follow their names
    let proc = match device.product.as_str() {
        "AppleTV2,1" => 4,
        "AppleTV3,1" => 5,
        "AppleTV3,2" => 6,
        _ => device.proc(),
    };
    if device.mode == Mode::Dfu {
        let pwnd = irecovery_field(tools, "PWND")?;
        if !pwnd.is_empty() {
            crate::ui::log("Device seems to be already in pwned DFU mode");
            if matches!(proc, 5 | 6) {
                return send_unpacked_ibss(paths, platform, tools, device, proc, &pwnd);
            }
            if (7..=device::PROC_CHECKM8).contains(&proc) && pwnd == "gaster" {
                tools.run("gaster", &["reset"])?;
            }
            return Ok(());
        }
        // a pwned iBSS keeps running in DFU mode without any tag, its SRTG is no longer iBoot
        if proc <= device::PROC_32BIT
            && !device.product.starts_with("AppleTV")
            && !irecovery_field(tools, "SRTG")?.starts_with("iBoot")
        {
            crate::ui::log("No SRTG for the device in DFU mode, it looks like pwned iBSS mode");
            return Ok(());
        }
    } else {
        if device.mode == Mode::Normal {
            enter_recovery(paths, platform, tools, device)?;
        }
    }

    // these need the exploit to be sent by an external board
    if proc == 5 || (matches!(proc, 12 | 13) && device.usbliter8()) {
        if device.mode != Mode::Dfu {
            crate::dfu::enter(tools, device)?;
        }
        if proc == 5 {
            wait_for_board(tools, "checkm8-a5", "RP2040/Pi Pico")?;
            let pwnd = irecovery_field(tools, "PWND")?;
            return send_unpacked_ibss(paths, platform, tools, device, proc, &pwnd);
        }
        return wait_for_board(tools, "usbliter8", "RP2350/Pi Pico 2");
    }
    if !matches!(proc, 4 | 6..=11) {
        return Err(Error::new("this processor is not supported for pwnDFU"));
    }
    if device.mode != Mode::Dfu {
        crate::dfu::enter(tools, device)?;
    }

    crate::ui::log("Placing device in pwnDFU mode using pwnagetool");
    crate::ui::print("* If pwning gets stuck, cancel, enter DFU mode again and retry");
    let status = pwnagetool(platform, tools)?.arg("-p").status()?;
    let pwnd = irecovery_field(tools, "PWND")?;
    if !pwnd.is_empty() {
        crate::ui::log("Found device in pwned DFU mode.");
        return if proc == 6 { send_unpacked_ibss(paths, platform, tools, device, proc, &pwnd) } else { Ok(()) };
    }
    // a6 lands in pwned iBSS without a PWND tag
    if proc == 6 && status == 0 && !irecovery_field(tools, "SRTG")?.starts_with("iBoot") {
        crate::ui::log("Found the device in pwned iBSS mode");
        return Ok(());
    }
    Err(Error::new("failed to enter pwnDFU mode").hint("* Force restart the device, enter DFU mode and try again"))
}

pub fn pwnagetool(platform: &Platform, tools: &Toolbox) -> Result<CommandSpec> {
    if platform.host == crate::platform::Host::Linux {
        // the exploit needs the old enumeration order of the kernel
        let parameter = "/sys/module/usbcore/parameters/old_scheme_first";
        if std::fs::read_to_string(parameter).is_ok_and(|value| value.trim() != "Y") {
            if let Err(error) = platform.elevate(CommandSpec::new("tee").arg(parameter).input("Y\n")).and_then(|command| command.run_streamed()) {
                crate::ui::warn(&format!("Could not set {parameter}, pwning may fail: {}", error.message));
            }
        }
        // libusb on arm boards needs root for the control transfers
        if platform.arch != "x86_64" {
            return platform.elevate(tools.command("pwnagetool")?);
        }
    }
    tools.command("pwnagetool")
}

// a5 and a6 have to be running a pwned iBSS before anything else is sent
fn send_unpacked_ibss(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    proc: u8,
    pwnd: &str,
) -> Result<()> {
    let packed = patch_ibss(paths, platform, tools, device)?;
    let raw = packed.with_extension("");
    let sent = if pwnd.ends_with("wnder") {
        crate::ui::log("Sending packed iBSS...");
        pwnagetool(platform, tools)?.arg("-l").arg(&packed).run_streamed()
    } else if proc == 6 && pwnd == "meowing" {
        crate::ui::log("Sending iBSS...");
        tools.run("irecovery", &["-f", &packed.display().to_string()])
    } else {
        crate::ui::log("Sending unpacked iBSS...");
        pwnagetool(platform, tools)?.arg("-l").arg(&raw).run_streamed()
    };
    sent.map_err(|error| error.hint("* Exit DFU mode, enter pwned DFU mode again and retry"))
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
    fs::copy(&pwned.with_extension(""), &target)?;
    fs::write_string(&script, &format!("chmod +x /tmp/{}\n/tmp/{} /tmp/pwnediBSS\n", tool_name, tool_name))?;
    crate::ssh::scp(tools, forward.port, "root", password, &[&kloader, &target, &script], "/tmp")?;
    crate::ui::log("Running kloader");
    let _ = crate::ssh::ssh(tools, forward.port, "root", password, "bash /tmp/kloaders");
    wait_for_mode(tools, Mode::Dfu, 60)?;
    crate::ui::log("Found the device in kDFU mode");
    Ok(())
}

// the firmware the pwned boot loaders are made from
fn loader_build(device: &Device) -> String {
    let (_, build) = device.latest_image().unwrap_or(("10.3.3", "14G60"));
    if device.product.starts_with("AppleTV") {
        "10B809".to_string()
    } else if device.proc() == 4 {
        build.to_string()
    } else {
        "12H321".to_string()
    }
}

// downloads one boot loader and unpacks its payload next to the original
fn fetch_loader(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    name: &str,
) -> Result<PathBuf> {
    let build = loader_build(device);
    let release = ipsw::release(paths, platform, &device.product, &build)?;
    let keys = crate::keys::fetch(paths, platform, &device.product, &build)?;
    let key = keys
        .get(name)
        .ok_or_else(|| Error::new(format!("{name} key is missing for {build}")))?;
    let work = paths.tmp.join(format!("{name}-patch"));
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    let original = work.join(name);
    tools
        .command("pzb")?
        .args(["-g", &format!("Firmware/dfu/{}", key.filename), "-o"])
        .arg(&original)
        .arg(&release.url)
        .cwd(&work)
        .run_streamed()?;
    if fs::size(&original) == 0 {
        return Err(Error::new(format!("downloading {name} failed")));
    }
    img3::unpack(tools, &device.product, &original, &work.join(format!("{name}.dec")), Some(key), Unpack::Payload, &work)?;
    Ok(work)
}

// the packed iBSS for irecovery, the bare payload for kloader and pwnagetool sits next to it
pub fn patch_ibss(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    let work = fetch_loader(paths, platform, tools, device, "iBSS")?;
    let patched = work.join("pwnediBSS");
    img3::kairos(tools, &work.join("iBSS.dec"), &patched, &["--rsa"], &work)?;
    let packed = work.join("pwnediBSS.dfu");
    img3::pack(tools, &patched, &packed, &work.join("iBSS"), &work)?;
    let saved = paths.saved.join(&device.product);
    fs::create_dir(&saved)?;
    fs::copy(&patched, &saved.join("pwnediBSS"))?;
    fs::copy(&packed, &saved.join("pwnediBSS.dfu"))?;
    Ok(packed)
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
    fn a_short_apticket_image_grows_inside_its_data_tag() {
        // header, then one DATA tag of 4 payload bytes
        let mut image = b"3gmI".to_vec();
        for word in [36u32, 16, 0] {
            image.extend(word.to_le_bytes());
        }
        image.extend(*b"BACS");
        image.extend(*b"ATAD");
        for word in [16u32, 4] {
            image.extend(word.to_le_bytes());
        }
        image.extend([1, 2, 3, 4]);
        pad_scab(&mut image).unwrap();
        assert_eq!(image.len(), 0x1200);
        assert_eq!(&image[4..12], &[0x00, 0x12, 0, 0, 0xec, 0x11, 0, 0]);
        assert_eq!(u32::from_le_bytes(image[24..28].try_into().unwrap()), 0x1200 - 20);
        assert!(pad_scab(&mut b"3gmI".to_vec()).is_err());
    }

    #[test]
    fn the_ticket_ecid_is_read_little_endian() {
        assert_eq!(ticket_ecid(&[0x30, 0x81, 0x08, 0x2a, 0, 0, 0, 0, 0, 0, 0]), Some(42));
        assert_eq!(ticket_ecid(&[0x81, 0x08, 1]), None);
    }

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
    // an a5 that left the board still needs its iBSS
    if device.mode == Mode::Dfu && device.proc() != 5 {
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
    let work = fetch_loader(paths, platform, tools, device, "iBEC")?;
    let patched = work.join("iBEC.patched");
    let address = if device.proc() == 4 { "0x40000000" } else { "0x80000000" };
    img3::kairos(
        tools,
        &work.join("iBEC.dec"),
        &patched,
        &["--rsa", "--ticket", "-b", "rd=md0 serial=3 amfi=0xff cs_enforcement_disable=1", "-c", "go", address],
        &work,
    )?;
    let dfu = work.join("pwnediBEC.dfu");
    img3::pack(tools, &patched, &dfu, &work.join("iBEC"), &work)?;
    Ok(dfu)
}
