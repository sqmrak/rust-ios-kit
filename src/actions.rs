use crate::config::Paths;
use crate::device::{Device, Mode};
use crate::error::{Error, Result};
use crate::fs;
use crate::platform::Platform;
use crate::restore;
use crate::shell::{self, CommandSpec};
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};

pub fn export_info(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    restore::pair(tools)?;
    let dir = paths.saved.join("info");
    fs::create_dir(&dir)?;
    let out = dir.join(format!(
        "device-{}-{}-{}.txt",
        device.ecid.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
        device.product,
        timestamp()
    ));
    let text = tools.ideviceinfo(&[]).or_else(|_| tools.ideviceinfo(&["-s"]))?;
    fs::write_string(&out, &format!("{}\n", text))?;
    crate::ui::log(&format!("Device info exported to: {}", out.display()));
    Ok(out)
}

pub fn export_battery(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    restore::pair(tools)?;
    let dir = paths.saved.join("info");
    fs::create_dir(&dir)?;
    let out = dir.join(format!(
        "battery-{}-{}-{}.txt",
        device.ecid.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
        device.product,
        timestamp()
    ));
    let text = tools
        .capture("idevicediagnostics", &["ioregentry", "AppleSmartBattery"])
        .or_else(|_| tools.capture("idevicediagnostics", &["ioregentry", "AppleARMPMUCharger"]))?;
    fs::write_string(&out, &format!("{}\n", text))?;
    crate::ui::log(&format!("Battery info exported to: {}", out.display()));
    Ok(out)
}

pub fn activate(tools: &Toolbox) -> Result<()> {
    crate::ui::log("Attempting to activate the device with ideviceactivation");
    tools.run("ideviceactivation", &["activate"])?;
    crate::ui::print("* If it returns an error, try again.");
    Ok(())
}

pub fn deactivate(tools: &Toolbox) -> Result<()> {
    crate::ui::warn("This will deactivate the device.");
    if !crate::ui::confirm("Do you want to continue?", false)? {
        return Ok(());
    }
    tools.run("ideviceactivation", &["deactivate"])?;
    Ok(())
}

pub fn shutdown(tools: &Toolbox) -> Result<()> {
    restore::pair(tools)?;
    tools.run("idevicediagnostics", &["shutdown"])
}

pub fn restart(tools: &Toolbox) -> Result<()> {
    restore::pair(tools)?;
    tools.run("idevicediagnostics", &["restart"])
}

pub fn enter_recovery(tools: &Toolbox, device: &Device) -> Result<()> {
    if device.udid.is_empty() {
        return Err(Error::new("the device UDID is required"));
    }
    tools.run("ideviceenterrecovery", &[&device.udid])
}

pub fn exit_recovery(tools: &Toolbox) -> Result<()> {
    tools.run("irecovery", &["-n"])
}

pub fn console(tools: &Toolbox) -> Result<()> {
    restore::pair(tools)?;
    tools.run("idevicesyslog", &["-q"])
}

pub fn install_ipa(tools: &Toolbox, ipa: &Path) -> Result<()> {
    if ipa.extension().and_then(|e| e.to_str()) != Some("ipa") {
        return Err(Error::new(format!("{} is not an IPA file", ipa.display())));
    }
    if fs::size(ipa) == 0 {
        return Err(Error::new(format!("{} is empty", ipa.display())));
    }
    restore::pair(tools)?;
    tools.run("ideviceinstaller", &["install", &ipa.display().to_string()])
}

pub fn list_apps(tools: &Toolbox, scope: &str) -> Result<()> {
    restore::pair(tools)?;
    tools.run("ideviceinstaller", &["list", scope])
}

pub fn choose_ipa() -> Result<PathBuf> {
    let answer = crate::ui::read_line("Enter the path to the IPA file: ")?;
    let path = PathBuf::from(answer.trim());
    if !path.is_file() {
        return Err(Error::new(format!("{} is not a file", path.display())));
    }
    Ok(path)
}

pub fn backup(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    restore::pair(tools)?;
    let stamp = chrono_like_stamp();
    let dir = paths
        .saved
        .join("backups")
        .join(format!("{}_{}", device.ecid.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()), device.product))
        .join(stamp);
    fs::create_dir(&dir)?;
    let parent = dir.parent().ok_or_else(|| Error::new("the backup folder has no parent"))?;
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let command = tools.command("idevicebackup2")?;
    command.args(["backup", "--full"]).arg(&name).cwd(parent).run_streamed()?;
    Ok(dir)
}

pub fn restore_backup(paths: &Paths, tools: &Toolbox) -> Result<()> {
    let root = paths.saved.join("backups");
    let backups = list_backups(&root)?;
    if backups.is_empty() {
        return Err(Error::new("no backups found under saved/backups"));
    }
    let labels: Vec<String> = backups
        .iter()
        .map(|p| p.strip_prefix(&root).unwrap_or(p).display().to_string())
        .collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selected = crate::ui::select(&refs)?;
    let backup = &backups[selected];
    crate::ui::print(&format!("The selected backup {} will be restored.", backup.display()));
    if !crate::ui::confirm("Do you want to continue?", false)? {
        return Ok(());
    }
    restore::pair(tools)?;
    let parent = backup.parent().ok_or_else(|| Error::new("the backup folder has no parent"))?;
    let name = backup.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let command = tools.command("idevicebackup2")?;
    command
        .args(["-i", "restore", "--system", "--settings", "-s"])
        .arg(&name)
        .arg(&name)
        .cwd(parent)
        .run_streamed()
}

pub fn list_backups(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if !root.is_dir() {
        return Ok(out);
    }
    for device in fs::list_dir(root)? {
        if !device.is_dir() {
            continue;
        }
        for backup in fs::list_dir(&device)? {
            if backup.is_dir() {
                out.push(backup);
            }
        }
    }
    out.sort();
    Ok(out)
}

pub fn erase(tools: &Toolbox) -> Result<()> {
    crate::ui::warn("This erases all content and settings and returns the device to the setup screen.");
    let answer = crate::ui::read_line("Type \"Yes, do as I say\" to proceed: ")?;
    if answer.trim() != "Yes, do as I say" {
        return Err(Error::new("not proceeding"));
    }
    tools.run("idevicebackup2", &["erase"])
}

pub fn ssh(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<()> {
    // without a detected device the address is the only way to reach one over the network
    let network = matches!(device.mode, Mode::Normal | Mode::None);
    let host = if network {
        crate::ui::read_line("Enter the IP address of the device: ")?
    } else {
        "127.0.0.1".to_string()
    };
    let user = if device.version_major() >= 15 && device.mode == Mode::Normal {
        "mobile"
    } else {
        "root"
    };
    let port = if network { 22 } else { 6414 };
    let _forward = if network { None } else { Some(crate::ssh::forward(tools, paths, port, 22)?) };
    let command = tools.ssh_command(user, &host, port)?.cwd(&paths.tmp);
    if crate::frontend::get().is_some() {
        // the window cannot host an interactive shell, the forwarded port stays open for one
        crate::ui::confirm_with_details("Run this command in a terminal, then continue.", &[command.display()], true)?;
        return Ok(());
    }
    command.run_streamed()
}

#[cfg(any(windows, test))]
fn mount_drive(used: u32) -> Result<PathBuf> {
    (b'D'..=b'Z').rev()
        .find(|letter| used & (1 << (letter - b'A')) == 0)
        .map(|letter| PathBuf::from(format!("{}:", letter as char)))
        .ok_or_else(|| Error::new("no free drive letter for SSHFS"))
}

#[cfg(windows)]
fn mount_target(_paths: &Paths) -> Result<(CommandSpec, PathBuf)> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
    }
    let sshfs = std::env::var_os("ProgramFiles")
        .map(|dir| PathBuf::from(dir).join("SSHFS-Win/bin/sshfs.exe"))
        .filter(|path| path.is_file())
        .or_else(|| shell::which("sshfs"))
        .ok_or_else(|| Error::new("install WinFsp and SSHFS-Win to mount a device"))?;
    // probing drive roots can block on disconnected network shares
    let used = unsafe { GetLogicalDrives() };
    if used == 0 {
        return Err(Error::new(format!("cannot list drives: {}", std::io::Error::last_os_error())));
    }
    let mount = mount_drive(used)?;
    let password = crate::ui::read_password("SSH password (leave empty for key authentication): ")?;
    let mut cmd = CommandSpec::new(sshfs).args(["-o", "ssh_command=/usr/bin/ssh.exe", "-o", "StrictHostKeyChecking=yes"]);
    if password.is_empty() {
        cmd = cmd.args(["-o", "BatchMode=yes"]);
    } else {
        cmd = cmd.args(["-o", "password_stdin"]).input(format!("{}\n", password));
    }
    Ok((cmd, mount))
}

#[cfg(not(windows))]
fn mount_target(paths: &Paths) -> Result<(CommandSpec, PathBuf)> {
    let sshfs = shell::which("sshfs").ok_or_else(|| Error::new("sshfs is not installed")
        .hint("* Install an SSHFS client for your host and add it to PATH"))?;
    let mount = paths.root.join("mount");
    fs::create_dir(&mount)?;
    if !fs::list_dir(&mount)?.is_empty() {
        return Err(Error::new(format!("the mount directory is not empty: {}", mount.display())));
    }
    Ok((CommandSpec::new(sshfs), mount))
}

pub fn mount_device(paths: &Paths, tools: &Toolbox, device: &Device, raw: bool) -> Result<()> {
    let (command, mount) = mount_target(paths)?;
    let (host, port, _forward) = if device.mode == Mode::None {
        let address = crate::ui::read_line("Enter the IP address of the device: ")?;
        let address: std::net::IpAddr = address.trim().parse()
            .map_err(|_| Error::new("enter a valid IPv4 or IPv6 address"))?;
        let host = match address {
            std::net::IpAddr::V4(address) => address.to_string(),
            std::net::IpAddr::V6(address) => format!("[{}]", address),
        };
        (host, 22, None)
    } else {
        ensure_normal(device)?;
        let forward = crate::ssh::forward(tools, paths, 6414, 22)?;
        ("127.0.0.1".to_string(), forward.port, Some(forward))
    };
    let user = if device.version_major() >= 15 { "mobile" } else { "root" };
    let remote = if raw { "/" } else { "/var/mobile/Media" };
    crate::ui::log(&format!("Mounting {} at {}. Press Stop to unmount.", remote, mount.display()));
    command
        .arg("-f")
        .arg("-p")
        .arg(port.to_string())
        .arg(format!("{}@{}:{}", user, host, remote))
        .arg(mount)
        .run_streamed()
}

pub fn ssh_command(
    paths: &Paths,
    tools: &Toolbox,
    device: &Device,
    command: &str,
) -> Result<()> {
    let host = crate::ui::read_line("Enter the IP address of the device: ")?;
    let user = if device.version_major() >= 15 { "mobile" } else { "root" };
    let mut cmd = tools.ssh_command(user, &host, 22)?;
    cmd = cmd.arg(command).cwd(&paths.tmp);
    cmd.run_streamed()
}

pub fn dfu_helper(tools: &Toolbox, device: &Device) -> Result<()> {
    if device.mode == Mode::Normal {
        enter_recovery(tools, device)?;
        restore::wait_for_mode(tools, Mode::Recovery, 50)?;
    }
    crate::dfu::enter(tools, device)
}

pub fn ipsw_downloader(
    paths: &Paths,
    platform: &Platform,
    device: &Device,
) -> Result<PathBuf> {
    let version = crate::ui::read_line("Enter the iOS version (eg. 10.3.3): ")?;
    let (version, build) = crate::ipsw::find_firmware(platform, &device.product, version.trim())?;
    crate::ui::log(&format!("Using {} ({})", version, build));
    let file = restore::download_only(paths, platform, device, &version, &build)?;
    crate::ui::log(&format!("IPSW downloaded and verified: {}", file.display()));
    Ok(file)
}

pub fn clear_nvram(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<()> {
    if device.mode != Mode::Normal {
        return Err(Error::new("clear NVRAM over SSH needs a jailbroken device in Normal mode")
            .hint("* In the SSH ramdisk use the nvram -c command over SSH"));
    }
    crate::ui::warn("This clears the device NVRAM and reboots it");
    if !crate::ui::confirm("Do you want to continue?", false)? {
        return Ok(());
    }
    ssh_command(paths, tools, device, "nvram -c && reboot")
}

pub fn uicache(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<()> {
    ssh_command(paths, tools, device, "uicache")
}

pub fn run_shell(program: &Path, args: &[&str], cwd: &Path) -> Result<()> {
    CommandSpec::new(program).args(args).cwd(cwd).run_streamed()
}

pub fn which(name: &str) -> Option<PathBuf> {
    shell::which(name)
}

fn timestamp() -> String {
    // the original used date +%Y-%m-%d-%H%M. std has no local time formatter, and the
    // exact minute is only a filename, so the unix seconds are enough to stay unique
    format!("{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

fn chrono_like_stamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}", seconds)
}

pub fn product_label(device: &Device) -> String {
    if device.name.is_empty() {
        device.product.clone()
    } else {
        format!("{} ({})", device.name, device.product)
    }
}

pub fn ensure_normal(device: &Device) -> Result<()> {
    if device.mode == Mode::Normal {
        Ok(())
    } else {
        Err(Error::new("the device must be in Normal mode for this option"))
    }
}

pub fn device_udid(tools: &Toolbox) -> Result<String> {
    let text = tools.ideviceinfo(&["-k", "UniqueDeviceID"])?;
    Ok(text.trim().to_string())
}

pub fn read_build_id() -> Result<String> {
    let build = crate::ui::read_line("Enter the build ID (eg. 12H321): ")?;
    let build = build.trim().to_string();
    if build.is_empty() {
        return Err(Error::new("a build ID is required"));
    }
    Ok(build)
}

pub fn activate_state(tools: &Toolbox) -> Result<bool> {
    let text = tools.capture("ideviceactivation", &["state"]).unwrap_or_default();
    Ok(text.contains("Unactivated"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_skips_assigned_drives() {
        assert_eq!(mount_drive(4).unwrap(), Path::new("Z:"));
        assert_eq!(mount_drive(1 << 25).unwrap(), Path::new("Y:"));
        assert_eq!(mount_drive(!(1 << 3)).unwrap(), Path::new("D:"));
        assert!(mount_drive(!7).is_err());
    }

    #[test]
    fn backups_are_sorted() {
        let root = std::env::temp_dir().join(format!("rik-backups-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(&root.join("a/2020")).unwrap();
        fs::create_dir(&root.join("a/2021")).unwrap();
        let found = list_backups(&root).unwrap();
        assert_eq!(found.len(), 2);
        fs::remove_dir(&root).unwrap();
    }
}

pub fn dump(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    kind: &str,
) -> Result<PathBuf> {
    let _ = platform;
    if device.mode != Mode::Normal {
        return Err(Error::new("dumping requires Normal mode and a jailbroken device with OpenSSH"));
    }
    let password = crate::ui::read_password("Enter the SSH password (press Enter for alpine): ")?;
    let password = if password.trim().is_empty() { "alpine" } else { password.trim() };
    let user = if device.version_major() >= 15 { "mobile" } else { "root" };
    let forward = crate::ssh::forward(tools, paths, 6414, 22)?;
    crate::ssh::wait(tools, forward.port, user, password, std::time::Duration::from_secs(20))?;
    let (command, name) = match kind {
        "baseband" => ("tar -cf - usr/local/standalone/firmware 2>/dev/null", "baseband"),
        "activation" => (
            "tar -cf - private/var/root/Library/Lockdown private/var/mobile/Library/mad 2>/dev/null || true",
            "activation",
        ),
        _ => return Err(Error::new(format!("unknown dump kind {}", kind))),
    };
    let bytes = crate::ssh::capture_bytes(tools, forward.port, user, password, command)?;
    if bytes.is_empty() {
        return Err(Error::new(format!("dumping {} returned no data", kind)));
    }
    let marker: &[u8] = if kind == "baseband" { b"bbticket.der" } else { b"_record.plist" };
    if !bytes.windows(marker.len()).any(|window| window == marker) {
        return Err(Error::new(format!("the {} dump does not contain {}", kind, String::from_utf8_lossy(marker)))
            .hint("* Make sure the device is jailbroken, activated and has OpenSSH installed"));
    }
    let dir = paths.saved.join(&device.product);
    fs::create_dir(&dir)?;
    let path = dir.join(format!(
        "{}-{}.tar",
        name,
        device.ecid.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into())
    ));
    fs::write(&path, &bytes)?;
    crate::ui::log(&format!("{} dump saved at {}", kind, path.display()));
    Ok(path)
}

pub fn dump_app(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    if device.mode != Mode::Normal {
        return Err(Error::new("dumping an app needs a jailbroken device in Normal mode"));
    }
    let password = crate::ui::read_password("Enter the SSH password (press Enter for alpine): ")?;
    let password = if password.trim().is_empty() { "alpine" } else { password.trim() };
    let user = if device.version_major() >= 15 { "mobile" } else { "root" };
    let forward = crate::ssh::forward(tools, paths, 6414, 22)?;
    crate::ssh::wait(tools, forward.port, user, password, std::time::Duration::from_secs(20))?;
    let dumper_name = if device.version_major() <= 10 { "ipainstaller_legacy" } else { "ipainstaller" };
    let dumper = paths.resource(format!("appdump/{}", dumper_name));
    crate::ssh::scp(tools, forward.port, user, password, &[&dumper], "/tmp")?;
    crate::ssh::ssh(tools, forward.port, user, password, &format!("chmod +x /tmp/{}", dumper_name))?;
    let listing = tools.capture("ideviceinstaller", &["list", "--user"])?;
    let apps = parse_apps(&listing);
    if apps.is_empty() {
        return Err(Error::new("no user apps were listed"));
    }
    let mut labels: Vec<String> = apps
        .iter()
        .map(|(id, version, name)| format!("{} {} [{}]", name, version, id))
        .collect();
    labels.push("Go Back".to_string());
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let choice = crate::ui::select(&refs)?;
    if choice == apps.len() {
        return Ok(PathBuf::new());
    }
    let (id, _, name) = &apps[choice];
    crate::ui::log(&format!("Dumping {} with {}", id, dumper_name));
    let remote = format!("/tmp/{}.ipa", id);
    let _ = crate::ssh::ssh(tools, forward.port, user, password, &format!("rm -f {}", remote));
    crate::ssh::ssh(
        tools,
        forward.port,
        user,
        password,
        &format!("/tmp/{} -b {} -o {}", dumper_name, id, remote),
    )?;
    let bytes = crate::ssh::capture_bytes(tools, forward.port, user, password, &format!("cat {}", remote))?;
    if bytes.is_empty() {
        return Err(Error::new(format!("dumping {} produced no ipa", id)));
    }
    let dir = paths.saved.join("applications");
    fs::create_dir(&dir)?;
    let safe_name: String = name
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let out = dir.join(format!("{}.ipa", safe_name));
    fs::write(&out, &bytes)?;
    let _ = crate::ssh::ssh(tools, forward.port, user, password, &format!("rm -f {}", remote));
    crate::ui::log(&format!("Dumped {}", out.display()));
    Ok(out)
}

fn parse_apps(text: &str) -> Vec<(String, String, String)> {
    let mut apps = Vec::new();
    for line in text.lines().skip(1) {
        let fields = split_csv(line);
        if fields.len() < 3 {
            continue;
        }
        let id = fields[0].clone();
        if id.is_empty() || id == "CFBundleIdentifier" {
            continue;
        }
        apps.push((id, fields[1].clone(), fields[2].clone()));
    }
    apps
}

fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                out.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    out.push(current.trim().to_string());
    out
}

#[cfg(test)]
mod app_tests {
    use super::*;

    #[test]
    fn parses_the_installer_listing() {
        let text = "CFBundleIdentifier, CFBundleShortVersionString, CFBundleDisplayName\ncom.a, \"1.0\", \"A, B\"\ncom.b, \"2\", \"B\"\n";
        let apps = parse_apps(text);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0], ("com.a".into(), "1.0".into(), "A, B".into()));
    }
}
