use std::sync::atomic::{AtomicBool, Ordering};
use crate::config::Paths;
use crate::error::{Error, Result};
use crate::shell::{self, CommandSpec};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Linux,
    MacOs,
    Windows,
}

impl Host {
    pub fn as_str(self) -> &'static str {
        match self {
            Host::Linux => "linux",
            Host::MacOs => "macos",
            Host::Windows => "windows",
        }
    }

    pub(crate) fn find_tool(self, dir: &std::path::Path, name: &str) -> Option<PathBuf> {
        let file = if self == Host::Windows && !name.to_ascii_lowercase().ends_with(".exe") {
            format!("{}.exe", name)
        } else {
            name.to_string()
        };
        let candidate = dir.join(file);
        if candidate.is_file() {
            Some(candidate)
        } else if self == Host::Windows {
            shell::which(name)
        } else {
            None
        }
    }

    pub(crate) fn missing_tool(self, dir: &std::path::Path, name: &str) -> Error {
        if self == Host::Windows {
            Error::new(format!("required tool is missing: {}.exe", name))
                .hint(format!("* Put the Windows executable and its DLLs in {}, or add its directory to PATH", dir.display()))
        } else {
            Error::new(format!("required tool is missing: {}", dir.join(name).display()))
                .hint("* Re-download the project, or set RIK_BIN to the folder that holds bin/")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distro {
    Debian { ubuntu: Option<u32>, version: u32 },
    Fedora { version: u32, atomic: bool },
    Arch,
    OpenSuse,
    Gentoo,
    Void,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Platform {
    pub host: Host,
    pub arch: String,
    pub version: String,
    pub name: String,
    pub distro: Distro,
    pub cpu: String,
    pub live_session: bool,
}

impl Platform {
    pub fn detect() -> Result<Self> {
        match std::env::consts::OS {
            "linux" => Self::linux(),
            "macos" => Self::macos(),
            "windows" => Self::windows(),
            other => Err(Error::new(format!("your platform ({}) is not supported", other))
                .hint("* Supported platforms: Linux, macOS, Windows")),
        }
    }

    fn linux() -> Result<Self> {
        let arch = normalize_arch(std::env::consts::ARCH)?;
        if arch != "x86_64" && arch != "arm64" {
            return Err(Error::new(format!("your architecture ({}) is not supported", arch)));
        }
        let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let name = os_field(&os_release, "PRETTY_NAME").unwrap_or_else(|| "Linux".to_string());
        let id = os_field(&os_release, "ID").unwrap_or_default();
        let id_like = os_field(&os_release, "ID_LIKE").unwrap_or_default();
        let version_id = os_field(&os_release, "VERSION_ID").unwrap_or_default();
        let distro = detect_distro(&id, &id_like, &version_id);
        let cpu = cpu_model();
        let live_session = detect_live_session();
        Ok(Self { host: Host::Linux, arch, version: name.clone(), name, distro, cpu, live_session })
    }

    fn macos() -> Result<Self> {
        let arch = normalize_arch(std::env::consts::ARCH)?;
        if arch != "x86_64" && arch != "arm64" {
            return Err(Error::new(format!("your architecture ({}) is not supported", arch)));
        }
        let version = CommandSpec::new("sw_vers")
            .arg("-productVersion")
            .run_capture()
            .map(|b| String::from_utf8_lossy(&b).trim().to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        let model = CommandSpec::new("sysctl")
            .args(["-n", "hw.model"])
            .run_capture()
            .map(|b| String::from_utf8_lossy(&b).trim().to_string())
            .unwrap_or_else(|_| "Mac".to_string());
        let name = format!("{} - macOS {}", model, version);
        Ok(Self {
            host: Host::MacOs,
            arch,
            version: version.clone(),
            name,
            distro: Distro::Unknown,
            cpu: String::new(),
            live_session: false,
        })
    }

    fn windows() -> Result<Self> {
        Ok(Self {
            host: Host::Windows,
            arch: normalize_arch(std::env::consts::ARCH)?,
            version: String::new(),
            name: "Windows".to_string(),
            distro: Distro::Unknown,
            cpu: String::new(),
            live_session: false,
        })
    }

    pub fn tool_dir(&self, paths: &Paths) -> Result<PathBuf> {
        let dir = match self.host {
            Host::Linux => paths.bin.join("linux").join(&self.arch),
            Host::MacOs => paths.bin.join("macos"),
            Host::Windows => return Ok(paths.bin.join("windows").join(&self.arch)),
        };
        if !dir.is_dir() {
            return Err(Error::new(format!("failed to find bin directory {}", dir.display()))
                .hint("* Re-download the project, or set RIK_BIN to the folder that holds bin/"));
        }
        Ok(dir)
    }

    pub fn tool(&self, paths: &Paths, name: &str) -> Result<PathBuf> {
        let dir = self.tool_dir(paths)?;
        self.host.find_tool(&dir, name).ok_or_else(|| self.host.missing_tool(&dir, name))
    }

    pub fn optional_tool(&self, paths: &Paths, name: &str) -> Option<PathBuf> {
        let dir = self.tool_dir(paths).ok()?;
        self.host.find_tool(&dir, name)
    }

    pub fn prepare_tools(&self, paths: &Paths) -> Result<()> {
        if self.host == Host::Windows {
            return Ok(());
        }
        let dir = self.tool_dir(paths)?;
        for entry in std::fs::read_dir(&dir).map_err(|e| Error::io(&dir, "read the tool directory", e))? {
            let path = entry.map_err(|e| Error::io(&dir, "read a tool entry", e))?.path();
            // an installed copy cannot be changed, and does not need to be
            if path.is_file() && !shell::is_executable(&path) {
                shell::set_executable(&path, true)?;
            }
        }
        Ok(())
    }

    pub fn install_dependencies(&self, paths: &Paths) -> Result<()> {
        match self.host {
            Host::Linux => return self.install_linux_dependencies(),
            Host::Windows => return Err(Error::new("install Windows helpers manually")
                .hint("* See the Windows section in README.md")),
            Host::MacOs => {
                crate::ui::log("Installing dependencies with Homebrew...");
                if shell::which("brew").is_none() {
                    return Err(Error::new("Homebrew is not installed")
                        .hint("* Install Homebrew from https://brew.sh and run rik again"));
                }
                CommandSpec::new("brew")
                    .args(["install", "aria2", "curl", "git", "python3", "sshfs", "libimobiledevice", "usbmuxd"])
                    .run_streamed()
            }
        }?;
        let _ = paths;
        Ok(())
    }

    fn install_linux_dependencies(&self) -> Result<()> {
        crate::ui::log("Installing dependencies from the distribution package manager...");
        // a window has no terminal for a password prompt, polkit asks in its own dialog
        let elevate = if crate::frontend::get().is_some() { "pkexec" } else { "sudo" };
        let sudo = if is_root() { String::new() } else { elevate.to_string() };
        let (program, args): (&str, Vec<&str>) = match self.distro {
            Distro::Arch => ("pacman", vec!["-Sy", "--noconfirm", "--needed", "aria2", "base-devel", "ca-certificates", "curl", "git", "libimobiledevice", "openssh", "python", "sshfs", "udev", "unzip", "usbmuxd", "usbutils", "zenity", "zip", "zstd"]),
            Distro::Debian { .. } => ("apt", vec!["install", "-m", "-y", "aria2", "ca-certificates", "curl", "git", "libssl3", "libzstd1", "openssh-client", "patch", "python3", "sshfs", "unzip", "usbmuxd", "usbutils", "xxd", "zenity", "zip", "zlib1g"]),
            Distro::Fedora { atomic, .. } => {
                if atomic {
                    return Err(Error::new("Fedora Atomic needs the packages layered by hand")
                        .hint("* Run: rpm-ostree install aria2 curl git libimobiledevice openssl patch python3 sshfs zenity zip")
                        .hint("* Reboot after layering the packages"));
                }
                ("dnf", vec!["install", "-y", "aria2", "ca-certificates", "git", "libimobiledevice", "libzstd", "openssl", "patch", "python3", "sshfs", "systemd", "udev", "usbmuxd", "vim-common", "zenity", "zip"])
            }
            Distro::OpenSuse => ("zypper", vec!["-n", "install", "aria2", "ca-certificates", "curl", "git", "libimobiledevice-1_0-6", "libzstd1", "openssl-3", "patch", "python3", "sshfs", "usbmuxd", "unzip", "vim", "zenity", "zip"]),
            Distro::Gentoo => ("emerge", vec!["-av", "--noreplace", "app-arch/zstd", "app-misc/ca-certificates", "libimobiledevice", "net-fs/sshfs", "net-misc/aria2", "net-misc/curl", "openssh", "python", "udev", "app-arch/unzip", "usbmuxd", "usbutils", "vim", "zenity", "app-arch/zip"]),
            Distro::Void => ("xbps-install", vec!["aria2", "curl", "git", "patch", "openssh", "python3", "unzip", "xxd", "zenity", "zip"]),
            Distro::Unknown => {
                return Err(Error::new(format!("your distro ({}) is not detected or supported", self.name))
                    .hint("* Install aria2, curl, git, libimobiledevice, openssh, python3, sshfs, usbmuxd, unzip and zenity with your package manager"));
            }
        };
        let mut cmd = CommandSpec::new(program).args(args);
        if !sudo.is_empty() {
            let mut full = CommandSpec::new(&sudo).arg(program);
            for arg in &cmd.args {
                full = full.arg(arg);
            }
            cmd = full;
        }
        cmd.run_streamed()
    }

    // runs a command as root, a window has no terminal for a password prompt
    pub fn elevate(&self, command: CommandSpec) -> Result<CommandSpec> {
        if is_root() {
            return Ok(command);
        }
        let elevate = if crate::frontend::get().is_some() { "pkexec" } else { "sudo" };
        if shell::which(elevate).is_none() {
            return Err(Error::new(format!("{elevate} is needed to run {} as root", command.program.display())));
        }
        let mut full = CommandSpec::new(elevate);
        // the elevated process starts with a clean environment
        if !command.env.is_empty() {
            full = full.arg("env");
            for (key, value) in &command.env {
                let mut pair = key.clone();
                pair.push("=");
                pair.push(value);
                full = full.arg(pair);
            }
        }
        full = full.arg(&command.program).args(&command.args);
        full.cwd = command.cwd;
        full.stdin = command.stdin;
        Ok(full)
    }

    pub fn generator(&self) -> &'static str {
        self.host.as_str()
    }

    pub fn platform_arch(&self) -> &str {
        &self.arch
    }

    pub fn display(&self) -> String {
        format!("{} ({})", self.name, self.arch)
    }

    pub fn write_ssh_config(&self, paths: &Paths) -> Result<PathBuf> {
        let source = paths.resource("ssh_config");
        let target = paths.tmp.join("ssh_config");
        crate::fs::copy(&source, &target)?;
        let ssh = self.optional_tool(paths, "ssh").unwrap_or_else(|| PathBuf::from("ssh"));
        let version = CommandSpec::new(ssh)
            .arg("-V")
            .run_capture_allow_fail()
            .map(|out| String::from_utf8_lossy(&out.stderr).to_string())
            .unwrap_or_default();
        let mut text = crate::fs::read_string(&target)?;
        if self.host == Host::Windows {
            text = text.replace("UserKnownHostsFile /dev/null", "UserKnownHostsFile NUL");
        }
        if let Some((major, minor)) = parse_openssh(&version) {
            if major > 8 || (major == 8 && minor >= 5) {
                text.push_str("    PubkeyAcceptedAlgorithms +ssh-rsa\n");
            } else if major < 7 || (major == 7 && minor <= 1) {
                text = text.replace("Add", "#Add").replace("HostKeyA", "#HostKeyA");
            }
        }
        crate::fs::write_string(&target, &text)?;
        Ok(target)
    }
}

fn normalize_arch(arch: &str) -> Result<String> {
    match arch {
        "x86_64" | "amd64" => Ok("x86_64".to_string()),
        "aarch64" | "arm64" => Ok("arm64".to_string()),
        other => Err(Error::new(format!("your architecture ({}) is not supported", other))),
    }
}

fn os_field(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if let Some((name, value)) = line.split_once('=') {
            if name == key {
                return Some(value.trim_matches('"').to_string());
            }
        }
    }
    None
}

fn detect_distro(id: &str, id_like: &str, version_id: &str) -> Distro {
    let major = version_id
        .split('.')
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if id == "steamos" || id == "arch" || id == "artix" || id == "cachyos" || id_like.contains("arch") {
        return Distro::Arch;
    }
    if id == "ubuntu" || id_like.contains("ubuntu") {
        return Distro::Debian { ubuntu: Some(major), version: major };
    }
    if id == "debian" || std::path::Path::new("/etc/debian_version").exists() {
        return Distro::Debian { ubuntu: None, version: major };
    }
    if id == "fedora" || id == "nobara" || id_like.contains("fedora") {
        return Distro::Fedora { version: major, atomic: shell::which("rpm-ostree").is_some() };
    }
    if id == "opensuse-tumbleweed" || id.contains("opensuse") {
        return Distro::OpenSuse;
    }
    if id == "gentoo" || id == "pentoo" || id_like.contains("gentoo") {
        return Distro::Gentoo;
    }
    if id == "void" {
        return Distro::Void;
    }
    Distro::Unknown
}

fn cpu_model() -> String {
    let text = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    for line in text.lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim() == "model name" {
                return value.trim().to_string();
            }
        }
    }
    String::new()
}

fn detect_live_session() -> bool {
    let hostname = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    (hostname.contains("ubuntu") && user.contains("ubuntu")) || (hostname.trim() == "mint" && user == "mint")
}

fn parse_openssh(text: &str) -> Option<(u32, u32)> {
    let start = text.find("OpenSSH_")? + "OpenSSH_".len();
    let rest = text[start..].trim_end();
    let rest = rest.strip_prefix("for_Windows_").unwrap_or(rest);
    let mut parts = rest.split(['.', 'p', ' ']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

static KEEP_FINDER_STOPPED: AtomicBool = AtomicBool::new(false);
const FINDER_AGENTS: [&str; 3] = ["AMPDevicesAgent", "AMPDeviceDiscoveryAgent", "MobileDeviceUpdater"];

pub fn set_keep_finder_stopped(keep: bool) {
    KEEP_FINDER_STOPPED.store(keep, Ordering::Relaxed);
}

// finder grabs a device in recovery or dfu mode in the middle of a restore
pub struct FinderPause(bool);

pub fn pause_finder(platform: &Platform) -> FinderPause {
    let mac = platform.host == Host::MacOs;
    if mac {
        signal_finder("-STOP");
    }
    FinderPause(mac)
}

fn signal_finder(signal: &str) {
    // killall fails when none of the agents is running, which needs nothing from us
    let _ = CommandSpec::new("killall").arg(signal).args(FINDER_AGENTS).run_capture_allow_fail();
}

impl Drop for FinderPause {
    fn drop(&mut self) {
        if self.0 && !KEEP_FINDER_STOPPED.load(Ordering::Relaxed) {
            signal_finder("-CONT");
        }
    }
}

pub fn is_root() -> bool {
    if cfg!(windows) {
        return false;
    }
    CommandSpec::new("id")
        .arg("-u")
        .run_capture()
        .map(|out| String::from_utf8_lossy(&out).trim() == "0")
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release_fields() {
        let text = "ID=debian\nVERSION_ID=\"12\"\nPRETTY_NAME=\"Debian GNU/Linux 12\"\n";
        assert_eq!(os_field(text, "VERSION_ID").as_deref(), Some("12"));
        assert_eq!(detect_distro("debian", "", "12"), Distro::Debian { ubuntu: None, version: 12 });
    }

    #[test]
    fn parses_openssh_versions() {
        assert_eq!(parse_openssh("OpenSSH_for_Windows_9.5p1, LibreSSL"), Some((9, 5)));
        assert_eq!(parse_openssh("OpenSSH_9.9\r\n"), Some((9, 9)));
        assert_eq!(parse_openssh("OpenSSH_9.6p1, OpenSSL"), Some((9, 6)));
        assert_eq!(parse_openssh("OpenSSH_7.1"), Some((7, 1)));
    }
}
