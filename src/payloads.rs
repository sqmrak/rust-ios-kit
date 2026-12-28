// which jailbreak archives and builder flags go into a custom 32 bit ipsw, as the original script
// chose them. a wrong fstab archive here ends in a boot loop, so the choice is data with tests

#[derive(Debug, Clone, Copy, Default)]
pub struct Choices {
    pub stashing: bool,
    pub openssh: bool,
    pub tethered: bool,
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
    let legacy = legacy_builder(version);
    let punchable = major == 4 && minor == 2 && (patch == 1 || (6..=8).contains(&patch));
    let greenpois0n = format!("greenpois0n/{product}_{build}.tar");
    let mut files: Vec<String> = Vec::new();
    let mut add = |name: &str| files.push(name.to_string());

    match (major, minor) {
        (8, 0..=2) if proc == 5 => add("everuntether.tar"),
        (9, 3) if patch >= 5 => {}
        (9, _) if !legacy => add("everuntether.tar"),
        (6, _) => add("aquila_6.tar"),
        (5, _) => add(&format!("g1lbertJB/{product}_{build}.tar")),
        (4, 3) => add("aquila_4.tar"),
        (4, 0 | 1) | (3, 2) if legacy => add(&greenpois0n),
        (4, 2) if patch >= 9 => add("aquila_4_cdma.tar"),
        (4, 2) if punchable && !legacy => add(&greenpois0n),
        _ => {}
    }
    match major {
        8 | 9 if !legacy => add("fstab8.tar"),
        7 if !legacy => add("fstab7.tar"),
        4 => add("fstab_old.tar"),
        2 | 3 => add("fstab_old.tar"),
        _ => add("fstab_rw.tar"),
    }
    add("freeze.tar.gz");
    if major >= 3 {
        add("melder.tar");
    }
    if !choices.stashing {
        add("nostash.tar");
    }
    let mut punchd = !legacy && punchable;
    if legacy {
        if punchable && proc != 1 {
            punchd = true;
            add(&greenpois0n);
        } else if version == "3.1.3" && proc != 1 && product != "iPhone2,1" {
            add(&greenpois0n);
        }
    }
    if matches!(major, 3..=5) {
        add("cydiasubstrate5.tar");
    }
    if !legacy && major == 9 {
        add("launchctl.tar");
    }
    if choices.openssh {
        for name in ["sshdeb.tar", "openssh.tar.gz", "openssl.tar.gz"] {
            add(name);
        }
    }
    if !legacy && major == 5 && choices.tethered {
        add("g1lbertJB/install.tar");
    }
    if !matches!(major, 2..=4) {
        add("LukeZGD.tar");
    }
    if legacy && product == "iPhone3,3" && major == 4 {
        add("bspqmishim.tar");
    }
    Payloads { files, punchd, daibutsu: uses_daibutsu(product, proc, version), legacy_builder: legacy }
}

// the archives of a restore with a base ipsw, powdersn0w patches the system itself on 6, 8 and 9
pub fn powder(product: &str, version: &str, build: &str, stashing: bool) -> Vec<String> {
    let major = number(version, 0);
    let ios4 = major == 4;
    let mut files: Vec<String> = Vec::new();
    let mut add = |name: &str| files.push(name.to_string());
    if ios4 {
        add("aquila_4.tar");
        add("fstab_old.tar");
        add("cydiasubstrate5.tar");
    } else if major == 7 {
        add("aquila_7.tar");
    } else if major == 5 {
        add(&format!("g1lbertJB/{product}_{build}.tar"));
        add("cydiasubstrate5.tar");
    }
    add("freeze.tar.gz");
    add("melder.tar");
    match major {
        4 => {}
        8 | 9 => add("fstab8.tar"),
        7 => add("fstab7.tar"),
        _ => add("fstab_rw.tar"),
    }
    if !stashing {
        add("nostash.tar");
    }
    for name in ["sshdeb.tar", "openssh.tar.gz", "openssl.tar.gz"] {
        add(name);
    }
    if !ios4 {
        add("LukeZGD.tar");
    }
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

    fn files(product: &str, proc: u8, version: &str) -> Vec<String> {
        jailbreak(product, proc, version, "B", Choices { openssh: true, ..Choices::default() }).files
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
            let list = powder("iPhone4,1", version, "B", false);
            assert_eq!(fstab(&list), [fstab_name], "{version}");
            let found = list.iter().find(|name| name.contains("aquila") || name.starts_with("g1lbertJB"));
            assert_eq!(found.map(String::as_str), untether, "{version}");
        }
    }

    #[test]
    fn stashing_and_openssh_are_choices() {
        let list = jailbreak("iPhone3,1", 4, "6.1.3", "B", Choices { stashing: true, ..Choices::default() }).files;
        assert!(!list.iter().any(|name| name == "nostash.tar" || name == "sshdeb.tar"));
    }

    #[test]
    fn the_first_boot_script_depends_on_the_version() {
        assert!(reboot_script("iPhone3,1", "7.1.2", "B").ends_with("/sbin/reboot_\n"));
        assert!(reboot_script("iPhone5,2", "8.4.1", "12H321").ends_with("--iPhone5,2_12H321\n"));
    }
}
