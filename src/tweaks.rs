// the small device actions of the original kit that run over ssh, on the booted system or on the
// ssh ramdisk
use crate::config::Paths;
use crate::device::{Device, Mode, PROC_32BIT};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::platform::Platform;
use crate::ssh::{self, Forward};
use crate::tools::Toolbox;
use crate::ui;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCKDOWND: &str = "/usr/libexec/lockdownd";
const DATA_ARK: &str = "/private/var/root/Library/Lockdown/data_ark.plist";
const CYDIA_AUTOINSTALL: &str = "/var/root/Media/Cydia/AutoInstall";
const SYSTEM_VERSION: &str = "/mnt1/System/Library/CoreServices/SystemVersion.plist";

// a root shell reached through a forwarded port, the forward lives as long as this value
pub struct Remote<'a> {
    tools: &'a Toolbox,
    forward: Forward,
    password: String,
}

impl<'a> Remote<'a> {
    pub fn open(paths: &Paths, tools: &'a Toolbox, password: String) -> Result<Self> {
        let forward = ssh::forward(tools, paths, 6414, 22)?;
        ui::print("* Waiting for the device to answer on SSH...");
        ssh::wait(tools, forward.port, "root", &password, Duration::from_secs(90))?;
        Ok(Self { tools, forward, password })
    }

    // openssh on a booted jailbroken device, alpine unless it was changed
    pub fn booted(paths: &Paths, tools: &'a Toolbox) -> Result<Self> {
        ui::print("* Install OpenSSH on the device first. Press Enter for the default password, alpine");
        let password = ui::read_password("SSH root password: ")?;
        let password = if password.trim().is_empty() { "alpine".to_string() } else { password.trim().to_string() };
        Self::open(paths, tools, password)
    }

    pub fn run(&self, command: &str) -> Result<String> {
        ssh::ssh(self.tools, self.forward.port, "root", &self.password, command)
    }

    pub fn has(&self, path: &str) -> Result<bool> {
        Ok(self.run(&format!("test -e '{path}' && echo yes || echo no"))? == "yes")
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        ssh::capture_bytes(self.tools, self.forward.port, "root", &self.password, &format!("cat '{path}'"))
    }

    // streams an archive into tar on the device, over the system partition
    pub fn unpack(&self, archive: &Path, gzip: bool) -> Result<()> {
        ssh::send_tar(self.tools, self.forward.port, "root", &self.password, archive, "/mnt1", gzip)
    }

    pub fn put(&self, file: &Path, dest: &str) -> Result<()> {
        ssh::scp(self.tools, self.forward.port, "root", &self.password, &[file], dest)
    }
}

pub fn can_hacktivate(device: &Device) -> bool {
    device.mode == Mode::Normal && hacktivation_supported(device)
}

// the version has to be filled in, from the running system or from the mounted one
pub fn hacktivation_supported(device: &Device) -> bool {
    if device.version_major() > 7 {
        return false;
    }
    let product = device.product.as_str();
    let version = device.version.as_str();
    if product.starts_with("iPhone1,") {
        return ["3.1", "4.1", "4.2"].iter().any(|prefix| version.starts_with(prefix));
    }
    let listed = product == "iPad1,1" || product.starts_with("iPhone2,") || product.starts_with("iPhone3,") || product == "iPod4,1";
    listed && (3..=7).contains(&device.version_major())
}

// some targets have no lockdownd patch, a data_ark entry marks them activated instead
pub fn uses_data_ark(device: &Device) -> bool {
    let product = device.product.as_str();
    let version = device.version.as_str();
    (product == "iPhone3,3" && version.starts_with("4.2"))
        || (product == "iPhone2,1" && version.starts_with("3.0"))
        || (device.proc() == 1 && version.starts_with("3.") && version != "3.1.3")
        || version.starts_with("7.")
}

// the bundle folder name of the lockdownd patch, a4 and later share the 3gs patches except on 3.2
pub fn hacktivate_bundle(device: &Device) -> String {
    let shares = device.proc() >= 4 && device.product != "iPhone2,1" && !device.version.starts_with("3.2");
    let product = if shares { "iPhone2,1" } else { device.product.as_str() };
    format!("Down_{}_{}_", product, device.version)
}

fn lockdownd_patch(paths: &Paths, device: &Device) -> Result<PathBuf> {
    let prefix = hacktivate_bundle(device);
    fs::list_dir(&paths.resource("firmware/FirmwareBundles"))?
        .into_iter()
        .filter(|dir| fs::file_name(dir).starts_with(&prefix))
        .map(|dir| dir.join("lockdownd.patch"))
        .find(|patch| patch.is_file())
        .ok_or_else(|| Error::new(format!("there is no lockdownd patch for {} iOS {}", device.product, device.version)))
}

pub fn hacktivate(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<()> {
    if !can_hacktivate(device) {
        return Err(Error::new("hacktivation is not supported for this device and version"));
    }
    check_hacktivation_files(paths, device)?;
    let remote = Remote::booted(paths, tools)?;
    if !uses_data_ark(device) && remote.has(&format!("{LOCKDOWND}.orig"))? {
        return Err(Error::new("the device is already hacktivated").hint("* Use Revert Hacktivation to undo it"));
    }
    apply_hacktivation(paths, tools, device, &remote, "")?;
    remote.run("reboot")?;
    ui::log("Done. The device should reboot now");
    Ok(())
}

// everything hacktivation copies or patches with, checked before the device is changed
pub fn check_hacktivation_files(paths: &Paths, device: &Device) -> Result<()> {
    if !uses_data_ark(device) {
        lockdownd_patch(paths, device)?;
    } else if device.product == "iPhone3,3" && device.version_major() == 4 {
        fs::ensure_file(&paths.resource("jailbreak/bspqmishim.deb"))?;
    }
    Ok(())
}

// root is empty on a running system and the mount point of the system on the ramdisk
pub fn apply_hacktivation(paths: &Paths, tools: &Toolbox, device: &Device, remote: &Remote<'_>, root: &str) -> Result<()> {
    let ramdisk = !root.is_empty();
    let work = paths.tmp.join("hacktivate");
    fs::create_dir(&work)?;
    if uses_data_ark(device) {
        let ark = work.join("data_ark.plist");
        fs::write_string(&ark, "<plist><dict><key>com.apple.mobile.lockdown_cache-ActivationState</key><string>FactoryActivated</string></dict></plist>\n")?;
        remote.put(&ark, &format!("{root}{DATA_ARK}"))?;
        // the cdma iphone 4 loses its baseband on 4.x without the shim
        if device.product == "iPhone3,3" && device.version_major() == 4 {
            let shim = paths.resource("jailbreak/bspqmishim.deb");
            if ramdisk {
                // cydia installs it on the first boot, dpkg cannot run on the ramdisk
                let folder = format!("{root}/private/var/root/Media/Cydia/AutoInstall");
                remote.run(&format!("mkdir -p {folder}"))?;
                remote.put(&shim, &format!("{folder}/bspqmishim.deb"))?;
            } else {
                remote.put(&shim, "/tmp/bspqmishim.deb")?;
                remote.run("dpkg -i /tmp/bspqmishim.deb")?;
            }
        }
        return Ok(());
    }
    let target = format!("{root}{LOCKDOWND}");
    if remote.has(&format!("{target}.orig"))? {
        ui::warn("The device is already hacktivated");
        return Ok(());
    }
    let patch = lockdownd_patch(paths, device)?;
    let original = work.join("lockdownd");
    let bytes = remote.read(&target)?;
    if bytes.is_empty() {
        return Err(Error::new("could not read lockdownd from the device"));
    }
    fs::write(&original, &bytes)?;
    let patched = work.join("lockdownd.patched");
    tools.run("bspatch", &[&original.display().to_string(), &patched.display().to_string(), &patch.display().to_string()])?;
    if fs::size(&patched) == 0 {
        return Err(Error::new("patching lockdownd failed"));
    }
    // keep the original before anything is written over it
    remote.run(&format!("mv {target} {target}.orig"))?;
    if let Err(error) = remote.put(&patched, &target).and_then(|()| remote.run(&format!("chmod +x {target}")).map(drop)) {
        remote.run(&format!("cp {target}.orig {target}"))?;
        return Err(error);
    }
    Ok(())
}

pub fn revert_hacktivate(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device) -> Result<()> {
    if !can_hacktivate(device) {
        return Err(Error::new("hacktivation is not supported for this device and version"));
    }
    let remote = Remote::booted(paths, tools)?;
    if device.version_major() <= 6 {
        if remote.has(&format!("{LOCKDOWND}.orig"))? {
            remote.run(&format!("cp {LOCKDOWND}.orig {LOCKDOWND}"))?;
        } else {
            ui::warn("lockdownd.orig is missing, taking lockdownd from the IPSW");
            let stock = stock_lockdownd(paths, platform, tools, device)?;
            remote.put(&stock, LOCKDOWND)?;
        }
    }
    remote.run(&format!("chmod +x {LOCKDOWND}; rm -f {LOCKDOWND}.orig /var/root/Library/Lockdown/data_ark.plist; reboot"))?;
    ui::log("Done. The device should reboot now");
    Ok(())
}

fn stock_lockdownd(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device) -> Result<PathBuf> {
    let keys = crate::keys::fetch(paths, platform, &device.product, &device.build)?;
    let root = keys.require("RootFS")?;
    let image = ipsw::fetch(paths, platform, &device.product, &device.build, &paths.root)?;
    let work = paths.tmp.join("lockdownd");
    fs::create_dir(&work)?;
    let dmg = work.join("rootfs.dmg");
    ipsw::extract_member(&image, &root.filename, &dmg)?;
    let plain = work.join("rootfs.dec");
    tools.run("dmg", &["extract", &dmg.display().to_string(), &plain.display().to_string(), "-k", &root.key])?;
    tools
        .command("hfsplus")?
        .arg(&plain)
        .args(["extract", "usr/libexec/lockdownd"])
        .cwd(&work)
        .run_streamed()?;
    let found = work.join("lockdownd");
    if fs::size(&found) == 0 {
        return Err(Error::new("could not get lockdownd from the IPSW"));
    }
    Ok(found)
}

// cydia installs every package of this folder on the next boot
pub fn cydia_install(paths: &Paths, tools: &Toolbox, device: &Device) -> Result<()> {
    if device.mode != Mode::Normal || device.version_major() > 10 {
        return Err(Error::new("cydia packages need a booted device on iOS 10 or lower"));
    }
    let path = PathBuf::from(ui::read_line("Enter the path to the .deb file: ")?.trim());
    if path.extension().and_then(|ext| ext.to_str()) != Some("deb") || !path.is_file() {
        return Err(Error::new("choose an existing .deb file"));
    }
    let remote = Remote::booted(paths, tools)?;
    remote.run(&format!("mkdir -p {CYDIA_AUTOINSTALL}"))?;
    remote.put(&path, CYDIA_AUTOINSTALL)?;
    ui::log("Copied. Reboot the device to install the package");
    Ok(())
}

// ProductVersion and ProductBuildVersion of an installed system
pub fn parse_system_version(bytes: &[u8]) -> Result<(String, String)> {
    let value = crate::plist::parse(bytes)?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(crate::plist::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .ok_or_else(|| Error::new(format!("SystemVersion.plist has no {key}")))
    };
    Ok((text("ProductVersion")?, text("ProductBuildVersion")?))
}

fn set_clock(remote: &Remote<'_>) -> Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::new("the clock of this computer is before 1970"))?;
    remote.run(&format!("date -s @{}", now.as_secs()))?;
    Ok(())
}

pub fn update_datetime(remote: &Remote<'_>) -> Result<()> {
    set_clock(remote)?;
    ui::log("The device clock now matches this computer");
    Ok(())
}

// mounts the system partition on the ramdisk and reads which system is installed
pub fn installed_version(remote: &Remote<'_>, device: &Device) -> Result<(String, String)> {
    set_clock(remote)?;
    if device.proc() <= PROC_32BIT || device.product.starts_with("AppleTV") {
        remote.run("mount.sh root")?;
    } else {
        remote.run("/sbin/mount_hfs /dev/disk0s1s1 /mnt1")?;
    }
    parse_system_version(&remote.read(SYSTEM_VERSION)?)
}

// the powdersn0w and drav6 devices boot through variables in nvram
pub fn has_removable_exploit(device: &Device) -> bool {
    let product = device.product.as_str();
    let powder = product == "iPad1,1"
        || ["iPhone3,", "iPhone4,", "iPhone5,", "iPad2,", "iPad3,"].iter().any(|prefix| product.starts_with(prefix))
        || matches!(product, "iPod3,1" | "iPod5,1");
    powder || product == "iPod4,1"
}

// the start sector for the ios 3 exploit partition and its length, from the output of fdisk
pub fn exploit_partition(fdisk: &str) -> Result<(u64, u64)> {
    let bad = || Error::new("could not read the partition table of the device");
    let line = fdisk.lines().find(|line| line.contains("AF")).ok_or_else(bad)?;
    let tail = line.rsplit('-').next().ok_or_else(bad)?;
    let end: u64 = tail.split(']').next().ok_or_else(bad)?.trim().parse().map_err(|_| bad())?;
    let sector: u64 = fdisk
        .lines()
        .find(|line| line.contains("Sector size"))
        .and_then(|line| line.split_whitespace().nth(2))
        .and_then(|word| word.parse().ok())
        .filter(|&size| size > 0 && size <= 65536)
        .ok_or_else(bad)?;
    Ok((end.checked_add(63).ok_or_else(bad)?, 65536 / sector))
}

const BOOT_RAMDISK: &str = "nvram boot-ramdisk=/a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/u/v/w/x/y/z/0/1/2/3/4/5/6/7/8/9/A/B/C/disk.dmg";

// runs on the ssh ramdisk. off removes the boot variables that start the exploit, on restores them
pub fn set_exploit(paths: &Paths, remote: &Remote<'_>, device: &Device, enable: bool) -> Result<()> {
    remote.run(&format!("nvram -c; nvram boot-partition={}", if enable { 2 } else { 0 }))?;
    if enable {
        match device.product.as_str() {
            "iPad1,1" | "iPod3,1" => {
                if installed_version(remote, device)?.0.starts_with("3.") {
                    ios3_exploit(paths, remote, device)?;
                }
            }
            "iPhone3,1" => {}
            "iPhone4,1" => {
                let details = ["Yes for a 6.1.3 base (DRA v6), no for a 7.1.x base".to_string()];
                if !ui::confirm_with_details("Is the base version iOS 6.1.3?", &details, true)? {
                    remote.run(BOOT_RAMDISK)?;
                }
            }
            _ => {
                remote.run(BOOT_RAMDISK)?;
            }
        }
    } else if device.product == "iPad1,1" {
        let (version, build) = installed_version(remote, device)?;
        if version.starts_with("3.") && remote.has("/mnt1/bin/bash")? {
            extract_untether(paths, remote, &format!("greenpois0n/{}_{}.tar", device.product, build))?;
        }
    }
    ui::print(&remote.run("nvram -p")?);
    ui::log("Done");
    Ok(())
}

fn extract_untether(paths: &Paths, remote: &Remote<'_>, name: &str) -> Result<()> {
    let tar = paths.resource("jailbreak").join(name);
    fs::ensure_file(&tar)?;
    let file = fs::file_name(&tar);
    remote.put(&tar, "/mnt1")?;
    remote.run(&format!("tar -xvf '/mnt1/{file}' -C /mnt1; rm '/mnt1/{file}'"))?;
    Ok(())
}

fn ios3_exploit(paths: &Paths, remote: &Remote<'_>, device: &Device) -> Result<()> {
    let exploit = paths.resource(format!("firmware/src/target/{}/9B206/exploit", device.model));
    fs::ensure_file(&exploit)?;
    // the ipad also needs its saved iboot, check for it before the partition table changes
    let iboot = match (device.product.as_str(), device.ecid) {
        ("iPad1,1", Some(ecid)) => {
            let path = paths.saved.join("iPad1,1").join(format!("iBoot3_{ecid}"));
            fs::ensure_file(&path)?;
            Some(path)
        }
        _ => None,
    };
    let (offset, size) = exploit_partition(&remote.run("fdisk /dev/rdisk0")?)?;
    ui::log(&format!("Writing the exploit partition at sector {offset}, {size} sectors"));
    remote.run(&format!("echo -e 'e 3\\nAF\\n\\n{offset}\\n{size}\\nw\\ny\\nq\\n' | fdisk -e /dev/rdisk0"))?;
    remote.put(&exploit, "/")?;
    remote.run("dd of=/dev/rdisk0s3 if=/exploit bs=64k count=1")?;
    if let Some(iboot) = iboot {
        remote.put(&iboot, "/mnt1/iBEC")?;
    }
    if remote.has("/mnt1/bin/bash")? {
        let (_, build) = installed_version(remote, device)?;
        remote.put(&paths.resource("jailbreak/fstab_new"), "/mnt1/private/etc/fstab")?;
        extract_untether(paths, remote, &format!("greenpois0n/{}_{}.tar", device.product, build))?;
    }
    remote.run("nvram auto-boot=1")?;
    Ok(())
}

const IPWNDFU_COMMIT: &str = "58effb3826e0b668073317b81aa36074f1a6af74";
const IPWNDFU_SHA1: &str = "8ebf65d3ab5928aff4557124873922d5f51f986a";
const IBSS_435_SHA1: &str = "eb90af5310a958e6186f32c1440002962d1f975d";
const IBSS_435_URL: &str = "http://appldnld.apple.com/iPhone4/041-1965.20110721.gxUB5/iPhone2,1_4.3.5_8L1_Restore.ipsw";

pub fn can_alloc8(device: &Device) -> bool {
    device.product == "iPhone2,1" && device.new_brandrom != Some(0) && device.mode != Mode::Normal
}

// writes the alloc8 exploit to the nor of a new bootrom 3gs, after a successful restore of the
// matching firmware
pub fn alloc8(paths: &Paths, platform: &Platform, tools: &Toolbox, device: &Device) -> Result<()> {
    if !can_alloc8(device) {
        return Err(Error::new("alloc8 is only for the new bootrom iPhone 3GS in recovery or DFU mode"));
    }
    if !ui::confirm("This writes to the NOR flash of the device. Continue?", false)? {
        return Ok(());
    }
    crate::restore::pwn_dfu(paths, platform, tools, device, false)?;
    let dir = paths.saved.join("ipwndfu_python3");
    let marker = dir.join("sha1check");
    if !dir.join("ipwndfu").is_file() || fs::read_first_line(&marker).unwrap_or_default() != IPWNDFU_SHA1 {
        let zip = paths.tmp.join("ipwndfu.zip");
        ipsw::download(paths, platform, &format!("https://github.com/LukeZGD/ipwndfu/archive/{IPWNDFU_COMMIT}.zip"), &zip)?;
        fs::verify_sha1(&zip, IPWNDFU_SHA1)?;
        let unpack = paths.tmp.join("ipwndfu");
        ipsw::extract_all(&zip, &unpack)?;
        fs::remove_dir(&dir)?;
        std::fs::rename(unpack.join(format!("ipwndfu-{IPWNDFU_COMMIT}")), &dir).map_err(|e| Error::io(&dir, "move ipwndfu into place", e))?;
        fs::write_string(&marker, IPWNDFU_SHA1)?;
    }
    let ibss = paths.saved.join("n88ap-iBSS-4.3.5.img3");
    if fs::size(&ibss) == 0 {
        let work = paths.tmp.join("alloc8");
        fs::create_dir(&work)?;
        tools
            .command("pzb")?
            .args(["-g", "Firmware/dfu/iBSS.n88ap.RELEASE.dfu", "-o", "iBSS.img3", IBSS_435_URL])
            .cwd(&work)
            .run_streamed()?;
        let found = work.join("iBSS.img3");
        fs::verify_sha1(&found, IBSS_435_SHA1)?;
        fs::copy(&found, &ibss)?;
    }
    fs::verify_sha1(&ibss, IBSS_435_SHA1)?;
    fs::copy(&ibss, &dir.join("n88ap-iBSS-4.3.5.img3"))?;
    crate::shell::CommandSpec::new("python3")
        .args(["ipwndfu", "-x"])
        .cwd(&dir)
        .run_streamed()
        .map_err(|error| error.hint("* Force restart the device, enter DFU mode and try again. pyusb must be installed"))?;
    ui::log("alloc8 is installed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(product: &str, version: &str) -> Device {
        Device { product: product.into(), version: version.into(), mode: Mode::Normal, ..Device::default() }
    }

    #[test]
    fn hacktivation_follows_the_original_list() {
        for (product, version, allowed) in [
            ("iPhone1,2", "4.2.1", true),
            ("iPhone1,1", "3.0", false),
            ("iPhone2,1", "6.1.6", true),
            ("iPhone3,1", "7.1.2", true),
            ("iPod4,1", "6.1.6", true),
            ("iPhone4,1", "6.1.3", false),
            ("iPhone3,1", "8.0", false),
        ] {
            assert_eq!(can_hacktivate(&device(product, version)), allowed, "{product} {version}");
        }
    }

    #[test]
    fn patches_are_shared_with_the_3gs_and_data_ark_covers_the_rest() {
        assert_eq!(hacktivate_bundle(&device("iPhone3,1", "6.1.3")), "Down_iPhone2,1_6.1.3_");
        assert_eq!(hacktivate_bundle(&device("iPad1,1", "3.2.2")), "Down_iPad1,1_3.2.2_");
        assert!(uses_data_ark(&device("iPhone3,3", "4.2.6")));
        assert!(uses_data_ark(&device("iPhone2,1", "7.0")));
        assert!(!uses_data_ark(&device("iPhone2,1", "6.1.3")));
    }

    #[test]
    fn the_exploit_partition_comes_from_fdisk() {
        let table = "Disk: /dev/rdisk0\tgeometry\nSector size: 8192 bytes\n 1: AF 0 1 - [ 63 - 100000] HFS+\n";
        assert_eq!(exploit_partition(table).unwrap(), (100063, 8));
        assert!(exploit_partition("Sector size: 0\n 1: AF [ 1 - 5]").is_err());
        assert!(exploit_partition("nothing here").is_err());
    }

    #[test]
    fn a_system_version_plist_is_read() {
        let text = b"<plist version=\"1.0\"><dict><key>ProductVersion</key><string>6.1.3</string><key>ProductBuildVersion</key><string>10B329</string></dict></plist>";
        assert_eq!(parse_system_version(text).unwrap(), ("6.1.3".into(), "10B329".into()));
        assert!(parse_system_version(b"<plist version=\"1.0\"><dict/></plist>").is_err());
    }
}
