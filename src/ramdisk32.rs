use crate::config::Paths;
use crate::device::{self, Device, Mode};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::keys::{self, Key, Keys};
use crate::platform::Platform;
use crate::restore;
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};

// a 32-bit boot ramdisk decrypts five img3 objects, patches the two bootloaders,
// grafts an ssh tar into the restore ramdisk and boots it through irecovery
pub struct Ramdisk32<'a> {
    pub paths: &'a Paths,
    pub platform: &'a Platform,
    pub tools: &'a Toolbox,
    pub device: &'a Device,
    pub build: String,
}

impl<'a> Ramdisk32<'a> {
    pub fn new(paths: &'a Paths, platform: &'a Platform, tools: &'a Toolbox, device: &'a Device, build: Option<String>) -> Self {
        let build = build.unwrap_or_else(|| default_build(device));
        Self { paths, platform, tools, device, build }
    }

    pub fn prepare(&self) -> Result<PathBuf> {
        device::validate_build(&self.build)?;
        if !self.device.is_32bit() {
            return Err(Error::new("the 32-bit ramdisk needs an armv7 device"));
        }
        let dir = self.paths.saved.join(&self.device.product).join(format!("ramdisk_{}", self.build));
        fs::create_dir(&dir)?;
        let release = ipsw::release(self.paths, self.platform, &self.device.product, &self.build)?;
        let keys = keys::fetch(self.paths, self.platform, &self.device.product, &self.build)?;
        let work = self.paths.tmp.join(format!("ramdisk32-{}-{}", self.device.product, self.build));
        fs::remove_dir(&work)?;
        fs::create_dir(&work)?;

        for component in ["iBSS", "iBEC", "DeviceTree", "Kernelcache", "RestoreRamdisk"] {
            let key = find_key(&keys, component, &self.device.model)
                .ok_or_else(|| Error::new(format!("firmware key {} is missing", component)))?;
            let name = key.filename.clone();
            let member = member_path(component, &name);
            let source = work.join(format!("{}.orig", component));
            if !source.is_file() {
                let cached = dir.join(&name);
                if cached.is_file() {
                    fs::copy(&cached, &source)?;
                } else {
                    download(self, &release.url, &member, &source)?;
                    fs::copy(&source, &cached)?;
                }
            }
            self.decrypt(component, &source, &key, &work)?;
        }

        self.patch_ibss(&work)?;
        self.patch_ibec(&work)?;
        self.patch_ramdisk(&work)?;
        fs::copy(&work.join("iBSS"), &dir.join("iBSS"))?;
        fs::copy(&work.join("iBEC"), &dir.join("iBEC"))?;
        fs::copy(&work.join("DeviceTree.dec"), &dir.join("DeviceTree"))?;
        fs::copy(&work.join("Kernelcache.dec"), &dir.join("Kernelcache"))?;
        fs::copy(&work.join("Ramdisk.dmg"), &dir.join("Ramdisk.dmg"))?;
        crate::ui::log(&format!("32-bit SSH ramdisk files are in {}", dir.display()));
        Ok(dir)
    }

    fn decrypt(&self, component: &str, source: &Path, key: &Key, work: &Path) -> Result<()> {
        let dest = work.join(format!("{}.dec", component));
        if self.build.starts_with("14") {
            fs::copy(source, &dest)?;
            return Ok(());
        }
        let mut command = self.tools.command("xpwntool")?;
        command = command
            .arg(source)
            .arg(&dest)
            .args(["-iv", &key.iv, "-k", &key.key]);
        if !(self.device.proc() == 1 || self.device.product == "iPod2,1") {
            command = command.arg("-decrypt");
        }
        command.cwd(work).run_streamed()?;
        if !dest.is_file() {
            return Err(Error::new(format!("decrypting {} failed", component)));
        }
        Ok(())
    }

    fn patch_ibss(&self, work: &Path) -> Result<()> {
        let dec = work.join("iBSS.dec");
        let raw = work.join("iBSS.raw");
        self.tools.run("xpwntool", &[&dec.display().to_string(), &raw.display().to_string()])?;
        let patched = work.join("iBSS.patched");
        self.tools.run(
            "iBoot32Patcher",
            &[&raw.display().to_string(), &patched.display().to_string(), "--rsa", "--debug", "-b", "pio-error=0"],
        )?;
        self.tools.run(
            "xpwntool",
            &[
                &patched.display().to_string(),
                &work.join("iBSS").display().to_string(),
                "-t",
                &work.join("iBSS.orig").display().to_string(),
            ],
        )?;
        Ok(())
    }

    fn patch_ibec(&self, work: &Path) -> Result<()> {
        if (self.build.starts_with('7') || self.build.starts_with('8')) && !self.device.product.starts_with("iPad") {
            fs::copy(&work.join("iBEC.dec"), &work.join("iBEC"))?;
            return Ok(());
        }
        let dec = work.join("iBEC.dec");
        let raw = work.join("iBEC.raw");
        self.tools.run("xpwntool", &[&dec.display().to_string(), &raw.display().to_string()])?;
        let patched = work.join("iBEC.patched");
        self.tools.run(
            "iBoot32Patcher",
            &[
                &raw.display().to_string(),
                &patched.display().to_string(),
                "--rsa",
                "--debug",
                "-b",
                "rd=md0 -v amfi=0xff amfi_get_out_of_my_way=1 cs_enforcement_disable=1 pio-error=0",
            ],
        )?;
        self.tools.run(
            "xpwntool",
            &[
                &patched.display().to_string(),
                &work.join("iBEC").display().to_string(),
                "-t",
                &work.join("iBEC.orig").display().to_string(),
            ],
        )?;
        Ok(())
    }

    fn patch_ramdisk(&self, work: &Path) -> Result<()> {
        let dec = work.join("RestoreRamdisk.dec");
        let raw = work.join("Ramdisk.raw");
        self.tools.run("xpwntool", &[&dec.display().to_string(), &raw.display().to_string()])?;
        self.tools.run("hfsplus", &[&raw.display().to_string(), "grow", "32000000"])?;
        self.tools.run("hfsplus", &[&raw.display().to_string(), "untar", &self.paths.resource("sshrd/sbplist.tar").display().to_string()])?;
        let ssh = if self.device.proc() == 1 || self.device.product == "iPod2,1" {
            "sshrd/ssh_old.tar.gz"
        } else {
            "sshrd/ssh.tar.gz"
        };
        let gz = self.paths.resource(ssh);
        let tar = work.join("ssh.tar");
        fs::copy(&gz, &work.join("ssh.tar.gz"))?;
        CommandSpec::new("gzip").args(["-df"]).arg(work.join("ssh.tar.gz")).cwd(work).run_streamed()?;
        if !tar.is_file() {
            return Err(Error::new("the 32-bit ssh tar is missing"));
        }
        self.tools.run("hfsplus", &[&raw.display().to_string(), "untar", &tar.display().to_string()])?;
        if self.device.version_major() == 8 && self.device.proc() != 1 {
            let bin = self.paths.resource("jailbreak/daibutsu/bin.tar");
            if bin.is_file() {
                self.tools.run("hfsplus", &[&raw.display().to_string(), "untar", &bin.display().to_string()])?;
            }
        }
        let _ = self.tools.run("hfsplus", &[&raw.display().to_string(), "mv", "sbin/reboot", "sbin/reboot_bak"]);
        let _ = self.tools.run("hfsplus", &[&raw.display().to_string(), "mv", "sbin/halt", "sbin/halt_bak"]);
        if self.build.starts_with("12") || self.build.starts_with("13") || self.build.starts_with("14") {
            let wrapper = work.join("restored_external");
            fs::write_string(&wrapper, "#!/bin/bash\n/sbin/sshd; exec /usr/local/bin/restored_external_o\n")?;
            let _ = self.tools.run("hfsplus", &[&raw.display().to_string(), "mv", "usr/local/bin/restored_external", "usr/local/bin/restored_external_o"]);
            self.tools.run("hfsplus", &[&raw.display().to_string(), "add", &wrapper.display().to_string(), "usr/local/bin/restored_external"])?;
            self.tools.run("hfsplus", &[&raw.display().to_string(), "chmod", "755", "usr/local/bin/restored_external"])?;
            self.tools.run("hfsplus", &[&raw.display().to_string(), "chown", "0:0", "usr/local/bin/restored_external"])?;
        }
        self.tools.run(
            "xpwntool",
            &[&raw.display().to_string(), &work.join("Ramdisk.dmg").display().to_string(), "-t", &dec.display().to_string()],
        )?;
        if !work.join("Ramdisk.dmg").is_file() {
            return Err(Error::new("repacking the restore ramdisk failed"));
        }
        Ok(())
    }

    pub fn boot(&self, dir: &Path) -> Result<()> {
        if self.device.mode != Mode::Dfu {
            return Err(Error::new("the device must be in pwned DFU mode to boot the ramdisk"));
        }
        crate::ui::log("Booting the 32-bit SSH ramdisk, please wait...");
        if self.device.proc() < 5 {
            self.send(&dir.join("iBSS"), None)?;
        }
        if !(self.build.starts_with('7') || self.build.starts_with('8')) {
            self.send(&dir.join("iBEC"), None)?;
        }
        restore::wait_for_mode(self.tools, Mode::Recovery, 20)?;
        self.send(&dir.join("Ramdisk.dmg"), Some("ramdisk"))?;
        self.send(&dir.join("DeviceTree"), Some("devicetree"))?;
        self.send(&dir.join("Kernelcache"), Some("bootx"))?;
        Ok(())
    }

    pub fn boot_just(&self, dir: &Path) -> Result<()> {
        if self.device.mode != Mode::Dfu {
            return Err(Error::new("the device must be in pwned DFU mode to just boot"));
        }
        if self.device.proc() < 5 {
            self.send(&dir.join("iBSS"), None)?;
        }
        if !(self.build.starts_with('7') || self.build.starts_with('8')) {
            self.send(&dir.join("iBEC"), None)?;
        }
        restore::wait_for_mode(self.tools, Mode::Recovery, 20)?;
        self.send(&dir.join("DeviceTree"), Some("devicetree"))?;
        self.send(&dir.join("Kernelcache"), Some("bootx"))?;
        Ok(())
    }

    fn send(&self, file: &Path, command: Option<&str>) -> Result<()> {
        if !file.is_file() {
            return Err(Error::new(format!("{} is missing", file.display())));
        }
        let mut send = self.tools.command("irecovery")?;
        send = send.args(["-f"]).arg(file);
        send.run_streamed()?;
        if let Some(command) = command {
            self.tools.run("irecovery", &["-c", command])?;
        }
        Ok(())
    }
}

fn default_build(device: &Device) -> String {
    let build = match device.product.as_str() {
        "iPhone1,1" | "iPhone1,2" | "iPod1,1" => "7E18",
        "iPod2,1" => "8C148",
        "iPod3,1" | "iPad1,1" => "9B206",
        "iPhone2,1" | "iPod4,1" => "10B500",
        "iPhone5,3" | "iPhone5,4" => "11D257",
        p if p.starts_with("AppleTV") => "10B809",
        _ => "10B329",
    };
    if device.version_major() >= 9 {
        "13G36".to_string()
    } else {
        build.to_string()
    }
}

fn find_key<'a>(keys: &'a Keys, component: &str, _model: &str) -> Option<&'a Key> {
    if component == "Kernelcache" {
        return keys.get("KernelCache").or_else(|| keys.get("Kernelcache"));
    }
    keys.get(component)
}

fn member_path(component: &str, name: &str) -> String {
    match component {
        "iBSS" | "iBEC" => format!("Firmware/dfu/{}", name),
        "DeviceTree" => format!("Firmware/all_flash/{}", name),
        _ => name.to_string(),
    }
}

fn download(ramdisk: &Ramdisk32<'_>, url: &str, member: &str, dest: &Path) -> Result<()> {
    let command = ramdisk.tools.command("pzb")?;
    command
        .args(["-g", member, "-o"])
        .arg(dest)
        .arg(url)
        .cwd(&ramdisk.paths.tmp)
        .run_streamed()?;
    if !dest.is_file() || fs::size(dest) == 0 {
        return Err(Error::new(format!("downloading {} failed", member)));
    }
    Ok(())
}

pub fn jailbreak(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    build: Option<String>,
    stashing: bool,
    hacktivate: bool,
) -> Result<()> {
    let ramdisk = Ramdisk32::new(paths, platform, tools, device, build);
    let dir = ramdisk.prepare()?;
    if device.mode != Mode::Dfu {
        restore::pwn_dfu(paths, platform, tools, device, false)?;
    }
    ramdisk.boot(&dir)?;
    crate::jailbreak::jailbreak(paths, platform, tools, device, stashing, hacktivate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_builds_match_the_original() {
        let device = Device { product: "iPhone5,1".into(), version: "10.3.4".into(), ..Device::default() };
        assert_eq!(default_build(&device), "13G36");
        let device = Device { product: "iPhone2,1".into(), version: "6.1.6".into(), ..Device::default() };
        assert_eq!(default_build(&device), "10B500");
    }

    #[test]
    fn member_paths_are_right() {
        assert_eq!(member_path("iBSS", "iBSS.n94ap.RELEASE.dfu"), "Firmware/dfu/iBSS.n94ap.RELEASE.dfu");
        assert_eq!(member_path("Kernelcache", "kernelcache.release.n94"), "kernelcache.release.n94");
    }
}
