use crate::config::Paths;
use crate::error::{Error, Result};
use crate::platform::{Host, Platform};
use crate::shell::{self, CommandSpec};
use std::path::PathBuf;

// which device the helpers talk to when more than one is connected
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pin {
    pub ecid: Option<u64>,
    pub udid: Option<String>,
}

impl Pin {
    fn args(&self, tool: &str) -> Vec<String> {
        let ecid = self.ecid.map(|ecid| ecid.to_string());
        let pair = |flag: &str, value: &Option<String>| match value {
            Some(value) => vec![flag.to_string(), value.clone()],
            None => Vec::new(),
        };
        match tool {
            "irecovery" => pair("-i", &ecid),
            "pwnagetool" => pair("--ecid", &ecid),
            // every restore starts from recovery or dfu, where only the ecid is visible
            "idevicerestore" if ecid.is_some() => pair("--ecid", &ecid),
            "idevicerestore" => pair("--udid", &self.udid),
            "ideviceinfo" | "iproxy" | "idevicebackup2" | "idevicediagnostics" | "idevicepair"
            | "ideviceinstaller" | "idevicesyslog" => pair("-u", &self.udid),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Toolbox {
    pin: std::sync::OnceLock<Pin>,
    pub dir: PathBuf,
    pub ssh_config: PathBuf,
    host: Host,
    pub(crate) usbmuxd_port: Option<std::num::NonZeroU16>,
    lib_path: Option<std::ffi::OsString>,
}

impl Toolbox {
    pub fn new(paths: &Paths, platform: &Platform) -> Result<Self> {
        platform.prepare_tools(paths)?;
        let dir = platform.tool_dir(paths)?;
        let ssh_config = platform.write_ssh_config(paths)?;
        let lib = dir.join("lib");
        let lib_path = if platform.host != Host::Windows && lib.is_dir() {
            let mut value = lib.into_os_string();
            if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
                value.push(":");
                value.push(existing);
            }
            Some(value)
        } else {
            None
        };
        Ok(Self { pin: Default::default(), dir, ssh_config, host: platform.host, usbmuxd_port: None, lib_path })
    }

    pub fn path(&self, name: &str) -> Result<PathBuf> {
        self.optional(name).ok_or_else(|| self.host.missing_tool(&self.dir, name))
    }

    pub fn optional(&self, name: &str) -> Option<PathBuf> {
        self.host.find_tool(&self.dir, name)
    }

    pub fn wrap(&self, command: CommandSpec) -> CommandSpec {
        if let Some(lib_path) = &self.lib_path {
            command.env("LD_LIBRARY_PATH", lib_path)
        } else {
            command
        }
    }

    // the first choice stays for the whole run
    pub fn pin(&self, pin: Pin) {
        let _ = self.pin.set(pin);
    }

    pub fn command(&self, name: &str) -> Result<CommandSpec> {
        let mut cmd = self.wrap(CommandSpec::new(self.path(name)?));
        if let Some(pin) = self.pin.get() {
            cmd = cmd.args(pin.args(name));
        }
        if let Some(port) = self.usbmuxd_port {
            if name == "iproxy" || (name.starts_with("idevice") && name != "idevicerestore") {
                cmd = cmd.env("USBMUXD_SOCKET_ADDRESS", format!("127.0.0.1:{}", port));
            }
        }
        Ok(cmd)
    }

    pub fn run(&self, name: &str, args: &[&str]) -> Result<()> {
        self.command(name)?.args(args).run_streamed()
    }

    pub fn capture(&self, name: &str, args: &[&str]) -> Result<String> {
        self.command(name)?
            .args(args)
            .run_capture()
            .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
    }

    pub fn capture_allow_fail(&self, name: &str, args: &[&str]) -> Result<std::process::Output> {
        self.command(name)?.args(args).run_capture_allow_fail()
    }

    pub fn ideviceinfo(&self, args: &[&str]) -> Result<String> {
        self.capture("ideviceinfo", args)
    }

    pub fn irecovery(&self, args: &[&str]) -> Result<String> {
        self.capture("irecovery", args)
    }

    pub fn ssh(&self) -> Result<PathBuf> {
        if let Some(tool) = self.optional("ssh") {
            return Ok(tool);
        }
        shell::which("ssh").ok_or_else(|| Error::new("ssh is not installed"))
    }

    pub fn scp(&self) -> Result<PathBuf> {
        if let Some(tool) = self.optional("scp") {
            return Ok(tool);
        }
        shell::which("scp").ok_or_else(|| Error::new("scp is not installed"))
    }

    pub fn ssh_command(&self, user: &str, host: &str, port: u16) -> Result<CommandSpec> {
        Ok(self.wrap(CommandSpec::new(self.ssh()?)
            .args(["-F"])
            .arg(&self.ssh_config)
            .args(["-p", &port.to_string()])
            .arg(format!("{}@{}", user, host))))
    }

    pub fn scp_command(&self, user: &str, host: &str, port: u16) -> Result<CommandSpec> {
        Ok(self.wrap(CommandSpec::new(self.scp()?)
            .args(["-F"])
            .arg(&self.ssh_config)
            .args(["-P", &port.to_string()])
            .arg(format!("{}@{}", user, host))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_follow_the_chosen_device() {
        let pin = Pin { ecid: Some(42), udid: Some("abc".into()) };
        assert_eq!(pin.args("irecovery"), ["-i", "42"]);
        assert_eq!(pin.args("pwnagetool"), ["--ecid", "42"]);
        assert_eq!(pin.args("idevicerestore"), ["--ecid", "42"]);
        assert_eq!(pin.args("iproxy"), ["-u", "abc"]);
        assert!(pin.args("idevice_id").is_empty() && pin.args("gaster").is_empty());
        let normal = Pin { udid: Some("abc".into()), ..Pin::default() };
        assert_eq!(normal.args("idevicerestore"), ["--udid", "abc"]);
        assert!(normal.args("irecovery").is_empty());
    }
}
