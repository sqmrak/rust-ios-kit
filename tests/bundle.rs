// the fixtures are what ipsw_prepare_bundle of the original script printed for the same
// inputs, with the tools that read an ipsw stubbed out. firmware keys are its own json
use rik::bundle::{self, Input, Role};
use rik::{keys, plist};
use std::path::Path;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bundle").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn patches(product: &str, version: &str, build: &str) -> Option<Vec<String>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("resources/firmware/FirmwareBundles/Down_{product}_{version}_{build}.bundle"));
    let entries = std::fs::read_dir(dir).ok()?;
    Some(entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect())
}

struct Case {
    name: &'static str,
    role: Role,
    keys: &'static str,
    version: &'static str,
    build: &'static str,
    target_version: &'static str,
    target_build: &'static str,
    jailbreak: bool,
    hacktivate: bool,
    powdersn0w: bool,
}

const NONE: Case = Case {
    name: "",
    role: Role::Plain,
    keys: "",
    version: "",
    build: "",
    target_version: "",
    target_build: "",
    jailbreak: false,
    hacktivate: false,
    powdersn0w: false,
};

fn check(case: Case) {
    let product = "iPhone3,1";
    let keys = keys::parse(&fixture(case.keys), product, case.build).unwrap();
    let list = patches(product, case.version, case.build);
    let base = case.role == Role::Base;
    let bundle = bundle::generate(&Input {
        role: case.role,
        product,
        model: "n90",
        proc: 4,
        version: case.version,
        build: case.build,
        target_version: case.target_version,
        target_build: case.target_build,
        base_build: "11D257",
        latest_version: "7.1.2",
        ipsw_name: if base { "base.ipsw" } else { "target.ipsw" },
        keys: &keys,
        manifest: None,
        // the 4.3.5 keys have no ramdisk entry and the stubbed run had no Restore.plist either
        ramdisk: if case.version == "4.3.5" { "" } else { "ramdisk.dmg" },
        rootfs: "rootfs.dmg",
        root_size: 1000,
        sha1: if base { "bbbb" } else { "aaaa" },
        jailbreak: case.jailbreak,
        hacktivate: case.hacktivate,
        hacktivate_data: false,
        powdersn0w: case.powdersn0w,
        beta: false,
        other: false,
        old_bootrom: false,
        drav6: false,
        patches: list.as_deref(),
    })
    .unwrap();
    let expected = plist::parse(&fixture(&format!("{}.plist", case.name))).unwrap();
    assert_eq!(sorted(&bundle.info), sorted(&expected), "{}", case.name);
}

// the builders look entries up by name, order carries no meaning
fn sorted(value: &plist::Value) -> plist::Value {
    match value {
        plist::Value::Dict(entries) => {
            let mut entries: Vec<_> = entries.iter().map(|(key, value)| (key.clone(), sorted(value))).collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            plist::Value::Dict(entries)
        }
        other => other.clone(),
    }
}

#[test]
fn a_jailbroken_downgrade_without_a_base() {
    check(Case { name: "plain", keys: "k613.json", version: "6.1.3", build: "10B329", target_version: "6.1.3", target_build: "10B329", jailbreak: true, ..NONE });
}

#[test]
fn the_daibutsu_ramdisk() {
    check(Case { name: "daibutsu", role: Role::Daibutsu, keys: "k712.json", version: "7.1.2", build: "11D257", target_version: "7.1.2", target_build: "11D257", jailbreak: true, ..NONE });
}

#[test]
fn ios_4_1_with_patches_and_hacktivation() {
    check(Case { name: "old", role: Role::Old, keys: "k41.json", version: "4.1", build: "8B117", target_version: "4.1", target_build: "8B117", jailbreak: true, hacktivate: true, ..NONE });
}

#[test]
fn both_halves_of_a_powdersn0w_restore() {
    check(Case { name: "target", role: Role::Target, keys: "k613.json", version: "6.1.3", build: "10B329", target_version: "6.1.3", target_build: "10B329", jailbreak: true, powdersn0w: true, ..NONE });
    check(Case { name: "base", role: Role::Base, keys: "k712.json", version: "7.1.2", build: "11D257", target_version: "6.1.3", target_build: "10B329", jailbreak: true, powdersn0w: true, ..NONE });
}

#[test]
fn a_powdersn0w_target_on_ios_4() {
    check(Case { name: "target4", role: Role::Target, keys: "k435.json", version: "4.3.5", build: "8L1", target_version: "4.3.5", target_build: "8L1", powdersn0w: true, ..NONE });
}

#[test]
fn the_config_matches() {
    for (name, role, version, jailbreak) in [
        ("plain", Role::Plain, "6.1.3", true),
        ("target", Role::Target, "6.1.3", true),
        ("target4", Role::Target, "4.3.5", false),
        ("old", Role::Old, "4.1", true),
    ] {
        let expected = plist::parse(&fixture(&format!("{name}.config.plist"))).unwrap();
        let built = bundle::config(role, version, jailbreak, false, None, false).unwrap();
        assert_eq!(sorted(&built), sorted(&expected), "{name}");
    }
}
