use crate::config::Paths;
use crate::error::{Error, Result};
use crate::platform::{Host, Platform};
use crate::shell::{self, CommandSpec};
use std::fs::OpenOptions;
use std::process::{Child, Command, Stdio};

// a linux host may have no usbmuxd running, and the device then never appears
// the bundled daemon is started for the life of this process, the same instance
// the shell script kept in saved/usbmuxd.log
pub struct Muxd {
    child: Option<Child>,
}

impl Drop for Muxd {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn start(paths: &Paths, platform: &Platform, disable: bool) -> Result<Muxd> {
    if platform.host != Host::Linux || disable {
        return Ok(Muxd { child: None });
    }
    if std::path::Path::new("/var/run/usbmuxd").exists() {
        crate::ui::log("Using the running usbmuxd");
        return Ok(Muxd { child: None });
    }
    let daemon = platform.tool(paths, "usbmuxd")?;
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.saved.join("usbmuxd.log"))
        .map_err(|e| Error::io(&paths.saved.join("usbmuxd.log"), "open", e))?;
    let err = log.try_clone().map_err(|e| Error::new(format!("cannot clone the usbmuxd log: {}", e)))?;
    crate::ui::log("Running the bundled usbmuxd");
    let mut command = Command::new(daemon);
    let lib = platform.tool_dir(paths)?.join("lib");
    if lib.is_dir() {
        let mut value = lib.into_os_string();
        if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
            value.push(":");
            value.push(existing);
        }
        command.env("LD_LIBRARY_PATH", value);
    }
    let child = command
        .args(["-pf"])
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .spawn()
        .map_err(|e| Error::new(format!("cannot start usbmuxd: {}", e)))?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    Ok(Muxd { child: Some(child) })
}

const UDEV_RULE: &str = "SUBSYSTEM==\"usb\", ATTR{idVendor}==\"05ac\", MODE:=\"0666\", TAG+=\"uaccess\"\n";
const UDEV_RULE_PATH: &str = "/etc/udev/rules.d/99-libirecovery.rules";

pub fn udev_rules_installed() -> bool {
    std::fs::read_to_string(UDEV_RULE_PATH).is_ok_and(|text| text == UDEV_RULE)
}

// without the rule a DFU or recovery device opens only for root
pub fn install_udev_rules(paths: &Paths) -> Result<()> {
    if udev_rules_installed() {
        crate::ui::log("The udev rules are already installed");
        return Ok(());
    }
    // a window has no terminal for a password prompt, polkit asks in its own dialog
    let order = if crate::frontend::get().is_some() { ["pkexec", "sudo", "doas"] } else { ["sudo", "doas", "pkexec"] };
    let elevate = order
        .into_iter()
        .find_map(shell::which)
        .ok_or_else(|| Error::new("sudo, doas or pkexec is needed to install the udev rules"))?;
    let staged = paths.tmp.join("99-libirecovery.rules");
    crate::fs::write_string(&staged, UDEV_RULE)?;
    CommandSpec::new(&elevate)
        .args(["install", "-D", "-m", "644"])
        .arg(&staged)
        .arg(UDEV_RULE_PATH)
        .run_streamed()?;
    CommandSpec::new(&elevate).args(["udevadm", "control", "--reload-rules"]).run_streamed()?;
    CommandSpec::new(&elevate).args(["udevadm", "trigger", "-s", "usb"]).run_streamed()?;
    crate::ui::log("Installed the udev rules, replug the device");
    Ok(())
}
