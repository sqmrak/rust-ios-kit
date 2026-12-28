use crate::config::Paths;
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::platform::Platform;
use crate::tweaks::Remote;

// the revision marker covers the bootstrap and both untethers
pub fn prepare(paths: &Paths, platform: &Platform) -> Result<std::path::PathBuf> {
    let dir = paths.saved.join("atv");
    let marker = dir.join("rev2");
    if marker.is_file() {
        return Ok(dir);
    }
    fs::remove_dir(&dir)?;
    let zip = paths.saved.join("atv.zip");
    ipsw::download(
        paths,
        platform,
        "https://github.com/LukeZGD/Legacy-iOS-Kit-Keys/releases/download/a/atv.zip",
        &zip,
    )?;
    let unpack = paths.tmp.join("atv");
    fs::remove_dir(&unpack)?;
    ipsw::extract_all(&zip, &unpack)?;
    let source = fs::list_dir(&unpack)?
        .into_iter()
        .find(|entry| entry.is_dir())
        .ok_or_else(|| Error::new("the atv archive has no directory"))?;
    fs::create_dir(&dir)?;
    for entry in fs::list_dir(&source)? {
        if entry.is_file() {
            fs::copy(&entry, &dir.join(entry.file_name().unwrap_or_default()))?;
        }
    }
    fs::write_string(&marker, "rev2\n")?;
    Ok(dir)
}

// the untether and the extras for the two tvos builds the ramdisk can jailbreak
pub fn untether_for(build: &str) -> Option<&'static str> {
    match build {
        "12H1006" => Some("atv-etason.tar"),
        "10B809" => Some("atv-p0sixspwn.tar"),
        _ => None,
    }
}

pub fn jailbreak(paths: &Paths, platform: &Platform, remote: &Remote<'_>, version: &str, build: &str) -> Result<()> {
    let jb = paths.resource("jailbreak");
    let extras = ["sshdeb.tar", "openssh.tar.gz", "openssl.tar.gz"];
    let installed = remote.has("/mnt1/bin/bash")?;
    let untether = untether_for(build).ok_or_else(|| Error::new(format!("iOS {version} ({build}) is not supported for jailbreaking")))?;
    let atv = prepare(paths, platform)?;
    let bootstrap = atv.join("atv-bootstrap.tar");
    let untether_file = atv.join(untether);
    // every input is checked before the first change on the device
    fs::ensure_file(&bootstrap)?;
    fs::ensure_file(&untether_file)?;
    for name in extras {
        fs::ensure_file(&jb.join(name))?;
    }
    remote.run("mount.sh pv")?;
    if installed {
        crate::ui::warn("The device is already jailbroken, only OpenSSH is installed");
    } else {
        // the fstab archives hold private/etc/fstab, they are unpacked over the system
        if version.starts_with("8.") {
            remote.unpack(&jb.join("fstab8.tar"), false)?;
        } else if version.starts_with("6.") {
            remote.unpack(&jb.join("fstab_rw.tar"), false)?;
        }
        remote.put(&untether_file, "/mnt1")?;
        remote.run(&format!("tar -xvf /mnt1/{untether} -C /mnt1; rm /mnt1/{untether}"))?;
        remote.unpack(&bootstrap, false)?;
    }
    for name in extras {
        remote.unpack(&jb.join(name), name.ends_with(".gz"))?;
    }
    if let Err(error) = remote.run("reboot_bak") {
        crate::ui::warn(&format!("reboot: {}", error.message));
    }
    crate::ui::log("Done. The device should reboot now");
    Ok(())
}
