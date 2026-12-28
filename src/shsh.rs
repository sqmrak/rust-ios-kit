use crate::config::Paths;
use crate::device::{self, Device};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::platform::Platform;
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};

pub fn save(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    version: &str,
    build: &str,
) -> Result<PathBuf> {
    save_ticket(paths, platform, tools, device, version, build, None)
}

pub fn save_baseband(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    version: &str,
    build: &str,
) -> Result<PathBuf> {
    crate::actions::ensure_normal(device)?;
    let serial = tools.ideviceinfo(&["-k", "BasebandSerialNumber"])?;
    if serial.is_empty() || !serial.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')) {
        return Err(Error::new("could not read a valid BasebandSerialNumber"));
    }
    save_ticket(paths, platform, tools, device, version, build, Some(&serial))
}

fn save_ticket(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    version: &str,
    build: &str,
    baseband_serial: Option<&str>,
) -> Result<PathBuf> {
    let ecid = device.ecid.ok_or_else(|| Error::new("the device ECID is required to save blobs"))?;
    if version.is_empty() || build.is_empty() {
        return Err(Error::new("no target version or build for blob saving"));
    }
    let version = device::validate_version(version)?;
    let build = device::validate_build(build)?;
    let version = version.as_str();
    let build = build.as_str();
    if baseband_serial.is_none() {
        if let Some(existing) = find_existing(paths, device, version, build, ecid, None) {
            crate::ui::log(&format!("Found existing saved {} blobs: {}", version, existing.display()));
            return Ok(existing);
        }
    }

    let manifest = manifest(paths, platform, tools, device, version, build)?;
    let mut args: Vec<String> = vec![
        "-d".into(),
        device.product.clone(),
        "-i".into(),
        version.to_string(),
        "-e".into(),
        ecid.to_string(),
        "-m".into(),
        manifest.display().to_string(),
        "-o".into(),
        "-s".into(),
        "-B".into(),
        format!("{}ap", device.model),
    ];
    if device.proc() > device::PROC_CHECKM8 {
        crate::ui::log("A12+ device detected. Additional arguments are required.");
        let generator = crate::ui::read_line("Enter generator (press Enter to use all 1s): ")?;
        let generator = if generator.trim().is_empty() { "0x1111111111111111" } else { generator.trim() };
        let mut nonce = String::new();
        while nonce.is_empty() {
            nonce = crate::ui::read_line("Enter entangled nonce (output from aes_nonce): ")?;
        }
        args.extend(["-g".into(), generator.to_string(), "-8".into(), nonce.clone()]);
        let cryptex_generator = crate::ui::read_line("Enter cryptex generator (press Enter to use all 1s): ")?;
        let cryptex_generator = if cryptex_generator.trim().is_empty() {
            "0x11111111111111111111111111111111".to_string()
        } else {
            cryptex_generator.trim().to_string()
        };
        let mut cryptex_nonce = String::new();
        while cryptex_nonce.is_empty() {
            cryptex_nonce = crate::ui::read_line("Enter entangled cryptex nonce (output from aes_cryptex_nonce): ")?;
        }
        args.extend(["-x".into(), cryptex_generator, "-t".into(), cryptex_nonce]);
    } else {
        args.extend(["-g".into(), "0x1111111111111111".into()]);
    }
    if let Some(serial) = baseband_serial {
        args.extend(["-c".into(), serial.into()]);
    } else {
        args.push("-b".into());
    }

    let tmp = paths.tmp.join("shsh");
    fs::remove_dir(&tmp)?;
    fs::create_dir(&tmp)?;
    let mut command = tools.command("tsschecker")?;
    for arg in &args {
        command = command.arg(arg);
    }
    crate::ui::log(&format!("Running tsschecker with command: {}", command.display()));
    command.cwd(&tmp).run_streamed()?;
    let found = find_in(&tmp, ecid)?;
    let filename = found
        .file_name()
        .ok_or_else(|| Error::new("tsschecker produced a path without a name"))?
        .to_os_string();
    let folder = paths.saved.join("shsh");
    let folder = if baseband_serial.is_some() { folder.join("baseband") } else { folder };
    let dest = folder.join(filename);
    fs::copy(&found, &dest)?;
    crate::ui::log(&format!("Successfully saved {} blobs: {}", version, dest.display()));
    Ok(dest)
}

pub fn save_apnonce(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    version: &str,
    build: &str,
    apnonce: &str,
) -> Result<PathBuf> {
    let ecid = device.ecid.ok_or_else(|| Error::new("the device ECID is required to save blobs"))?;
    let version = device::validate_version(version)?;
    let build = device::validate_build(build)?;
    let manifest = manifest(paths, platform, tools, device, &version, &build)?;
    let mut command = tools.command("tsschecker")?;
    command = command
        .args(["-d", &device.product, "-i", &version, "-e", &ecid.to_string(), "-m"])
        .arg(manifest)
        .args(["-o", "-s", "-B", &format!("{}ap", device.model), "--apnonce", apnonce]);
    // a12 and newer entangle the generator, only the nonce itself can be asked for
    if device.proc() <= device::PROC_CHECKM8 {
        command = command.args(["-g", "0x1111111111111111"]);
    }
    let tmp = paths.tmp.join("shsh-apnonce");
    fs::remove_dir(&tmp)?;
    fs::create_dir(&tmp)?;
    command.cwd(&tmp).run_streamed()?;
    let found = find_in(&tmp, ecid)?;
    let dest = paths.saved.join("shsh").join(found.file_name().unwrap_or_default());
    fs::copy(&found, &dest)?;
    Ok(dest)
}

pub fn manifest(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    version: &str,
    build: &str,
) -> Result<PathBuf> {
    let resource = paths.resource(format!("manifest/BuildManifest_{}_{}.plist", device.product, version));
    if resource.is_file() {
        return Ok(resource);
    }
    let saved = paths.saved.join(&device.product).join(format!("{}.plist", build));
    if saved.is_file() {
        return Ok(saved);
    }
    // a local IPSW is the cheapest source of the manifest
    let local = local_ipsw(paths, device, build);
    if let Some(local) = &local {
        let tmp = paths.tmp.join(format!("manifest-{}.plist", build));
        if ipsw::extract_member(local, "BuildManifest.plist", &tmp).is_ok() {
            fs::copy(&tmp, &saved)?;
            return Ok(saved);
        }
    }
    let release = ipsw::release(paths, platform, &device.product, build)?;
    let tmp = paths.tmp.join(format!("{}.plist", build));
    crate::ui::log(&format!("Downloading BuildManifest.plist from {}", release.url));
    let command = tools.command("pzb")?;
    command
        .args(["-g", "BuildManifest.plist", "-o"])
        .arg(&tmp)
        .arg(&release.url)
        .cwd(&paths.tmp)
        .run_streamed()?;
    if !tmp.is_file() {
        return Err(Error::new(format!("failed to download BuildManifest.plist for {} {}", device.product, build)));
    }
    fs::copy(&tmp, &saved)?;
    Ok(saved)
}

fn local_ipsw(paths: &Paths, device: &Device, build: &str) -> Option<PathBuf> {
    let pattern = format!("{}*{}_Restore.ipsw", device.product, build);
    let mut candidates = Vec::new();
    for dir in [&paths.root, &paths.saved, &paths.tmp] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if glob_match(&pattern, &name) {
                    candidates.push(entry.path());
                }
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn find_existing(paths: &Paths, device: &Device, version: &str, build: &str, ecid: u64, apnonce: Option<&str>) -> Option<PathBuf> {
    let dir = paths.saved.join("shsh");
    let prefix = format!("{}_{}_", ecid, type_name(&device.product));
    let model = format!("{}ap_{}-{}_", device.model, version, build);
    for entry in std::fs::read_dir(&dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.contains(&model) && is_blob_file(&entry.path()) && fs::size(&entry.path()) > 0 {
            if let Some(nonce) = apnonce {
                if !name.contains(nonce) {
                    continue;
                }
            }
            return Some(entry.path());
        }
    }
    None
}

fn is_blob_file(path: &Path) -> bool {
    path.is_file() && matches!(path.extension().and_then(|ext| ext.to_str()), Some("shsh" | "shsh2"))
}

fn find_in(dir: &Path, ecid: u64) -> Result<PathBuf> {
    let needle = format!("{}_", ecid);
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| Error::io(dir, "read the blob directory", e))? {
        let path = entry.map_err(|e| Error::io(dir, "read a blob entry", e))?.path();
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if (name.starts_with(&needle) || name.starts_with(&format!("{}-", ecid)))
            && is_blob_file(&path) && fs::size(&path) > 0
        {
            found.push(path);
        }
    }
    found
        .into_iter()
        .max_by_key(|p| fs::size(p))
        .ok_or_else(|| Error::new("saving blobs failed, tsschecker produced no .shsh file")
            .hint("* Run the command again and keep the full output"))
}

fn type_name(product: &str) -> String {
    if product.starts_with("AppleTV") {
        let lower = product.to_ascii_lowercase();
        let mut chars = lower.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
        }
    }
    product.to_string()
}

fn glob_match(pattern: &str, name: &str) -> bool {
    // only the star patterns used by the local IPSW lookup
    if let Some((prefix, suffix)) = pattern.split_once('*') {
        name.starts_with(prefix) && name.ends_with(suffix)
    } else {
        pattern == name
    }
}

pub fn nonce(tools: &Toolbox) -> Option<String> {
    let text = tools.irecovery(&["-q"]).ok()?;
    device::field(&device::parse_fields(&text), "NONC").map(str::to_string)
}

pub fn device_with_apnonce(tools: &Toolbox) -> Option<String> {
    nonce(tools)
}

pub fn run_tsschecker_raw(tools: &Toolbox, args: &[String], cwd: &Path) -> Result<()> {
    let mut command = tools.command("tsschecker")?;
    for arg in args {
        command = command.arg(arg);
    }
    command.cwd(cwd).run_streamed()
}

pub fn verify_ticket(path: &Path) -> Result<()> {
    if fs::size(path) == 0 {
        return Err(Error::new(format!("the blob file is empty: {}", path.display())));
    }
    let bytes = fs::read(path)?;
    if !matches!(crate::plist::parse(&bytes), Ok(crate::plist::Value::Dict(_))) {
        return Err(Error::new(format!("the blob is not a property list dictionary: {}", path.display())));
    }
    Ok(())
}

pub fn list(paths: &Paths) -> Result<Vec<PathBuf>> {
    let dir = paths.saved.join("shsh");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    fs::list_dir(&dir)
}

pub fn first_line(path: &Path) -> Result<String> {
    fs::read_first_line(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appletv_type_matches_apple() {
        assert_eq!(type_name("AppleTV2,1"), "Appletv2,1");
    }

    #[test]
    fn glob_matches_build_lookup() {
        assert!(glob_match("iPhone8,1*14G60_Restore.ipsw", "iPhone8,1_10.3.3_14G60_Restore.ipsw"));
        assert!(!glob_match("iPhone8,1*14G60_Restore.ipsw", "iPhone8,1_10.3.3_14G61_Restore.ipsw"));
    }
}

// onboard blobs on a jailbroken 64-bit device are the img4 manifest copied from
// the device disk. the ssh session needs iproxy because usbmuxd exposes it there
pub fn convert_raw(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    raw: &Path,
    version: &str,
    build: &str,
) -> Result<PathBuf> {
    device::validate_product(&device.product)?;
    let ecid = device.ecid.ok_or_else(|| Error::new("set the ECID before converting a raw dump"))?;
    let version = device::validate_version(version)?;
    let build = device::validate_build(build)?;
    if !raw.is_file() || fs::size(raw) == 0 {
        return Err(Error::new(format!("the raw dump is missing or empty: {}", raw.display())));
    }
    let raw = std::path::absolute(raw).map_err(|e| Error::io(raw, "resolve the dump path", e))?;
    let work = paths.tmp.join("convert-shsh");
    fs::create_dir(&work)?;
    let output = work.join("converted.shsh");
    if raw == output {
        return Err(Error::new("the dump path points to the conversion output"));
    }
    fs::remove_file(&output)?;
    let suffix = if device.is_32bit() {
        let manifest = manifest(paths, platform, tools, device, &version, &build)?;
        let metadata = crate::plist::parse(&fs::read(&manifest)?)?;
        if metadata.get("ProductBuildVersion").and_then(crate::plist::Value::as_str) != Some(&build)
            || metadata.get("ProductVersion").and_then(crate::plist::Value::as_str) != Some(&version)
        {
            return Err(Error::new(format!("{} is not a manifest for iOS {} ({})", manifest.display(), version, build)));
        }
        tools.command("ticket")?.arg(&raw).arg(&output).arg(&manifest).run_streamed()?;
        if device::version_major(&version) < 10 {
            tools.command("validate")?.arg(&output).arg(&manifest).run_streamed()?;
        }
        "shsh"
    } else {
        tools.command("img4tool")?.args(["--convert", "-s"]).arg(&output).arg(&raw).run_streamed()?;
        "shsh2"
    };

    verify_ticket(&output)?;
    let dir = paths.saved.join("shsh");
    fs::create_dir(&dir)?;
    let dest = dir.join(format!("{}-{}-{}-{}.{}", ecid, device.product, version, build, suffix));
    let mut input = std::fs::File::open(&output).map_err(|e| Error::io(&output, "open the converted blob", e))?;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&dest)
        .map_err(|e| Error::io(&dest, "create the converted blob", e))?;
    if let Err(error) = std::io::copy(&mut input, &mut file) {
        drop(file);
        fs::remove_file(&dest)?;
        return Err(Error::io(&dest, "write the converted blob", error));
    }
    Ok(dest)
}

pub fn save_onboard(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    pwned_recovery: bool,
) -> Result<PathBuf> {
    if device.proc() <= device::PROC_32BIT {
        return save_onboard32(paths, platform, tools, device, pwned_recovery);
    }
    if device.mode != crate::device::Mode::Normal {
        return Err(Error::new("onboard blobs need a jailbroken device in Normal mode"));
    }
    let _ = platform;
    let password = crate::ui::read_password("Enter the SSH password (press Enter for alpine): ")?;
    let password = if password.trim().is_empty() { "alpine" } else { password.trim() };
    let user = if device.version_major() >= 15 { "mobile" } else { "root" };
    let forward = crate::ssh::forward(tools, paths, 6414, 22)?;
    crate::ssh::wait(tools, forward.port, user, password, std::time::Duration::from_secs(20))?;
    let disk = if device.version_major() >= 16 { "/dev/disk2" } else { "/dev/disk1" };
    let command = if user == "mobile" {
        format!("echo '{}' | sudo -S cat {}", password, disk)
    } else {
        format!("cat {}", disk)
    };
    crate::ui::log("Dumping the onboard manifest");
    let bytes = crate::ssh::capture_bytes(tools, forward.port, user, password, &command)?;
    if bytes.is_empty() {
        return Err(Error::new("the onboard dump is empty"));
    }
    let dir = paths.saved.join("shsh");
    fs::create_dir(&dir)?;
    let raw = paths.tmp.join("onboard.raw");
    fs::write(&raw, &bytes)?;
    let safe_version = device::validate_version(&device.version).unwrap_or_else(|_| "unknown".to_string());
    let out = dir.join(format!(
        "{}-{}-{}.shsh2",
        device.ecid.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
        device.product,
        safe_version
    ));
    let command = tools.command("img4tool")?;
    command.args(["--convert", "-s"]).arg(&out).arg(&raw).run_streamed()?;
    if !out.is_file() {
        return Err(Error::new("converting the onboard dump failed")
            .hint("* The raw dump is kept in the tmp directory"));
    }
    Ok(out)
}

// the cydia tss server kept blobs for many old builds. check each build the device
// ever received, as the original did, and keep the ones the server answers
pub fn save_cydia(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
) -> Result<Vec<PathBuf>> {
    device::validate_product(&device.product)?;
    let ecid = device.ecid.ok_or_else(|| Error::new("the device ECID is required"))?;
    let list = crate::ipsw::firmwares(platform, &device.product)?;
    let dir = paths.saved.join("shsh");
    fs::create_dir(&dir)?;
    let work = paths.tmp.join("cydia");
    let mut saved = Vec::new();
    let mut last_failure = None;
    for firmware in list {
        let build = firmware.build;
        if !(build.starts_with('7') || build.starts_with('8') || build.starts_with('9') || build.starts_with("10")) {
            continue;
        }
        if build == "10B329" || build == "10B350" {
            continue;
        }
        let build = device::validate_build(&build)?;
        let dest = dir.join(format!("{}-{}-{}.shsh", ecid, device.product, build));
        if dest.is_file() {
            verify_ticket(&dest)?;
            saved.push(dest);
            continue;
        }
        let tmp = work.join(&build);
        fs::remove_dir(&tmp)?;
        fs::create_dir(&tmp)?;
        let command = tools.command("tsschecker")?
            .args(["-d", &device.product, "-e", &ecid.to_string(), "--server-url", "http://cydia.saurik.com/TSS/controller?action=2/", "-s", "-g", "0x1111111111111111", "--buildid", &build, "-b"]);
        let outcome = command.cwd(&tmp).run_capture()
            .and_then(|_| find_in(&tmp, ecid))
            .and_then(|found| {
                verify_ticket(&found)?;
                fs::copy(&found, &dest)
            });
        match outcome {
            Ok(()) => saved.push(dest),
            Err(error) => {
                crate::ui::trace(&format!("Cydia {}: {}", build, error.message));
                last_failure = Some(error);
            }
        }
        fs::remove_dir(&tmp)?;
    }
    if saved.is_empty() {
        return Err(last_failure.unwrap_or_else(|| Error::new("Cydia returned no blobs for this device")));
    }
    Ok(saved)
}


fn save_onboard32(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    pwned_recovery: bool,
) -> Result<PathBuf> {
    let ecid = device.ecid.ok_or_else(|| Error::new("the ECID is required"))?;
    let work = paths.tmp.join("onboard32");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    let mut mode = device.mode;
    if mode != crate::device::Mode::Dfu {
        crate::restore::enter_pwned(paths, platform, tools, device)?;
        mode = crate::device::Mode::Dfu;
    }
    let mut booted_dfu = mode;
    if device.proc() == 4 && !pwned_recovery {
        let ibss = crate::restore::patch_ibss(paths, platform, tools, device)?;
        tools.run("irecovery", &["-f", &ibss.display().to_string()])?;
        booted_dfu = crate::device::Mode::Dfu;
    }
    let ibec = crate::restore::patch_ibec(paths, platform, tools, device)?;
    tools.run("irecovery", &["-f", &ibec.display().to_string()])?;
    if pwned_recovery {
        tools.run("irecovery", &["-c", "go"])?;
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    crate::restore::wait_for_mode(tools, crate::device::Mode::Recovery, 30)?;
    let _ = booted_dfu;
    let lynx = paths.resource("Lynx32b2_RELEASE.bin");
    if !lynx.is_file() {
        return Err(Error::new(format!("Lynx32 is missing: {}", lynx.display())));
    }
    crate::ui::log("Uploading Lynx32 and dumping the onboard manifest");
    let commands = format!("/upload {}\ngo blob\n/exit\n", lynx.display());
    let mut irec = tools.command("irecovery")?;
    irec = irec.arg("-s").input(commands).cwd(&work);
    irec.run_streamed()?;
    tools.command("irecovery")?.args(["-g"]).arg("dump.raw").cwd(&work).run_streamed()?;
    let raw = work.join("dump.raw");
    if !raw.is_file() {
        return Err(Error::new("the device produced no onboard dump"));
    }
    tools.run("irecovery", &["-n"])?;
    let mut version = device.version.clone();
    let mut build = device.build.clone();
    if version == "Unknown" || version.is_empty() || build.is_empty() {
        build = crate::ui::read_line("Enter the build version of the device: ")?;
        build = device::validate_build(&build)?;
    }
    let manifest = manifest(paths, platform, tools, device, &version, &build)?;
    let metadata = crate::plist::parse(&fs::read(&manifest)?)?;
    if version == "Unknown" || version.is_empty() {
        version = metadata
            .get("ProductVersion")
            .and_then(crate::plist::Value::as_str)
            .ok_or_else(|| Error::new("the build manifest has no ProductVersion"))?
            .to_string();
    }
    let fixed = work.join("dump-fixed.raw");
    let mut bytes = fs::read(&raw)?;
    for magic in [[0x62, 0x6f, 0x62, 0x69], [0x62, 0x67, 0x6f, 0x6c], [0x34, 0x67, 0x6f, 0x6c], [0x62, 0x63, 0x65, 0x72], [0x34, 0x63, 0x65, 0x72]] {
        if let Some(pos) = bytes.windows(4).position(|w| w == magic) {
            bytes[pos..pos + 4].copy_from_slice(&[0x62, 0x6c, 0x6c, 0x69]);
        }
    }
    fs::write(&fixed, &bytes)?;
    let shsh = work.join("dump.shsh");
    tools.run("ticket", &[&fixed.display().to_string(), &shsh.display().to_string(), &manifest.display().to_string()])?;
    if !shsh.is_file() {
        let raw_saved = paths.saved.join("shsh").join(format!("rawdump_{}-{}.raw", ecid, device.product));
        fs::copy(&raw, &raw_saved)?;
        return Err(Error::new("converting the onboard dump failed")
            .hint(format!("* The raw dump is kept at {}", raw_saved.display())));
    }
    if !build.starts_with("14") {
        match tools.run("validate", &[&shsh.display().to_string(), &manifest.display().to_string()]) {
            Ok(()) => {}
            Err(e) => crate::ui::warn(&format!("the saved blob may be invalid: {}", e.message)),
        }
    }
    let dir = paths.saved.join("shsh");
    fs::create_dir(&dir)?;
    let out = dir.join(format!("{}-{}-{}-{}.shsh", ecid, device.product, version, build));
    fs::copy(&shsh, &out)?;
    crate::ui::log(&format!("Successfully saved {} blobs: {}", version, out.display()));
    Ok(out)
}
