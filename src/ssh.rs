use crate::config::Paths;
use crate::error::{Error, Result};
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const KNOWN_HOSTS_OPTION: &str = if cfg!(windows) {
    "UserKnownHostsFile=NUL"
} else {
    "UserKnownHostsFile=/dev/null"
};

// the device speaks ssh on localhost after iproxy forwards it from usbmuxd
// a child process is kept for exactly the life of the forwarded session
pub struct Forward {
    child: Child,
    pub port: u16,
}

impl Drop for Forward {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn forward(tools: &Toolbox, paths: &Paths, local_port: u16, device_port: u16) -> Result<Forward> {
    let iproxy = tools.path("iproxy")?;
    let child = Command::new(iproxy)
        .arg(local_port.to_string())
        .arg(device_port.to_string())
        .args(["-s", "127.0.0.1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::new(format!("cannot start iproxy: {}", e)))?;
    let mut guard = Forward { child, port: local_port };
    // iproxy prints nothing useful on success; wait until the socket answers or the child exits
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if std::net::TcpStream::connect(("127.0.0.1", local_port)).is_ok() {
            return Ok(guard);
        }
        if let Some(status) = guard.child.try_wait().map_err(|e| Error::new(e.to_string()))? {
            return Err(Error::new(format!("iproxy exited with {}", status)));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = paths;
    Err(Error::new(format!("iproxy did not open local port {}", local_port)))
}

pub fn ssh(
    tools: &Toolbox,
    port: u16,
    user: &str,
    password: &str,
    command: &str,
) -> Result<String> {
    let ssh = tools.ssh()?;
    let mut cmd = if password.is_empty() {
        tools.wrap(CommandSpec::new(&ssh))
    } else {
        CommandSpec::new(tools.path("sshpass")?).args(["-p", password]).arg(&ssh)
    };
    cmd = cmd
        .args(["-F"])
        .arg(&tools.ssh_config)
        .args(["-o", "StrictHostKeyChecking=no", "-o", KNOWN_HOSTS_OPTION, "-o", "ConnectTimeout=5"])
        .args(["-p", &port.to_string()])
        .arg(format!("{}@127.0.0.1", user))
        .arg(command);
    cmd.cwd(&tools.ssh_config.parent().unwrap_or(Path::new(".")))
        .run_capture()
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
}

pub fn scp(
    tools: &Toolbox,
    port: u16,
    user: &str,
    password: &str,
    files: &[&Path],
    dest: &str,
) -> Result<()> {
    let scp = tools.scp()?;
    let mut cmd = if password.is_empty() {
        tools.wrap(CommandSpec::new(&scp))
    } else {
        CommandSpec::new(tools.path("sshpass")?).args(["-p", password]).arg(&scp)
    };
    cmd = cmd
        .args(["-F"])
        .arg(&tools.ssh_config)
        .args(["-o", "StrictHostKeyChecking=no", "-o", KNOWN_HOSTS_OPTION, "-P", &port.to_string()]);
    for file in files {
        cmd = cmd.arg(file);
    }
    cmd = cmd.arg(format!("{}@127.0.0.1:{}", user, dest));
    cmd.run_streamed()
}

pub fn wait(tools: &Toolbox, port: u16, user: &str, password: &str, timeout: Duration) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        crate::restore::stop_requested()?;
        if ssh(tools, port, user, password, "echo 1").map(|s| s.trim() == "1").unwrap_or(false) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(Error::new("timed out waiting for the device SSH")
        .hint("* Unplug and replug the device, then try again"))
}

pub fn send_tar(
    tools: &Toolbox,
    port: u16,
    user: &str,
    password: &str,
    tar: &Path,
    root: &str,
    gzip: bool,
) -> Result<()> {
    let bytes = crate::fs::read(tar)?;
    let (data, command) = if gzip {
        let output = CommandSpec::new("gzip")
            .args(["-dc"])
            .arg(tar)
            .run_capture()?;
        (output, format!("tar -xvf - -C {}", root))
    } else {
        (bytes, format!("tar -xvf - -C {}", root))
    };
    let ssh = tools.ssh()?;
    let mut cmd = if password.is_empty() {
        tools.wrap(CommandSpec::new(&ssh))
    } else {
        CommandSpec::new(tools.path("sshpass")?).args(["-p", password]).arg(&ssh)
    };
    cmd = cmd
        .args(["-F"])
        .arg(&tools.ssh_config)
        .args(["-o", "StrictHostKeyChecking=no", "-o", KNOWN_HOSTS_OPTION])
        .args(["-p", &port.to_string()])
        .arg(format!("{}@127.0.0.1", user))
        .arg(&command)
        .input(data);
    cmd.run_streamed()
}

pub fn ssh_command(tools: &Toolbox, port: u16, user: &str, password: &str, command: &str) -> Result<CommandSpec> {
    let ssh = tools.ssh()?;
    let mut cmd = if password.is_empty() {
        tools.wrap(CommandSpec::new(&ssh))
    } else {
        CommandSpec::new(tools.path("sshpass")?).args(["-p", password]).arg(&ssh)
    };
    cmd = cmd
        .args(["-F"])
        .arg(&tools.ssh_config)
        .args(["-o", "StrictHostKeyChecking=no", "-o", KNOWN_HOSTS_OPTION])
        .args(["-t", "-p", &port.to_string()])
        .arg(format!("{}@127.0.0.1", user))
        .arg(command);
    Ok(cmd)
}

pub fn capture_bytes(tools: &Toolbox, port: u16, user: &str, password: &str, command: &str) -> Result<Vec<u8>> {
    let ssh = tools.ssh()?;
    let mut cmd = if password.is_empty() {
        tools.wrap(CommandSpec::new(&ssh))
    } else {
        CommandSpec::new(tools.path("sshpass")?).args(["-p", password]).arg(&ssh)
    };
    cmd = cmd
        .args(["-F"])
        .arg(&tools.ssh_config)
        .args(["-o", "StrictHostKeyChecking=no", "-o", KNOWN_HOSTS_OPTION])
        .args(["-p", &port.to_string()])
        .arg(format!("{}@127.0.0.1", user))
        .arg(command);
    cmd.run_capture()
}
