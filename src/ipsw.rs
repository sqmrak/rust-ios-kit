use crate::config::Paths;
use crate::device::{self, PROC_32BIT};
use crate::error::{Error, Result};
use crate::fs;
use crate::json;
use crate::platform::Platform;
use crate::shell::{self, CommandSpec};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub build: String,
    pub url: String,
    pub sha1: String,
}

impl Release {
    pub fn file_name(&self, product: &str) -> String {
        format!("{}_{}_{}_Restore.ipsw", product, self.version, self.build)
    }
}

pub fn device_dir(paths: &Paths, product: &str) -> PathBuf {
    paths.saved.join("firmware").join(product)
}

pub fn build_dir(paths: &Paths, product: &str, build: &str) -> PathBuf {
    device_dir(paths, product).join(build)
}

// one build can list several IPSWs, match the product before saving the URL and SHA1
pub fn release(paths: &Paths, platform: &Platform, product: &str, build: &str) -> Result<Release> {
    device::validate_product(product)?;
    let build = device::validate_build(build)?;
    let build = build.as_str();
    let dir = build_dir(paths, product, build);
    fs::create_dir(&dir)?;
    let cached = dir.join("url");
    let mut saved = fs::read_first_line(&cached).unwrap_or_default();
    if saved.contains('<') || !saved.contains(build) {
        let _ = fs::remove_file(&cached);
        saved.clear();
    }
    if !saved.is_empty() {
        let sha1 = fs::read_first_line(&dir.join("sha1sum")).unwrap_or_default();
        return Ok(Release { version: String::new(), build: build.to_string(), url: saved, sha1 });
    }

    let value = apple_db(paths, platform, build, product)?;
    let mut found: Option<(String, String, String)> = None;
    for source in value.get("sources").and_then(json::Value::as_array).unwrap_or(&[]) {
        if source.get("type").and_then(json::Value::as_str) != Some("ipsw") {
            continue;
        }
        let matches = source
            .get("deviceMap")
            .and_then(json::Value::as_array)
            .map(|items| items.iter().any(|item| item.as_str() == Some(product)))
            .unwrap_or(false);
        if !matches {
            continue;
        }
        let url = source.path("links.0.url").and_then(json::Value::as_str).unwrap_or("");
        let sha1 = source.path("hashes.sha1").and_then(json::Value::as_str).unwrap_or("");
        let version = source.get("version").and_then(json::Value::as_str).unwrap_or("");
        if !url.is_empty() {
            found = Some((url.to_string(), sha1.to_string(), version.to_string()));
            break;
        }
    }
    let (url, sha1, version) = found.ok_or_else(|| Error::new(format!("unable to get the IPSW URL for {}-{}", product, build)))?;
    fs::write_string(&cached, &format!("{}\n", url))?;
    if !sha1.is_empty() {
        fs::write_string(&dir.join("sha1sum"), &format!("{}\n", sha1))?;
    }
    Ok(Release { version, build: build.to_string(), url, sha1 })
}

pub fn apple_db(paths: &Paths, platform: &Platform, build: &str, product: &str) -> Result<json::Value> {
    let _ = paths;
    let _ = product;
    // appledb moved old releases between "iPhone OS", "iPhone Software" and "iOS"
    // over time. try the names in order and keep the first document for this build
    let names = ["iOS", "iPhone OS", "iPhone Software", "iPadOS", "Apple TV Software", "tvOS"];
    let mut last = String::new();
    for name in names {
        let query = format!("ios/{};{}", name.replace(' ', "%20"), build);
        for url in [
            format!("https://api.appledb.dev/{}.json", query),
            format!("https://raw.githubusercontent.com/littlebyteorg/appledb/gh-pages/{}.json", query),
        ] {
            crate::ui::trace(&format!("AppleDB request: {}", url));
            match fetch_text(platform, &url) {
                Ok(text) if text.trim_start().starts_with('{') => match json::parse(text.as_bytes()) {
                    Ok(value) => {
                        let found = value
                            .get("buildid")
                            .or_else(|| value.get("build"))
                            .and_then(json::Value::as_str)
                            .unwrap_or("");
                        if found.eq_ignore_ascii_case(build) {
                            return Ok(value);
                        }
                        last = format!("{} answered for {}", url, found);
                    }
                    Err(e) => last = e.message,
                },
                Ok(_) => last = format!("{} answered with something other than json", url),
                Err(e) => last = e.message,
            }
        }
    }
    Err(Error::new(format!("failed to get the AppleDB metadata: {}", last))
        .hint("* Check the Internet connection and try again"))
}

pub fn latest_release(paths: &Paths, platform: &Platform, product: &str) -> Result<Release> {
    let url = format!("https://api.ipsw.me/v4/device/{}?type=ipsw", product);
    let text = fetch_text(platform, &url)?;
    let value = json::parse(text.as_bytes())?;
    let firmware = value
        .get("firmwares")
        .and_then(json::Value::as_array)
        .and_then(|items| items.first())
        .ok_or_else(|| Error::new(format!("no firmware found for {}", product)))?;
    let version = firmware.get("version").and_then(json::Value::as_str).unwrap_or("");
    let build = firmware.get("buildid").and_then(json::Value::as_str).unwrap_or("");
    let mut release = release(paths, platform, product, build)?;
    release.version = version.to_string();
    Ok(release)
}

pub fn fetch_text(_platform: &Platform, url: &str) -> Result<String> {
    let out = CommandSpec::new("curl")
        .args(["-fsSL", "--retry", "3", "--retry-delay", "2", "--max-time", "30"])
        .arg(url)
        .run_capture_allow_fail()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(Error::new(format!(
            "downloading {} failed: {}",
            url,
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

pub fn download(paths: &Paths, platform: &Platform, url: &str, dest: &Path) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("file://")) {
        return Err(Error::new(format!("refusing to download {}", url)));
    }
    if fs::size(dest) > 0 {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir(parent)?;
    }
    crate::ui::log(&format!("Downloading {}...", dest.display()));
    crate::ui::print(&format!("* If you want to download it yourself, here is the link: {}", url));
    let partial = dest.with_extension(format!("{}part", dest.extension().and_then(|e| e.to_str()).map(|e| format!("{}.", e)).unwrap_or_default()));
    let _ = fs::remove_file(&partial);
    let aria = if platform.host == crate::platform::Host::Windows {
        platform.optional_tool(paths, "aria2c")
    } else {
        shell::which("aria2c").or_else(|| platform.optional_tool(paths, "aria2c"))
    };
    let result = if let Some(aria) = aria {
        let mut command = CommandSpec::new(aria);
        let lib = platform.tool_dir(paths)?.join("lib");
        if platform.host != crate::platform::Host::Windows && lib.is_dir() {
            command = command.env("LD_LIBRARY_PATH", lib);
        }
        command
            .args(["--no-conf", "--download-result=hide", "--timeout=15", "--connect-timeout=15", "-c", "-s", "16", "-x", "16", "-k", "1M", "-j", "1"])
            .arg("-d")
            .arg(partial.parent().unwrap_or(paths.tmp.as_path()))
            .arg("-o")
            .arg(partial.file_name().unwrap_or_default())
            .arg(url)
            .run_streamed()
    } else {
        CommandSpec::new("curl")
            .args(["-fL", "--retry", "3", "--retry-delay", "2", "-C", "-", "-o"])
            .arg(&partial)
            .arg(url)
            .run_streamed()
    };
    if let Err(e) = result {
        let _ = fs::remove_file(&partial);
        return Err(e);
    }
    if fs::size(&partial) == 0 {
        let _ = fs::remove_file(&partial);
        return Err(Error::new(format!("downloading {} failed: the file is empty", url)));
    }
    std::fs::rename(&partial, dest).map_err(|e| Error::io(dest, "move the download into place", e))
}

pub fn fetch(paths: &Paths, platform: &Platform, product: &str, build: &str, dir: &Path) -> Result<PathBuf> {
    let release = release(paths, platform, product, build)?;
    let file = dir.join(format!("{}_{}_{}_Restore.ipsw", product, release.version, build));
    download(paths, platform, &release.url, &file)?;
    verify(paths, platform, product, build, &file)?;
    Ok(file)
}

pub fn verify(paths: &Paths, platform: &Platform, product: &str, build: &str, file: &Path) -> Result<()> {
    let _ = platform;
    device::validate_product(product)?;
    let build = device::validate_build(build)?;
    let build = build.as_str();
    if device::build_is_beta(build) {
        crate::ui::log("Beta IPSW detected, skipping verification");
        return Ok(());
    }
    if !file.is_file() {
        return Err(Error::new(format!("IPSW not found: {}", file.display())));
    }
    let saved = build_dir(paths, product, build).join("sha1sum");
    let expected = fs::read_first_line(&saved).unwrap_or_default();
    let got = fs::sha1(file)?;
    if expected.is_empty() {
        crate::ui::warn("No SHA1 hash available from AppleDB or the local cache, cannot verify the IPSW.");
        return Ok(());
    }
    if !expected.eq_ignore_ascii_case(&got) {
        return Err(Error::new(format!(
            "SHA1 mismatch for {}: expected {}, got {}",
            file.display(),
            expected,
            got
        ))
        .hint("* The IPSW may be corrupted or incomplete; download the correct file and try again"));
    }
    crate::ui::log("IPSW SHA1sum matches");
    Ok(())
}

pub fn extract_member(ipsw: &Path, member: &str, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir(parent)?;
    }
    if cfg!(windows) {
        let bytes = CommandSpec::new("tar.exe").arg("-xOf").arg(ipsw).arg("--").arg(member).run_capture()?;
        if bytes.is_empty() {
            return Err(Error::new(format!("{} contains an empty {}", ipsw.display(), member)));
        }
        return fs::write(dest, &bytes);
    }
    let command = CommandSpec::new("unzip").arg("-p").arg(ipsw).arg(member);
    let out = command.run_capture_allow_fail()?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(Error::new(format!("{} does not contain {}", ipsw.display(), member)));
    }
    fs::write(dest, &out.stdout)
}

pub fn extract_all(ipsw: &Path, dest: &Path) -> Result<()> {
    fs::create_dir(dest)?;
    if cfg!(windows) {
        CommandSpec::new("tar.exe").arg("-xf").arg(ipsw).arg("-C").arg(dest).run_streamed()
    } else {
        CommandSpec::new("unzip").args(["-q", "-o"]).arg(ipsw).arg("-d").arg(dest).run_streamed()
    }
}

pub fn extract_without(ipsw: &Path, dest: &Path, patterns: &[&str]) -> Result<()> {
    fs::create_dir(dest)?;
    if cfg!(windows) {
        let mut command = CommandSpec::new("tar.exe").arg("-xf").arg(ipsw).arg("-C").arg(dest);
        for pattern in patterns {
            command = command.args(["--exclude", pattern]);
        }
        command.run_streamed()
    } else {
        CommandSpec::new("unzip").args(["-q", "-o"]).arg(ipsw).arg("-x").args(patterns).arg("-d").arg(dest).run_streamed()
    }
}

pub fn archive_has(ipsw: &Path, member: &str) -> bool {
    let command = if cfg!(windows) {
        CommandSpec::new("tar.exe").arg("-tf")
    } else {
        CommandSpec::new("unzip").arg("-l")
    };
    command.arg(ipsw).run_capture()
        .map(|out| String::from_utf8_lossy(&out).lines().any(|line| {
            if cfg!(windows) { line == member } else { line.trim_end().ends_with(member) }
        }))
        .unwrap_or(false)
}

// the shell picked the baseband from the most recent signed release for a device
pub fn baseband_release(paths: &Paths, platform: &Platform, product: &str, target_major: u32) -> Result<Release> {
    let (version, build) = if device::proc_for(product) <= PROC_32BIT && target_major != 10 {
        device::use_image(product).unwrap_or(("", ""))
    } else {
        device::latest_image(product).unwrap_or(("", ""))
    };
    let _ = version;
    if build.is_empty() {
        return Err(Error::new(format!("no baseband source release for {}", product)));
    }
    release(paths, platform, product, build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_stable() {
        let release = Release { version: "10.3.3".into(), build: "14G60".into(), url: String::new(), sha1: String::new() };
        assert_eq!(release.file_name("iPhone8,1"), "iPhone8,1_10.3.3_14G60_Restore.ipsw");
    }

    #[test]
    fn refuses_non_http_urls() {
        let paths = Paths {
            root: PathBuf::from("."),
            bin: PathBuf::from("bin"),
            resources: PathBuf::from("resources"),
            saved: PathBuf::from("saved"),
            tmp: PathBuf::from("tmp"),
        };
        let platform = Platform {
            host: crate::platform::Host::Linux,
            arch: "x86_64".into(),
            version: String::new(),
            name: String::new(),
            distro: crate::platform::Distro::Unknown,
            cpu: String::new(),
            live_session: false,
        };
        assert!(download(&paths, &platform, "ftp://example/x", Path::new("x")).is_err());
    }
}

#[derive(Debug, Clone)]
pub struct Firmware {
    pub version: String,
    pub build: String,
    pub signed: bool,
}

pub fn firmwares(platform: &Platform, product: &str) -> Result<Vec<Firmware>> {
    let url = format!("https://api.ipsw.me/v4/device/{}?type=ipsw", product);
    let text = fetch_text(platform, &url)?;
    let value = json::parse(text.as_bytes())?;
    let mut out = Vec::new();
    for item in value.get("firmwares").and_then(json::Value::as_array).unwrap_or(&[]) {
        let version = item.get("version").and_then(json::Value::as_str).unwrap_or("");
        let build = item.get("buildid").and_then(json::Value::as_str).unwrap_or("");
        if version.is_empty() || build.is_empty() {
            continue;
        }
        out.push(Firmware {
            version: version.to_string(),
            build: build.to_string(),
            signed: item.get("signed").and_then(json::Value::as_bool).unwrap_or(false),
        });
    }
    if out.is_empty() {
        return Err(Error::new(format!("no firmware list for {}", product)));
    }
    Ok(out)
}

pub fn find_firmware(platform: &Platform, product: &str, version: &str) -> Result<(String, String)> {
    let list = firmwares(platform, product)?;
    let item = list
        .iter()
        .find(|f| f.version == version)
        .ok_or_else(|| Error::new(format!("iOS {} was not found for {}", version, product)))?;
    Ok((item.version.clone(), item.build.clone()))
}
