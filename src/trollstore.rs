use crate::config::Paths;
use crate::device::Device;
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::json;
use crate::platform::Platform;
use crate::shell::CommandSpec;
use crate::tools::Toolbox;

pub fn supported(device: &Device) -> bool {
    if device.proc() < 8 {
        return false;
    }
    let major = device.version_major();
    let minor = device.version_minor();
    matches!((major, minor), (15, 2..=8) | (16, 0..=6)) || device.version == "17.0" || device.build == "20H18"
}

pub fn install_over_ssh(
    paths: &Paths,
    tools: &Toolbox,
    device: &Device,
    password: &str,
) -> Result<()> {
    if !supported(device) {
        return Err(Error::new("TrollStore needs iOS 15.2-15.8, 16.0-16.6.1, 16.7 RC or 17.0"));
    }
    let user = "root";
    let latest = latest_tag(tools)?;
    let dir = paths.saved.join("trollstore");
    fs::create_dir(&dir)?;
    let tar = dir.join("TrollStore.tar");
    let helper = dir.join("PersistenceHelper_Embedded");
    if !tar.is_file() || !helper.is_file() || fs::read_first_line(&dir.join("version")).unwrap_or_default() != latest {
        let base = format!("https://github.com/opa334/TrollStore/releases/download/{}", latest);
        ipsw::download(paths, &Platform::detect()?, &format!("{}/TrollStore.tar", base), &tar)?;
        ipsw::download(paths, &Platform::detect()?, &format!("{}/PersistenceHelper_Embedded", base), &helper)?;
        fs::write_string(&dir.join("version"), &format!("{}\n", latest))?;
    }
    let work = paths.tmp.join("trollstore");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    fs::copy(&tar, &work.join("TrollStore.tar"))?;
    CommandSpec::new("tar")
        .args(["-xf", "TrollStore.tar"])
        .cwd(&work)
        .run_streamed()?;
    let app = work.join("TrollStore.app");
    if !app.is_dir() {
        return Err(Error::new("the TrollStore release does not contain TrollStore.app"));
    }
    crate::ssh::ssh(tools, 6414, user, password, "mount_filesystems")?;
    let tips = crate::ssh::ssh(
        tools,
        6414,
        user,
        password,
        "find /mnt2/containers/Bundle/Application/ -name Tips.app",
    )?;
    let tips = tips.lines().next().unwrap_or("").trim();
    if tips.is_empty() {
        return Err(Error::new("Tips.app was not found on the device"));
    }
    crate::ssh::scp(
        tools,
        6414,
        user,
        password,
        &[&helper, &app.join("trollstorehelper"), &paths.resource("sshrd/trollstore.sh")],
        tips,
    )?;
    crate::ssh::ssh(tools, 6414, user, password, &format!("bash {}/trollstore.sh; rm {}/trollstore.sh", tips, tips))?;
    Ok(())
}

pub fn latest_tag(tools: &Toolbox) -> Result<String> {
    let _ = tools;
    let text = crate::ipsw::fetch_text(&Platform::detect()?, "https://api.github.com/repos/opa334/TrollStore/releases/latest")?;
    let value = json::parse(text.as_bytes())?;
    value
        .get("tag_name")
        .and_then(json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::new("the TrollStore release has no tag"))
}

// keep the TrollRestore python environment separate from the system packages
pub fn trollrestore(paths: &Paths, tools: &Toolbox) -> Result<()> {
    let _ = tools;
    let release = paths.saved.join("TrollRestore");
    let zip = paths.saved.join("TrollRestore_Linux.zip");
    if !release.is_dir() {
        ipsw::download(
            paths,
            &Platform::detect()?,
            "https://github.com/JJTech0130/TrollRestore/releases/download/1.0/TrollRestore_Linux.zip",
            &zip,
        )?;
        let unpack = paths.tmp.join("trollrestore");
        fs::remove_dir(&unpack)?;
        ipsw::extract_all(&zip, &unpack)?;
        let source = fs::list_dir(&unpack)?
            .into_iter()
            .find(|entry| entry.is_dir())
            .ok_or_else(|| Error::new("the TrollRestore archive has no directory"))?;
        fs::remove_dir(&release)?;
        std::fs::rename(&source, &release)
            .map_err(|e| Error::new(format!("cannot move TrollRestore into {}: {}", release.display(), e)))?;
    }
    let venv = paths.saved.join("TrollRestore_venv");
    if !venv.join("bin/python3").is_file() {
        CommandSpec::new("python3").args(["-m", "venv"]).arg(&venv).run_streamed()?;
    }
    CommandSpec::new(venv.join("bin/pip"))
        .args(["install", "--upgrade", "pip"])
        .run_streamed()?;
    CommandSpec::new(venv.join("bin/pip"))
        .args(["install", "-r"])
        .arg(release.join("requirements.txt"))
        .run_streamed()?;
    CommandSpec::new(venv.join("bin/python3"))
        .arg(release.join("trollstore.py"))
        .run_streamed()
}
