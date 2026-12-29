// which jailbreak archives and builder flags go into a custom 32 bit ipsw, as the original script
// chose them. a wrong fstab archive here ends in a boot loop, so the choice is data with tests

#[derive(Debug, Clone, Copy, Default)]
pub struct Choices {
    pub stashing: bool,
    pub openssh: bool,
    pub cydia: bool,
    pub melder: bool,
    // packages of the user, archived into ipsw_debs.tar
    pub debs: bool,
    pub tethered: bool,
    // the target takes the baseband of another firmware
    pub other: bool,
}

// built for every image, next to the archives of the resources
pub const STATUS_TAR: &str = "status.tar";
pub const DEBS_TAR: &str = "ipsw_debs.tar";

// the package managers, the shell tools and what they need to run
fn packages(files: &mut Vec<String>, major: u32, choices: Choices) {
    files.push("bootstrap.tar.gz".into());
    if choices.cydia {
        files.push("cydia.tar".into());
    }
    if choices.melder && major >= 3 {
        files.push("melder.tar".into());
    }
    if choices.debs {
        files.push(DEBS_TAR.into());
    }
    if !choices.stashing {
        files.push("nostash.tar".into());
    }
}

fn openssh(files: &mut Vec<String>, choices: Choices) {
    if choices.openssh {
        files.extend(["sshdeb.tar", "openssh.tar.gz", "openssl.tar.gz"].map(String::from));
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Payloads {
    // names below resources/jailbreak, compressed ones are unpacked before the builder sees them
    pub files: Vec<String>,
    pub punchd: bool,
    // ios 7 and 8 use the daibutsu ramdisk, its files are named by the bundle and not by argument
    pub daibutsu: bool,
    // ios 3.x, 4.0 and 4.1 are built by xpwn's ipsw, newer ones by powdersn0w
    pub legacy_builder: bool,
}

fn number(version: &str, part: usize) -> u32 {
    version.split('.').nth(part).and_then(|text| text.parse().ok()).unwrap_or(0)
}

pub fn legacy_builder(version: &str) -> bool {
    matches!(number(version, 0), 2 | 3) || (number(version, 0) == 4 && number(version, 1) <= 1)
}

pub fn uses_daibutsu(product: &str, proc: u8, version: &str) -> bool {
    let everuntether = proc == 5 && number(version, 0) == 8 && number(version, 1) <= 2;
    matches!(number(version, 0), 7 | 8) && !everuntether && !product.starts_with("AppleTV")
}

pub fn jailbreak(product: &str, proc: u8, version: &str, build: &str, choices: Choices) -> Payloads {
    let (major, minor, patch) = (number(version, 0), number(version, 1), number(version, 2));
    // the 3gs takes every version through xpwn
    let legacy = legacy_builder(version) || product == "iPhone2,1";
    let punchable = major == 4 && minor == 2 && (patch == 1 || (6..=8).contains(&patch));
    let greenpois0n = format!("greenpois0n/{product}_{build}.tar");
    let mut files: Vec<String> = Vec::new();

    match (major, minor) {
        (8, 0..=2) if proc == 5 => files.push("everuntether.tar".into()),
        (9, 3) if patch >= 5 => {}
        (9, _) if !legacy => files.push("everuntether.tar".into()),
        (6, _) => files.push("aquila_6.tar".into()),
        (5, _) => files.push(format!("g1lbertJB/{product}_{build}.tar")),
        (4, 3) => files.push("aquila_4.tar".into()),
        (4, 0 | 1) | (3, 2) if legacy => files.push(greenpois0n.clone()),
        (4, 2) if patch >= 9 && !legacy => files.push("aquila_4_cdma.tar".into()),
        (4, 2) if punchable && !legacy => files.push(greenpois0n.clone()),
        _ => {}
    }
    files.push(
        match major {
            8 | 9 if !legacy => "fstab8.tar",
            7 if !legacy => "fstab7.tar",
            2..=4 => "fstab_old.tar",
            _ => "fstab_rw.tar",
        }
        .into(),
    );
    packages(&mut files, major, choices);
    let punchd = punchable && (!legacy || proc != 1);
    if legacy {
        if punchd || (version == "3.1.3" && proc != 1 && product != "iPhone2,1") {
            files.push(greenpois0n);
        }
        if matches!(major, 3..=5) {
            files.push("cydiasubstrate5.tar".into());
        }
        if major == 3 && choices.cydia {
            files.push("cydiahttpatch.tar".into());
        }
    } else if major == 9 {
        files.push("launchctl.tar".into());
    } else if major == 5 {
        files.push("cydiasubstrate5.tar".into());
    }
    openssh(&mut files, choices);
    if !legacy && major == 5 && choices.tethered {
        files.push("g1lbertJB/install.tar".into());
    }
    if !matches!(major, 2..=4) {
        files.push("LukeZGD.tar".into());
    }
    if !legacy && product == "iPhone3,3" && (major, minor) == (4, 2) && choices.other {
        files.push("bspqmishim.tar".into());
    }
    files.push(STATUS_TAR.into());
    Payloads { files, punchd, daibutsu: uses_daibutsu(product, proc, version), legacy_builder: legacy }
}

// the archives of a restore with a base ipsw, powdersn0w patches the system itself on 6, 8 and 9
pub fn powder(product: &str, version: &str, build: &str, choices: Choices) -> Vec<String> {
    let major = number(version, 0);
    let mut files: Vec<String> = Vec::new();
    match major {
        4 => files.extend(["aquila_4.tar", "fstab_old.tar", "cydiasubstrate5.tar"].map(String::from)),
        5 => files.extend([format!("g1lbertJB/{product}_{build}.tar"), "cydiasubstrate5.tar".into(), "fstab_rw.tar".into()]),
        7 => files.extend(["aquila_7.tar", "fstab7.tar"].map(String::from)),
        8 | 9 => files.push("fstab8.tar".into()),
        _ => files.push("fstab_rw.tar".into()),
    }
    packages(&mut files, major, choices);
    openssh(&mut files, choices);
    if major != 4 {
        files.push("LukeZGD.tar".into());
    }
    files.push(STATUS_TAR.into());
    files
}

// the script the daibutsu ramdisk runs on the first boot
pub fn reboot_script(product: &str, version: &str, build: &str) -> String {
    let mut script = String::from("#!/bin/bash\nmount_hfs /dev/disk0s1s1 /mnt1; mount_hfs /dev/disk0s1s2 /mnt2; nvram -c\n");
    if number(version, 0) == 7 {
        script.push_str(concat!(
            "mv /mnt1/System/Library/LaunchDaemons/com.apple.mDNSResponder.plist_ /mnt1/Library/LaunchDaemons/com.apple.mDNSResponder.plist\n",
            "mv /mnt1/Library/LaunchDaemons/com.apple.sandboxd.plist /mnt1/System/Library/LaunchDaemons/\n",
            "mv /mnt1/Library/LaunchDaemons/com.saurik.Cydia.Startup.plist /mnt1/System/Library/LaunchDaemons/\n",
            "mv /mnt1/usr/libexec/CrashHousekeeping_o /mnt1/usr/libexec/CrashHousekeeping.backup\n",
            "ln -sf /aquila /mnt1/usr/libexec/CrashHousekeeping\n",
            "/sbin/reboot_\n",
        ));
    } else {
        script.push_str(&format!("/usr/bin/haxx_overwrite --{product}_{build}\n"));
    }
    script
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Choices {
        Choices { openssh: true, cydia: true, melder: true, ..Choices::default() }
    }

    fn files(product: &str, proc: u8, version: &str) -> Vec<String> {
        jailbreak(product, proc, version, "B", all()).files
    }

    fn fstab(list: &[String]) -> Vec<&str> {
        list.iter().map(String::as_str).filter(|name| name.starts_with("fstab")).collect()
    }

    #[test]
    fn every_version_gets_exactly_its_own_fstab() {
        for (version, wanted) in [
            ("9.3.4", "fstab8.tar"),
            ("8.4.1", "fstab8.tar"),
            ("7.1.2", "fstab7.tar"),
            ("6.1.3", "fstab_rw.tar"),
            ("5.1.1", "fstab_rw.tar"),
            ("4.3.5", "fstab_old.tar"),
            ("4.1", "fstab_old.tar"),
            ("3.1.3", "fstab_old.tar"),
        ] {
            assert_eq!(fstab(&files("iPhone3,1", 4, version)), [wanted], "{version}");
        }
    }

    #[test]
    fn untethers_and_builders_follow_the_version() {
        assert_eq!(files("iPhone4,1", 5, "8.1")[0], "everuntether.tar");
        assert!(!uses_daibutsu("iPhone4,1", 5, "8.1"));
        assert!(uses_daibutsu("iPhone4,1", 5, "8.4.1"));
        assert!(uses_daibutsu("iPhone3,1", 4, "7.1.2"));
        assert!(legacy_builder("4.1") && !legacy_builder("4.2.1") && legacy_builder("3.0"));
        let punchd = |version| jailbreak("iPhone3,1", 4, version, "B", Choices::default()).punchd;
        assert!(punchd("4.2.1") && !punchd("4.2.9") && !punchd("4.3.3"));
    }

    #[test]
    fn a_base_restore_gets_one_fstab_and_its_own_untether() {
        for (version, fstab_name, untether) in [
            ("4.3.5", "fstab_old.tar", Some("aquila_4.tar")),
            ("5.1.1", "fstab_rw.tar", Some("g1lbertJB/iPhone4,1_B.tar")),
            ("6.1.3", "fstab_rw.tar", None),
            ("7.1.2", "fstab7.tar", Some("aquila_7.tar")),
            ("9.3.5", "fstab8.tar", None),
        ] {
            let list = powder("iPhone4,1", version, "B", all());
            assert_eq!(fstab(&list), [fstab_name], "{version}");
            let found = list.iter().find(|name| name.contains("aquila") || name.starts_with("g1lbertJB"));
            assert_eq!(found.map(String::as_str), untether, "{version}");
        }
    }

    #[test]
    fn the_options_choose_the_archives() {
        let has = |list: &[String], name: &str| list.iter().any(|item| item == name);
        let list = jailbreak("iPhone3,1", 4, "6.1.3", "B", Choices { stashing: true, cydia: true, ..Choices::default() }).files;
        assert!(has(&list, "cydia.tar") && !has(&list, "melder.tar"));
        assert!(!has(&list, "nostash.tar") && !has(&list, "sshdeb.tar") && !has(&list, DEBS_TAR));
        let list = powder("iPhone4,1", "6.1.3", "B", Choices { melder: true, debs: true, ..Choices::default() });
        assert!(has(&list, "melder.tar") && has(&list, DEBS_TAR) && !has(&list, "cydia.tar"));
        assert_eq!(list.last().map(String::as_str), Some(STATUS_TAR));
    }

    #[test]
    fn the_3gs_takes_the_xpwn_list() {
        let list = jailbreak("iPhone2,1", 4, "4.2.1", "8C148", all());
        assert!(list.punchd && list.legacy_builder);
        assert!(list.files.iter().any(|name| name == "greenpois0n/iPhone2,1_8C148.tar"));
        assert!(jailbreak("iPhone2,1", 4, "3.1.3", "7E18", all()).files.iter().any(|name| name == "cydiahttpatch.tar"));
    }

    #[test]
    fn the_first_boot_script_depends_on_the_version() {
        assert!(reboot_script("iPhone3,1", "7.1.2", "B").ends_with("/sbin/reboot_\n"));
        assert!(reboot_script("iPhone5,2", "8.4.1", "12H321").ends_with("--iPhone5,2_12H321\n"));
    }
}
