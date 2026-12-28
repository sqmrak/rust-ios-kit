use crate::error::{Error, Result};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// keep device values and paths in separate arguments, even when logging the command
#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    pub stdin: Option<Vec<u8>>,
    // run through sudo, the environment has to survive its reset
    pub elevated: bool,
}

impl CommandSpec {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self { program: program.into(), args: Vec::new(), cwd: None, env: Vec::new(), stdin: None, elevated: false }
    }

    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        for arg in args {
            self.args.push(arg.as_ref().to_os_string());
        }
        self
    }

    pub fn cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env.push((key.as_ref().to_os_string(), value.as_ref().to_os_string()));
        self
    }

    pub fn input(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(bytes.into());
        self
    }

    pub fn command(&self) -> Command {
        let mut cmd = if self.elevated {
            let mut sudo = Command::new("sudo");
            sudo.arg("env").args(self.env.iter().map(|(key, value)| {
                let mut pair = key.clone();
                pair.push("=");
                pair.push(value);
                pair
            }));
            sudo.arg(&self.program);
            sudo
        } else {
            Command::new(&self.program)
        };
        cmd.args(&self.args);
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }
        for (key, value) in &self.env {
            cmd.env(key, value);
        }
        // a window process would otherwise flash a console for every helper
        #[cfg(windows)]
        if crate::frontend::get().is_some() {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    pub fn display(&self) -> String {
        let mut text = quote(&self.program);
        if self.elevated {
            text.insert_str(0, "sudo ");
        }
        let secret = self
            .program
            .file_name()
            .map(|name| name.to_string_lossy().ends_with("sshpass"))
            .unwrap_or(false);
        for arg in &self.args {
            text.push(' ');
            let arg_text = arg.to_string_lossy();
            if secret && arg_text.starts_with("-p") && arg_text.len() > 2 {
                text.push_str("-p***");
            } else {
                text.push_str(&quote(arg));
            }
        }
        text
    }

    // inherited stdio for long tools that print progress
    pub fn run_streamed(&self) -> Result<()> {
        crate::ui::trace(&format!("> {}", self.display()));
        if let Some(front) = crate::frontend::get() {
            let code = front.run(self)?;
            return if code == 0 {
                Ok(())
            } else {
                Err(Error::new(format!("{} failed with exit code {}", self.display(), code)))
            };
        }
        let mut cmd = self.command();
        if self.stdin.is_some() {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::inherit());
        }
        cmd.stdout(Stdio::inherit()).stderr(Stdio::inherit());
        if let Some(bytes) = &self.stdin {
            let mut child = cmd
                .spawn()
                .map_err(|e| Error::new(format!("cannot run {}: {}", self.program.display(), e)))?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(bytes).map_err(|e| Error::new(format!("cannot write to {}: {}", self.program.display(), e)))?;
            }
            let status = child
                .wait()
                .map_err(|e| Error::new(format!("cannot wait for {}: {}", self.program.display(), e)))?;
            return if status.success() {
                Ok(())
            } else {
                Err(Error::new(format!("{} failed with {}", self.display(), status)))
            };
        }
        let status = cmd
            .status()
            .map_err(|e| Error::new(format!("cannot run {}: {}", self.program.display(), e)))?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::new(format!("{} failed with {}", self.display(), status)))
        }
    }

    // captured output for tools whose answer rik reads, with the command in the error
    pub fn run_capture(&self) -> Result<Vec<u8>> {
        crate::ui::trace(&format!("> {}", self.display()));
        let mut cmd = self.command();
        cmd.stdin(if self.stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::new(format!("cannot run {}: {}", self.program.display(), e)))?;
        if let Some(bytes) = &self.stdin {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(bytes).map_err(|e| Error::new(format!("cannot write to {}: {}", self.program.display(), e)))?;
            }
        }
        let out = child
            .wait_with_output()
            .map_err(|e| Error::new(format!("cannot wait for {}: {}", self.program.display(), e)))?;
        if out.status.success() {
            return Ok(out.stdout);
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let detail = if !stderr.trim().is_empty() { stderr.trim() } else { stdout.trim() };
        Err(Error::new(format!("{} failed with {}: {}", self.display(), out.status, detail)))
    }

    pub fn run_capture_allow_fail(&self) -> Result<std::process::Output> {
        crate::ui::trace(&format!("> {}", self.display()));
        let mut cmd = self.command();
        cmd.stdin(if self.stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::new(format!("cannot run {}: {}", self.program.display(), e)))?;
        if let Some(bytes) = &self.stdin {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(bytes).map_err(|e| Error::new(format!("cannot write to {}: {}", self.program.display(), e)))?;
            }
        }
        child
            .wait_with_output()
            .map_err(|e| Error::new(format!("cannot wait for {}: {}", self.program.display(), e)))
    }

    pub fn status(&self) -> Result<i32> {
        let out = self.run_capture_allow_fail()?;
        Ok(out.status.code().unwrap_or(-1))
    }
}

pub fn quote(value: impl AsRef<OsStr>) -> String {
    let text = value.as_ref().to_string_lossy();
    if !text.is_empty() && !text.contains(|c: char| c.is_whitespace() || "'\"$\\&;|<>()*?[]{}".contains(c)) {
        return text.into_owned();
    }
    let escaped = text.replace('\'', "'\\''");
    format!("'{}'", escaped)
}

pub fn which(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let name = if name.to_ascii_lowercase().ends_with(".exe") {
        name.to_string()
    } else {
        format!("{}.exe", name)
    };
    let paths = std::env::var_os("PATH")?;
    let candidate = std::env::split_paths(&paths)
        .map(|dir| dir.join(&name))
        .find(|candidate| is_executable(candidate))?;
    if cfg!(windows) {
        std::path::absolute(candidate).ok()
    } else {
        Some(candidate)
    }
}

pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

pub fn set_executable(path: &Path, enabled: bool) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)
            .map_err(|e| Error::io(path, "read the file mode", e))?
            .permissions();
        let mode = perms.mode();
        perms.set_mode(if enabled { mode | 0o111 } else { mode & !0o111 });
        std::fs::set_permissions(path, perms).map_err(|e| Error::io(path, "set the file mode", e))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, enabled);
        Ok(())
    }
}

pub fn run(program: impl Into<PathBuf>, args: &[&str]) -> Result<()> {
    CommandSpec::new(program).args(args).run_streamed()
}

pub fn capture(program: impl Into<PathBuf>, args: &[&str]) -> Result<String> {
    CommandSpec::new(program)
        .args(args)
        .run_capture()
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(quote("gaster"), "gaster");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), "'it'\\''s'");
    }

    #[test]
    #[cfg(unix)]
    fn runs_without_a_shell() {
        let out = CommandSpec::new("printf").arg("%s").arg("ok").run_capture().unwrap();
        assert_eq!(String::from_utf8_lossy(&out), "ok");
    }
}

#[cfg(test)]
mod elevation_tests {
    use super::*;

    #[test]
    fn sudo_keeps_the_environment_and_the_argument_order() {
        let mut spec = CommandSpec::new("/opt/irecovery").arg("-q").env("LD_LIBRARY_PATH", "/opt/lib");
        spec.elevated = true;
        let command = spec.command();
        assert_eq!(command.get_program(), "sudo");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["env", "LD_LIBRARY_PATH=/opt/lib", "/opt/irecovery", "-q"]);
    }
}
