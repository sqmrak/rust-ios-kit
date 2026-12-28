use crate::config::Paths;
use crate::device::{self, Device, Mode};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::keys;
use crate::platform::Platform;
use crate::plist;
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::{Path, PathBuf};

// the 64-bit ramdisk follows the sshrd script layout: patch iBSS/iBEC and the kernel,
// graft an ssh tar into the restore ramdisk and boot the four img4 objects
const SSH_TAR_OLD: &str = "https://raw.githubusercontent.com/LukeZGD/sshtars/eed9dcb6aa7562c185eb8b3b66c6035c0b026d47/ssh.tar.gz";
const SSH_TAR_OLD_SHA1: &str = "61975423c096d5f21fd9f8a48042fffd3828708b";
const SSH_TAR_NEW: &str = "https://raw.githubusercontent.com/verygenericname/sshtars/6c05c8a74095c63e1d130ecbf309d77efa6d17d5/ssh.tar.gz";
const SSH_TAR_NEW_SHA1: &str = "b4a47daa18e5a391ff704da8424010a27445d1a6";

pub struct Ramdisk<'a> {
    pub paths: &'a Paths,
    pub platform: &'a Platform,
    pub tools: &'a Toolbox,
    pub device: &'a Device,
    pub build: String,
}

impl<'a> Ramdisk<'a> {
    pub fn new(paths: &'a Paths, platform: &'a Platform, tools: &'a Toolbox, device: &'a Device, build: Option<String>) -> Self {
        let build = build.unwrap_or_else(|| {
            if device.proc() >= 9 || device.product.starts_with("iPad5,") {
                "18C66".to_string()
            } else {
                "16A366".to_string()
            }
        });
        Self { paths, platform, tools, device, build }
    }

    pub fn build_id(&self) -> &str {
        &self.build
    }

    pub fn prepare(&self) -> Result<PathBuf> {
        let build = device::validate_build(&self.build)?;
        if build != self.build {
            return Err(Error::new("the ramdisk build id is not canonical"));
        }
        if self.device.proc() <= device::PROC_32BIT {
            return Err(Error::new("the 64-bit ramdisk needs an arm64 device"));
        }
        let tar_source = ssh_tar_source(&self.build)?;
        let dir = self.paths.saved.join(&self.device.product).join(format!("ramdisk_{}", self.build));
        fs::create_dir(&dir)?;
        let release = ipsw::release(self.paths, self.platform, &self.device.product, &self.build)?;
        let keys = keys::fetch(self.paths, self.platform, &self.device.product, &self.build)?;
        let manifest = self.manifest(&release.url, &dir)?;
        let identity = identity(&manifest, &self.device.model)?;
        let ramdisk_name = manifest
            .path(&format!("BuildIdentities.{}.Manifest.RestoreRamDisk.Info.Path", identity))
            .and_then(plist::Value::as_str)
            .ok_or_else(|| Error::new("the restore ramdisk path is missing from the manifest"))?;
        let version = manifest.get("ProductVersion").and_then(plist::Value::as_str).unwrap_or("");
        let major: u32 = version.split('.').next().and_then(|v| v.parse().ok()).unwrap_or(0);

        let minor: u32 = version.split('.').nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
        let ssh_tar = self.ssh_tar(&dir, tar_source)?;
        let work = self.paths.tmp.join(format!("ramdisk-{}", self.device.product));
        fs::remove_dir(&work)?;
        fs::create_dir(&work)?;
        fs::copy(&ssh_tar, &work.join("ssh.tar"))?;
        let sbplist = self.paths.resource("sshrd/sbplist.tar");
        if !sbplist.is_file() {
            return Err(Error::new(format!("missing {}", sbplist.display())));
        }

        for component in ["iBSS", "iBEC", "DeviceTree", "Kernelcache", "RestoreRamdisk", "Trustcache"] {
            let key = find_key(&keys, component, &self.device.model)
                .ok_or_else(|| Error::new(format!("firmware key {} is missing", component)))?;
            let name = if component == "RestoreRamdisk" {
                ramdisk_name.to_string()
            } else {
                key.filename.clone()
            };
            let member = component_member(component, &name);
            let source = if component == "RestoreRamdisk" {
                work.join("RestoreRamdisk.orig")
            } else {
                work.join(format!("{}.orig", component))
            };
            if !source.is_file() {
                download_member(self, &release.url, &member, &source)?;
                fs::copy(&source, &dir.join(&name))?;
            }
            self.patch(component, &source, &key, &work, (major, minor))?;
        }

        fs::copy(&work.join("iBSS.im4p"), &dir.join("iBSS.im4p"))?;
        fs::copy(&work.join("iBEC.im4p"), &dir.join("iBEC.im4p"))?;
        crate::ui::log(&format!("SSH ramdisk files are in {}", dir.display()));
        Ok(dir)
    }

    fn manifest(&self, url: &str, dir: &Path) -> Result<plist::Value> {
        let path = dir.join("BuildManifest.plist");
        if !path.is_file() {
            let tmp = self.paths.tmp.join("ramdisk-manifest.plist");
            let command = self.tools.command("pzb")?;
            command
                .args(["-g", "BuildManifest.plist", "-o"])
                .arg(&tmp)
                .arg(url)
                .cwd(&self.paths.tmp)
                .run_streamed()?;
            fs::copy(&tmp, &path)?;
        }
        plist::parse(&fs::read(&path)?)
    }

    fn ssh_tar(&self, dir: &Path, (url, sha1): (&str, &str)) -> Result<PathBuf> {
        let gz = dir.join("ssh.tar.gz");
        if !gz.is_file() || fs::sha1(&gz).ok().as_deref() != Some(sha1) {
            ipsw::download(self.paths, self.platform, url, &gz)?;
            fs::verify_sha1(&gz, sha1)?;
        }
        let tar = dir.join("ssh.tar");
        if !tar.is_file() {
            let copy = dir.join("ssh.tar.gz");
            fs::copy(&gz, &copy)?;
            CommandSpec::new("gzip").arg("-df").arg(&copy).run_streamed()?;
            if !tar.is_file() {
                return Err(Error::new("could not decompress the ssh tar"));
            }
        }
        Ok(tar)
    }

    fn patch(&self, component: &str, source: &Path, key: &keys::Key, work: &Path, (major, minor): (u32, u32)) -> Result<()> {
        let cwd = work;
        match component {
            "iBSS" | "iBEC" => {
                let dec = cwd.join(format!("{}.dec", component));
                self.img4_decrypt(source, &dec, &format!("{}{}", key.iv, key.key))?;
                let patched = cwd.join(format!("{}.patched", component));
                let mut patcher = self.tools.command("iBoot64Patcher")?;
                patcher = patcher.arg(&dec).arg(&patched);
                if component == "iBEC" {
                    let mut bootargs = "rd=md0 debug=0x2014e -v wdt=-1".to_string();
                    if self.device.proc() <= 8 {
                        bootargs.push_str(" nand-enable-reformat=1 -restore");
                    }
                    patcher = patcher.args(["-b", &bootargs]);
                }
                patcher.cwd(cwd).run_streamed()?;
                let img4 = cwd.join(format!("{}.img4", component));
                let im4m = self.paths.resource(format!("sshrd/IM4M{}", self.device.proc()));
                let mut pack = self.tools.command("img4")?;
                pack = pack
                    .args(["-i"])
                    .arg(&patched)
                    .args(["-o"])
                    .arg(&img4)
                    .args(["-M"])
                    .arg(&im4m)
                    .args(["-T", &component.to_ascii_lowercase(), "-A"]);
                pack.cwd(cwd).run_streamed()?;
                let dest = if component == "iBSS" {
                    cwd.join("iBSS.im4p")
                } else {
                    cwd.join("iBEC.im4p")
                };
                fs::copy(&img4, &dest)?;
            }
            "Kernelcache" => {
                let raw = cwd.join("Kernelcache.raw");
                self.img4_unwrap(source, &raw)?;
                let patched = cwd.join("Kernelcache.patched");
                self.tools.run("KPlooshFinder", &[&raw.display().to_string(), &patched.display().to_string()])?;
                let patch = cwd.join("Kernelcache.bpatch");
                self.tools.run("kerneldiff", &[&raw.display().to_string(), &patched.display().to_string(), &patch.display().to_string()])?;
                let out = cwd.join("Kernelcache.img4");
                let im4m = self.paths.resource(format!("sshrd/IM4M{}", self.device.proc()));
                let mut pack = self.tools.command("img4")?;
                pack = pack
                    .args(["-i"])
                    .arg(source)
                    .args(["-o"])
                    .arg(&out)
                    .args(["-M"])
                    .arg(&im4m)
                    .args(["-T", "rkrn", "-P"])
                    .arg(&patch);
                if self.device.proc() >= 10 || (self.platform.host == crate::platform::Host::Linux && major >= 14) {
                    pack = pack.arg("-J");
                }
                pack.cwd(cwd).run_streamed()?;
            }
            "DeviceTree" => {
                let out = cwd.join("DeviceTree.img4");
                self.img4_pack(source, &out, "rdtr", None)?;
            }
            "Trustcache" => {
                let out = cwd.join("Trustcache.img4");
                self.img4_pack(source, &out, "rtsc", None)?;
            }
            "RestoreRamdisk" => {
                let raw = cwd.join("ramdisk.raw");
                self.img4_unwrap(source, &raw)?;
                // ios 16.1 moved the restore ramdisk to apfs
                let tool = if major > 16 || (major == 16 && minor >= 1) {
                    "apfs-tool"
                } else {
                    "hfsplus"
                };
                let grown = cwd.join("ramdisk.grown");
                let mut grow = 140_000_000u64;
                loop {
                    fs::copy(&raw, &grown)?;
                    self.tools.run(tool, &[&grown.display().to_string(), "grow", &grow.to_string()])?;
                    let status = self.tool_status(tool, &[&grown.display().to_string(), "untar", &cwd.join("ssh.tar").display().to_string()])?;
                    if status == 0 {
                        break;
                    }
                    grow += 10_000_000;
                    if grow > 400_000_000 {
                        return Err(Error::new("could not grow the restore ramdisk enough for ssh.tar"));
                    }
                }
                self.tools.run(tool, &[&grown.display().to_string(), "untar", &self.paths.resource("sshrd/sbplist.tar").display().to_string()])?;
                let out = cwd.join("RestoreRamdisk.img4");
                self.img4_pack(&grown, &out, "rdsk", Some(&["-A"]))?;
            }
            _ => {}
        }
        Ok(())
    }

    fn img4_decrypt(&self, source: &Path, dest: &Path, key: &str) -> Result<()> {
        let command = self.tools.command("img4")?;
        command.args(["-i"]).arg(source).args(["-o"]).arg(dest).args(["-k", key]).run_streamed()
    }

    fn img4_unwrap(&self, source: &Path, dest: &Path) -> Result<()> {
        let command = self.tools.command("img4")?;
        command.args(["-i"]).arg(source).args(["-o"]).arg(dest).run_streamed()
    }

    fn img4_pack(&self, source: &Path, dest: &Path, kind: &str, extra: Option<&[&str]>) -> Result<()> {
        let im4m = self.paths.resource(format!("sshrd/IM4M{}", self.device.proc()));
        let mut command = self.tools.command("img4")?;
        command = command
            .args(["-i"])
            .arg(source)
            .args(["-o"])
            .arg(dest)
            .args(["-M"])
            .arg(&im4m)
            .args(["-T", kind]);
        if let Some(extra) = extra {
            command = command.args(extra);
        }
        command.run_streamed()
    }

    fn tool_status(&self, tool: &str, args: &[&str]) -> Result<i32> {
        let mut command = self.tools.command(tool)?;
        for arg in args {
            command = command.arg(arg);
        }
        command.status()
    }

    pub fn boot(&self, dir: &Path) -> Result<()> {
        if self.device.mode != Mode::Dfu {
            return Err(Error::new("the device must be in pwned DFU mode to boot the ramdisk"));
        }
        crate::ui::log("Booting the SSH ramdisk, please wait...");
        self.send(&dir.join("iBSS.im4p"), None)?;
        self.send(&dir.join("iBEC.im4p"), None)?;
        self.tools.run("irecovery", &["-c", "go"])?;
        std::thread::sleep(std::time::Duration::from_secs(3));
        self.send(&dir.join("RestoreRamdisk.img4"), Some("ramdisk"))?;
        self.send(&dir.join("DeviceTree.img4"), Some("devicetree"))?;
        self.send(&dir.join("Trustcache.img4"), Some("firmware"))?;
        self.send(&dir.join("Kernelcache.img4"), Some("bootx"))?;
        Ok(())
    }

    pub fn boot_just(&self, dir: &Path) -> Result<()> {
        if self.device.mode != Mode::Dfu {
            return Err(Error::new("the device must be in pwned DFU mode to just boot"));
        }
        self.send(&dir.join("iBSS.im4p"), None)?;
        self.send(&dir.join("iBEC.im4p"), None)?;
        self.tools.run("irecovery", &["-c", "go"])?;
        std::thread::sleep(std::time::Duration::from_secs(3));
        self.send(&dir.join("DeviceTree.img4"), Some("devicetree"))?;
        self.send(&dir.join("Kernelcache.img4"), Some("bootx"))?;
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

pub fn identity(manifest: &plist::Value, model: &str) -> Result<usize> {
    let identities = manifest
        .get("BuildIdentities")
        .and_then(plist::Value::as_array)
        .ok_or_else(|| Error::new("the manifest has no BuildIdentities"))?;
    let wanted_class = format!("{}ap", model);
    for (index, identity) in identities.iter().enumerate() {
        let class = identity.path("Info.DeviceClass").and_then(plist::Value::as_str).unwrap_or("");
        let variant = identity.path("Info.Variant").and_then(plist::Value::as_str).unwrap_or("");
        if class == wanted_class && variant.contains("Erase Install") {
            return Ok(index);
        }
    }
    Err(Error::new(format!("no Erase BuildIdentity for {}", wanted_class)))
}

fn find_key<'a>(keys: &'a keys::Keys, component: &str, model: &str) -> Option<&'a keys::Key> {
    let names: &[&str] = match component {
        "iBSS" => &["iBSS", "iBSS2"],
        "iBEC" => &["iBEC", "iBEC2"],
        "Kernelcache" => &["KernelCache", "Kernelcache"],
        "Trustcache" => &["TrustCache", "Trustcache"],
        other => &[other],
    };
    for name in names {
        if let Some(item) = keys.list.iter().find(|k| {
            k.image.eq_ignore_ascii_case(name)
                && (k.filename.starts_with(&format!("{}.{}", name, model))
                    || !k.filename.contains("."))
        }) {
            return Some(item);
        }
        if let Some(item) = keys.get(name) {
            return Some(item);
        }
    }
    None
}

fn component_member(component: &str, name: &str) -> String {
    match component {
        "iBSS" | "iBEC" => format!("Firmware/dfu/{}", name),
        "DeviceTree" => format!("Firmware/all_flash/{}", name),
        "Trustcache" => format!("Firmware/{}", name),
        _ => name.to_string(),
    }
}

fn download_member(ramdisk: &Ramdisk<'_>, url: &str, member: &str, dest: &Path) -> Result<()> {
    let command = ramdisk.tools.command("pzb")?;
    command
        .args(["-g", member, "-o"])
        .arg(dest)
        .arg(url)
        .cwd(&ramdisk.paths.tmp)
        .run_streamed()?;
    if !dest.is_file() {
        return Err(Error::new(format!("downloading {} failed", member)));
    }
    Ok(())
}

// the ssh tar that matches the ramdisk, iOS 16 and 17 builds need the newer one
pub fn ssh_tar_source(build: &str) -> Result<(&'static str, &'static str)> {
    let has = |prefixes: &[&str]| prefixes.iter().any(|prefix| build.starts_with(prefix));
    if has(&["22"]) {
        Err(Error::new("iOS 18 is not supported; boot an iOS 17 ramdisk instead"))
    } else if has(&["20", "21"]) {
        Ok((SSH_TAR_NEW, SSH_TAR_NEW_SHA1))
    } else if has(&["16", "17", "18", "19", "15E", "15F", "15G"]) {
        Ok((SSH_TAR_OLD, SSH_TAR_OLD_SHA1))
    } else {
        Err(Error::new("SSH ramdisk version not supported, the minimum is iOS 11.3"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_erase_identity() {
        let manifest = plist::parse(
            br#"<plist><dict><key>BuildIdentities</key><array>
            <dict><key>Info</key><dict><key>DeviceClass</key><string>n71ap</string><key>Variant</key><string>Customer Erase Install (IPSW)</string></dict></dict>
            </array></dict></plist>"#,
        )
        .unwrap();
        assert_eq!(identity(&manifest, "n71").unwrap(), 0);
        assert!(identity(&manifest, "n66").is_err());
    }

    #[test]
    fn members_follow_the_ipsw_layout() {
        assert_eq!(component_member("iBSS", "iBSS.n71.RELEASE.im4p"), "Firmware/dfu/iBSS.n71.RELEASE.im4p");
        assert_eq!(component_member("Kernelcache", "kernelcache.release.n71"), "kernelcache.release.n71");
    }
}
