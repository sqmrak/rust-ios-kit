// what the ssh ramdisk does to jailbreak an installed 32 bit system. the order comes from the
// original script, it is written down as data so it can be checked without a device
use crate::config::Paths;
use crate::device::Device;
use crate::error::{Error, Result};
use crate::fs;
use crate::platform::Platform;
use crate::dpkg;
use crate::options::Options;
use crate::tools::Toolbox;
use crate::tweaks::Remote;
use crate::ui;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    // a command on the ramdisk
    Run(String),
    // a file from resources/jailbreak, copied to a path on the device
    Put(String, String),
    // an archive from resources/jailbreak, unpacked over the system
    Unpack(String),
    // cydia installs the packages of the user on its first start
    Debs,
    // registers the installed package managers in dpkg, older systems also lose patcyh
    Status { remove_patcyh: bool },
    // marks the system on /mnt1 as activated
    Hacktivate,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Choices {
    pub openssh: bool,
    pub stashing: bool,
    pub hacktivate: bool,
    pub cydia: bool,
    pub melder: bool,
    pub debs: bool,
}

const EXTRAS: [&str; 3] = ["sshdeb.tar", "openssh.tar.gz", "openssl.tar.gz"];

fn run(command: impl Into<String>) -> Step {
    Step::Run(command.into())
}

fn unpack(name: &str) -> Step {
    Step::Unpack(name.to_string())
}

// an archive already copied to the system partition
fn extract(name: &str) -> Step {
    run(format!("tar -xvf '/mnt1/{name}' -C /mnt1; rm '/mnt1/{name}'"))
}

fn number(version: &str, part: usize) -> u32 {
    version.split('.').nth(part).and_then(|text| text.parse().ok()).unwrap_or(0)
}

pub fn plan(device: &Device, version: &str, build: &str, installed: bool, choices: Choices) -> Result<Vec<Step>> {
    let (major, minor, patch) = (number(version, 0), number(version, 1), number(version, 2));
    let mut steps = Vec::new();
    if installed {
        // old launchd crashes without this after a second jailbreak
        if (major == 4 && minor <= 1) || (major == 3 && matches!(minor, 1 | 2)) {
            steps.push(run("mkdir -p /mnt1/private/var/db; echo '' > /mnt1/private/var/db/.launchd_use_gmalloc"));
        }
        steps.push(run("mount.sh pv"));
        if choices.openssh {
            steps.extend(EXTRAS.map(unpack));
        }
        steps.push(run("reboot_bak"));
        return Ok(steps);
    }

    let product = device.product.as_str();
    let unsupported = || Error::new(format!("iOS {version} is not supported for jailbreaking with the SSH ramdisk"));
    // ios 5 to 8 have no data ark for the 3gs 3.x kernels, those are patched in the ipsw
    let patched_kernel = product == "iPhone2,1" && major == 3 && !(minor == 2 || version == "3.1.3");
    // a5 on 8.0 to 8.2 uses everuntether, the daibutsu cache patch does not work there
    let everuntether8 = device.proc() == 5 && major == 8 && minor <= 2;
    let old = major == 3 && (minor == 2 || version == "3.1.3") || major == 4 && minor <= 1;
    let untether = match (major, minor) {
        _ if patched_kernel => None,
        (9, 3) if patch >= 5 => return Err(unsupported()),
        (9, _) => Some("everuntether.tar".to_string()),
        (8, _) if everuntether8 => Some("everuntether.tar".to_string()),
        (8, _) => Some("daibutsu/untether.tar".to_string()),
        (7, _) => Some("aquila_7.tar".to_string()),
        (6, _) => Some("aquila_6.tar".to_string()),
        (5, _) => Some(format!("g1lbertJB/{product}_{build}.tar")),
        (4, 3) => Some("aquila_4.tar".to_string()),
        (4, 2) if patch >= 9 => Some("aquila_4_cdma.tar".to_string()),
        (4, _) => Some(format!("greenpois0n/{product}_{build}.tar")),
        _ if old => Some(format!("greenpois0n/{product}_{build}.tar")),
        _ => return Err(unsupported()),
    };
    let file = untether.as_deref().and_then(|path| path.rsplit('/').next()).map(str::to_string);
    if let Some(path) = &untether {
        steps.push(Step::Put(path.clone(), "/mnt1".into()));
    }
    // the oldest untethers have to be in place before the data partition is mounted
    if let (true, Some(name)) = (old, &file) {
        steps.push(extract(name));
    }
    if major >= 9 {
        steps.push(run("/sbin/fsck_hfs -f /dev/disk0s1s2"));
    }
    steps.push(run("mount.sh pv"));
    match (major, minor) {
        (8 | 9, _) => steps.push(unpack("fstab8.tar")),
        (7, _) => steps.push(unpack("fstab7.tar")),
        (6, _) => steps.push(unpack("fstab_rw.tar")),
        (4, 2) if patch <= 1 || (6..=8).contains(&patch) => {
            steps.push(run("[[ ! -e /mnt1/sbin/punchd ]] && mv /mnt1/sbin/launchd /mnt1/sbin/punchd"));
        }
        _ => {}
    }
    if matches!(major, 3 | 4) {
        // these two keep the data partition one slice earlier
        let fstab = if device.proc() == 1 || product == "iPod2,1" { "fstab_old" } else { "fstab_new" };
        steps.push(Step::Put(fstab.into(), "/mnt1/private/etc/fstab".into()));
    }
    let daibutsu = major == 8 && !everuntether8;
    if let Some(name) = &file {
        if !old && !daibutsu {
            steps.push(extract(name));
        }
    }
    // the 3gs on 4.3 has too little room for the current bootstrap
    let small_bootstrap = product == "iPhone2,1" && major == 4 && minor == 3;
    if small_bootstrap {
        steps.push(unpack("freeze5.tar.gz"));
    } else {
        steps.push(unpack("bootstrap.tar.gz"));
        if choices.cydia {
            steps.push(unpack("cydia.tar"));
        }
        if choices.melder {
            steps.push(unpack("melder.tar"));
        }
        if !choices.stashing {
            steps.push(unpack("nostash.tar"));
        }
    }
    if choices.openssh {
        steps.extend(EXTRAS.map(unpack));
    }
    if matches!(major, 3..=5) {
        steps.push(unpack("cydiasubstrate5.tar"));
    }
    if major == 9 {
        steps.push(unpack("launchctl.tar"));
    }
    if major == 3 && choices.cydia {
        steps.push(unpack("cydiahttpatch.tar"));
    }
    if !matches!(major, 3 | 4) {
        steps.push(unpack("LukeZGD.tar"));
    }
    if choices.debs {
        steps.push(Step::Debs);
    }
    // the small bootstrap brings its own database, patcyh is only needed from 8.3
    if !small_bootstrap {
        steps.push(Step::Status { remove_patcyh: !(major == 9 || (major == 8 && minor >= 3)) });
    }
    // after the bootstrap and before the step that reboots
    if choices.hacktivate {
        steps.push(Step::Hacktivate);
    }
    if major == 7 || daibutsu {
        steps.push(Step::Put("daibutsu/move.sh".into(), "/mnt1".into()));
        steps.push(run(format!("bash /mnt1/move.sh {version}; rm /mnt1/move.sh")));
    }
    if daibutsu {
        steps.push(extract("untether.tar"));
        steps.push(run(format!("/usr/bin/haxx_overwrite --{product}_{build}")));
    } else {
        steps.push(run("reboot_bak"));
    }
    Ok(steps)
}

const FREEZE5_URL: &str = "https://github.com/LukeZGD/Legacy-iOS-Kit-Keys/releases/download/a/freeze5.tar.gz";
const FREEZE5_SHA1: &str = "15c92613d4f7e6bbabd9bd3521db8e4baf032265";

fn source(paths: &Paths, name: &str) -> std::path::PathBuf {
    if name == "freeze5.tar.gz" {
        paths.saved.join(name)
    } else {
        paths.resource("jailbreak").join(name)
    }
}

pub fn execute(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    remote: &Remote<'_>,
    steps: &[Step],
    managers: dpkg::Managers,
    debs: Option<&Path>,
) -> Result<()> {
    // every input is checked and built before the first change on the device
    let work = paths.tmp.join("jailbreak");
    fs::create_dir(&work)?;
    let status = work.join("status.tar");
    let packages = work.join("ipsw_debs.tar");
    for step in steps {
        match step {
            Step::Unpack(name) if name == "freeze5.tar.gz" => {
                let file = source(paths, name);
                crate::ipsw::download(paths, platform, FREEZE5_URL, &file)?;
                fs::verify_sha1(&file, FREEZE5_SHA1)?;
            }
            Step::Put(name, _) | Step::Unpack(name) => fs::ensure_file(&source(paths, name))?,
            Step::Status { remove_patcyh } => {
                let resources = paths.resource("jailbreak");
                let managers = dpkg::Managers { remove_patcyh: *remove_patcyh, ..managers };
                dpkg::status_tar(&resources, &resources.join("bootstrap.tar.gz"), &status, managers)?;
            }
            Step::Debs => {
                let folder = debs.ok_or_else(|| Error::new("no folder with packages was selected"))?;
                dpkg::debs_tar(folder, &packages)?;
            }
            Step::Hacktivate | Step::Run(_) => {}
        }
    }
    for step in steps {
        crate::restore::stop_requested()?;
        match step {
            // the connection drops while the device reboots
            Step::Run(command) if command == "reboot_bak" => {
                if let Err(error) = remote.run(command) {
                    ui::warn(&format!("reboot: {}", error.message));
                }
            }
            Step::Run(command) => {
                ui::print(&remote.run(command)?);
            }
            Step::Put(name, dest) => {
                ui::log(&format!("Sending {name}"));
                remote.put(&source(paths, name), dest)?;
            }
            Step::Unpack(name) => {
                ui::log(&format!("Extracting {name}"));
                remote.unpack(&source(paths, name), name.ends_with(".gz"))?;
            }
            Step::Debs => {
                ui::log("Sending the additional packages");
                remote.unpack(&packages, false)?;
            }
            Step::Status { remove_patcyh } => {
                if *remove_patcyh {
                    ui::log("Removing patcyh");
                    remote.run("cd /mnt1; rm -f Library/MobileSubstrate/DynamicLibraries/patcyh* private/var/lib/dpkg/info/com.saurik.patcyh* usr/lib/libpatcyh.dylib")?;
                }
                remote.unpack(&status, false)?;
            }
            Step::Hacktivate => crate::tweaks::apply_hacktivation(paths, tools, device, remote, "/mnt1")?,
        }
    }
    Ok(())
}

pub fn jailbreak(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    options: &Options,
) -> Result<()> {
    let folder = options.debs_folder();
    let debs = folder.as_deref();
    if let Some(folder) = debs {
        dpkg::deb_files(folder)?;
    }
    let remote = Remote::open(paths, tools, "alpine".to_string())?;
    let (version, build) = crate::tweaks::installed_version(&remote, device)?;
    ui::log(&format!("The device is on iOS {version} ({build})"));
    if device.product.starts_with("AppleTV") {
        return crate::atv::jailbreak(paths, platform, &remote, &version, &build);
    }
    let installed = remote.has("/mnt1/bin/bash")?;
    if installed {
        ui::warn("The device is already jailbroken, only OpenSSH is installed");
    }
    let mounted = Device { version: version.clone(), build: build.clone(), ..device.clone() };
    let hacktivate = !installed
        && crate::tweaks::hacktivation_supported(&mounted)
        && (options.hacktivate || ui::confirm("Hacktivate the device as well?", false)?);
    // a system without a package manager could not install anything later
    let neither = !options.cydia && !options.melder;
    let choices = Choices {
        openssh: options.openssh,
        stashing: options.stashing,
        hacktivate,
        cydia: options.cydia || neither,
        melder: options.melder || neither,
        debs: debs.is_some(),
    };
    let steps = plan(&mounted, &version, &build, installed, choices)?;
    let managers = dpkg::Managers { cydia: choices.cydia, melder: choices.melder, remove_patcyh: false };
    execute(paths, platform, tools, &mounted, &remote, &steps, managers, debs)?;
    ui::log("Done. The device should reboot now");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(product: &str, version: &str) -> Vec<Step> {
        let device = Device { product: product.into(), ..Device::default() };
        plan(&device, version, "BUILD", false, Choices { openssh: true, cydia: true, ..Choices::default() }).unwrap()
    }

    fn at(steps: &[Step], wanted: &Step) -> usize {
        steps.iter().position(|step| step == wanted).unwrap_or_else(|| panic!("{wanted:?} is missing from {steps:?}"))
    }

    // copying an fstab archive over /etc/fstab leaves a device that cannot mount its disks
    #[test]
    fn fstab_archives_are_unpacked_and_never_copied_over_the_file() {
        for (product, version) in [("iPhone4,1", "9.3.4"), ("iPhone4,1", "8.4.1"), ("iPhone3,1", "7.1.2"), ("iPhone2,1", "6.1.6"), ("iPhone2,1", "4.1")] {
            for step in steps(product, version) {
                if let Step::Put(name, dest) = step {
                    assert!(!name.ends_with(".tar") || dest == "/mnt1", "{version}: {name} -> {dest}");
                }
            }
        }
    }

    #[test]
    fn the_oldest_untethers_go_in_before_the_data_partition() {
        let old = steps("iPhone2,1", "4.1");
        assert!(at(&old, &extract("iPhone2,1_BUILD.tar")) < at(&old, &run("mount.sh pv")));
        let newer = steps("iPhone4,1", "6.1.3");
        assert!(at(&newer, &extract("aquila_6.tar")) > at(&newer, &run("mount.sh pv")));
    }

    #[test]
    fn daibutsu_moves_files_then_overwrites_the_cache() {
        let ios8 = steps("iPhone5,2", "8.4.1");
        assert!(at(&ios8, &run("bash /mnt1/move.sh 8.4.1; rm /mnt1/move.sh")) < at(&ios8, &extract("untether.tar")));
        assert_eq!(ios8.last(), Some(&run("/usr/bin/haxx_overwrite --iPhone5,2_BUILD")));
        // a5 on 8.1 takes everuntether instead
        let a5 = steps("iPhone4,1", "8.1");
        assert!(a5.contains(&extract("everuntether.tar")));
        assert_eq!(a5.last(), Some(&run("reboot_bak")));
    }

    #[test]
    fn hacktivation_happens_before_the_reboot() {
        for version in ["6.1.3", "7.1.2"] {
            let device = Device { product: "iPhone3,1".into(), ..Device::default() };
            let choices = Choices { hacktivate: true, ..Choices::default() };
            let list = plan(&device, version, "B", false, choices).unwrap();
            assert!(at(&list, &Step::Hacktivate) < list.len() - 1, "{version}");
        }
    }

    #[test]
    fn the_package_managers_and_their_database_follow_the_choices() {
        let list = steps("iPhone3,1", "6.1.3");
        assert!(at(&list, &unpack("bootstrap.tar.gz")) < at(&list, &unpack("cydia.tar")));
        assert!(!list.contains(&unpack("melder.tar")));
        assert!(list.contains(&Step::Status { remove_patcyh: true }));
        assert!(steps("iPhone4,1", "8.4.1").contains(&Step::Status { remove_patcyh: false }));
        // the small bootstrap of the 3gs on 4.3 stays as it is
        assert!(!steps("iPhone2,1", "4.3.3").iter().any(|step| matches!(step, Step::Status { .. })));
    }

    #[test]
    fn unsupported_versions_are_refused_and_an_old_jailbreak_is_left_alone() {
        let device = Device { product: "iPhone5,2".into(), ..Device::default() };
        for version in ["9.3.5", "10.3.3", "2.0"] {
            assert!(plan(&device, version, "B", false, Choices::default()).is_err(), "{version}");
        }
        let again = plan(&device, "8.4.1", "B", true, Choices { openssh: true, cydia: true, ..Choices::default() }).unwrap();
        assert!(!again.iter().any(|step| matches!(step, Step::Put(..))));
        assert_eq!(again.last(), Some(&run("reboot_bak")));
    }
}
