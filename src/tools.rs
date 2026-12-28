use crate::config::Paths;
use crate::error::{Error, Result};
use crate::platform::{Host, Platform};
use crate::shell::{self, CommandSpec};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Toolbox {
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
        Ok(Self { dir, ssh_config, host: platform.host, usbmuxd_port: None, lib_path })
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

    pub fn command(&self, name: &str) -> Result<CommandSpec> {
        let mut cmd = self.wrap(CommandSpec::new(self.path(name)?));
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
