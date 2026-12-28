// sideloading with an apple id through plumesign, the command line part of impactor
use crate::config::Paths;
use crate::device::Device;
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::platform::{Host, Platform};
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::Duration;

// the binary is pinned, a newer release is taken by changing the tag and the digests together
const RELEASE: &str = "v2.7.3";

fn asset(host: Host, arch: &str) -> Result<(&'static str, &'static str)> {
    Ok(match (host, arch) {
        (Host::Linux, "x86_64") => ("plumesign-linux-x86_64", "d7d631d04fd80bf134fef9a7c71f704e9ae92f3d8f7e4895f10de4236acdc177"),
        (Host::Linux, "arm64") => ("plumesign-linux-aarch64", "62e62ea95f336d145a960a6616256cf34c7e80f8fcb91751a05dff53e2485d88"),
        (Host::MacOs, _) => ("plumesign-macos-universal", "24bdc78f334f7db324d0d3ae35b1fc67d69f3f8f4a354d10b9967bc3fc261a08"),
        (Host::Windows, "x86_64") => ("plumesign-windows-x86_64.exe", "94664749fbbceb9a16bf89583f473dafb9b35c8d058a9d8665dc963b3453c6fc"),
        _ => return Err(Error::new(format!("there is no plumesign build for {arch}"))),
    })
}

fn binary(paths: &Paths, platform: &Platform) -> Result<PathBuf> {
    let (name, digest) = asset(platform.host, &platform.arch)?;
    let file = paths.saved.join("plumesign").join(RELEASE).join(name);
    if !file.is_file() {
        let url = format!("https://github.com/claration/impactor/releases/download/{RELEASE}/{name}");
        let part = paths.tmp.join(name);
        ipsw::download(paths, platform, &url, &part)?;
        check(&part, digest)?;
        fs::copy(&part, &file)?;
    }
    check(&file, digest)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| Error::io(&file, "make the file executable", e))?;
    }
    Ok(file)
}

fn check(file: &Path, digest: &str) -> Result<()> {
    let got = fs::sha256(file)?;
    if got.eq_ignore_ascii_case(digest) {
        return Ok(());
    }
    fs::remove_file(file)?;
    Err(Error::new(format!("{} does not match the pinned plumesign release", file.display())))
}

// a question plumesign asks on stdin while it runs
fn asks_for_code(line: &str) -> bool {
    line.contains("Enter the code sent") || line.contains("Enter 2FA code")
}

// runs plumesign with its stdin open, so the password stays out of the argument list and the two
// factor code can be typed when apple asks for it
fn run(command: CommandSpec, input: Option<String>) -> Result<Vec<String>> {
    crate::ui::trace(&format!("> {}", command.display()));
    let mut process = command.command();
    process.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = process.spawn().map_err(|e| Error::new(format!("cannot run plumesign: {e}")))?;
    let mut stdin = child.stdin.take();
    if let (Some(pipe), Some(text)) = (stdin.as_mut(), input) {
        pipe.write_all(text.as_bytes()).map_err(|e| Error::new(format!("cannot write to plumesign: {e}")))?;
    }
    let (sender, receiver) = mpsc::channel::<String>();
    let readers: Vec<Box<dyn Read + Send>> = [
        child.stdout.take().map(|out| Box::new(out) as Box<dyn Read + Send>),
        child.stderr.take().map(|out| Box::new(out) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .collect();
    for reader in readers {
        let sender = sender.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(reader).lines().map_while(std::result::Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
    }
    drop(sender);
    let mut lines = Vec::new();
    let outcome = loop {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                crate::ui::print(&line);
                if asks_for_code(&line) {
                    let answer = crate::ui::read_line("Enter the two-factor code (or sms): ");
                    let sent = answer.and_then(|code| match stdin.as_mut() {
                        Some(pipe) => writeln!(pipe, "{}", code.trim()).map_err(|e| Error::new(format!("cannot write to plumesign: {e}"))),
                        None => Err(Error::new("plumesign closed its input")),
                    });
                    if let Err(error) = sent {
                        break Err(error);
                    }
                }
                lines.push(line);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Err(error) = crate::restore::stop_requested() {
                    break Err(error);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
        }
    };
    if let Err(error) = outcome {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let status = child.wait().map_err(|e| Error::new(format!("cannot wait for plumesign: {e}")))?;
    if !status.success() {
        return Err(Error::new(format!("{} failed with {status}", command.display())));
    }
    Ok(lines)
}

fn plumesign(paths: &Paths, platform: &Platform, args: &[&str]) -> Result<CommandSpec> {
    Ok(CommandSpec::new(binary(paths, platform)?)
        .args(args)
        .cwd(&paths.tmp)
        .env("RUST_LOG", "warn,plumesign=info"))
}

pub fn login(paths: &Paths, platform: &Platform) -> Result<()> {
    crate::ui::print("* Your Apple ID and password are only sent to Apple servers.");
    let apple_id = crate::ui::read_line("Apple ID: ")?;
    let apple_id = apple_id.trim();
    if apple_id.is_empty() || apple_id.starts_with('-') {
        return Err(Error::new("an Apple ID is required"));
    }
    let password = crate::ui::read_password("Password: ")?;
    if password.is_empty() {
        return Err(Error::new("a password is required"));
    }
    let command = plumesign(paths, platform, &["account", "login", "-u", apple_id])?;
    run(command, Some(format!("{password}\n"))).map(drop)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Account {
    pub email: String,
    pub selected: bool,
}

// lines of account list look like "... [name] mail (selected)"
fn parse_accounts(lines: &[String]) -> Vec<Account> {
    lines
        .iter()
        .filter_map(|line| {
            let email = line.split_whitespace().rev().find(|word| word.contains('@'))?;
            Some(Account { email: email.to_string(), selected: line.trim_end().ends_with("(selected)") })
        })
        .collect()
}

pub fn accounts(paths: &Paths, platform: &Platform) -> Result<Vec<Account>> {
    let lines = run(plumesign(paths, platform, &["account", "list"])?, None)?;
    Ok(parse_accounts(&lines))
}

pub fn switch(paths: &Paths, platform: &Platform, email: &str) -> Result<()> {
    run(plumesign(paths, platform, &["account", "switch", email])?, None).map(drop)
}

pub fn logout(paths: &Paths, platform: &Platform) -> Result<()> {
    run(plumesign(paths, platform, &["account", "logout"])?, None).map(drop)
}

pub fn sideload(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device, ipa: &Path) -> Result<()> {
    crate::actions::ensure_normal(device)?;
    if device.version_major() < 6 {
        return Err(Error::new("sideloading needs iOS 6 or newer"));
    }
    if ipa.extension().and_then(|e| e.to_str()) != Some("ipa") || fs::size(ipa) == 0 {
        return Err(Error::new(format!("{} is not an IPA file", ipa.display())));
    }
    let ipa = std::path::absolute(ipa).map_err(|e| Error::io(ipa, "resolve the file", e))?;
    if !accounts(paths, platform)?.iter().any(|account| account.selected) {
        return Err(Error::new("no account is selected").hint("* Add one in Manage Plumesign Accounts"));
    }
    crate::restore::pair(tools)?;
    let udid = crate::actions::device_udid(tools)?;
    if udid.is_empty() {
        return Err(Error::new("could not read the device UDID"));
    }
    crate::ui::log("Registering device...");
    run(plumesign(paths, platform, &["account", "register-device", "--udid", &udid, "--name", &device.product])?, None)?;
    crate::ui::log("Signing using Plumesign...");
    let signed = paths.tmp.join("signed.ipa");
    fs::remove_file(&signed)?;
    let command = plumesign(paths, platform, &["sign", "--apple-id", "--udid", &udid])?
        .arg("-p")
        .arg(&ipa)
        .arg("-o")
        .arg(&signed);
    run(command, None)?;
    if fs::size(&signed) == 0 {
        return Err(Error::new("plumesign did not write the signed IPA"));
    }
    crate::actions::install_ipa(tools, &signed)?;
    fs::remove_file(&signed)?;
    crate::ui::print("* If verification fails, make sure that the device is connected to the Internet.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_are_read_from_the_list() {
        let lines: Vec<String> = [
            "[INFO plumesign::commands::account] Saved accounts:",
            "[INFO plumesign::commands::account]  [Ann] ann@example.com (selected)",
            "[INFO plumesign::commands::account]  [Bo] bo@example.com ",
        ]
        .map(String::from)
        .to_vec();
        let accounts = parse_accounts(&lines);
        assert_eq!(accounts.len(), 2);
        assert_eq!((accounts[0].email.as_str(), accounts[0].selected), ("ann@example.com", true));
        assert!(!accounts[1].selected);
        assert!(parse_accounts(&["No accounts found.".to_string()]).is_empty());
    }

    #[test]
    fn only_the_two_factor_questions_are_answered() {
        assert!(asks_for_code("[INFO] Enter 2FA code: "));
        assert!(asks_for_code("Enter the code sent to your device, or type 'sms'"));
        assert!(!asks_for_code("Enter password: "));
    }

    #[cfg(unix)]
    #[test]
    fn input_reaches_the_process_and_a_failure_is_an_error() {
        let shell = |script: &str| CommandSpec::new("sh").args(["-c", script]);
        let lines = run(shell("read a; echo got $a"), Some("secret\n".into())).unwrap();
        assert_eq!(lines, ["got secret"]);
        assert!(run(shell("exit 3"), None).is_err());
    }
}
