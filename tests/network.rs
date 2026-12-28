use rik::ipsw;
use rik::keys;
use rik::platform::Platform;

// these probes need live services or a local IPSW
#[test]
#[ignore]
fn fetches_the_current_firmware_list() {
    let platform = Platform::detect().unwrap();
    let list = ipsw::firmwares(&platform, "iPhone8,1").unwrap();
    assert!(list.iter().any(|f| f.version == "15.8.8"));
}

#[test]
#[ignore]
fn fetches_firmware_keys() {
    let platform = Platform::detect().unwrap();
    let mut paths = rik::config::Paths::discover().unwrap();
    paths.tmp = std::env::temp_dir().join(format!("rik-net-{}", std::process::id()));
    std::fs::create_dir_all(&paths.tmp).unwrap();
    let found = keys::fetch(&paths, &platform, "iPhone5,1", "10B329").unwrap();
    assert!(found.require("iBSS").is_ok());
    std::fs::remove_dir_all(&paths.tmp).unwrap();
}

#[test]
#[ignore]
fn resolves_an_old_build_url() {
    let platform = Platform::detect().unwrap();
    let paths = rik::config::Paths::discover().unwrap();
    let release = ipsw::release(&paths, &platform, "iPhone5,1", "10B329").unwrap();
    assert!(release.url.to_ascii_lowercase().contains("10b329"), "{}", release.url);
}

#[test]
#[ignore]
fn downloads_a_build_manifest_with_pzb() {
    let platform = Platform::detect().unwrap();
    let mut paths = rik::config::Paths::discover().unwrap();
    paths.tmp = std::env::temp_dir().join(format!("rik-manifest-{}", std::process::id()));
    std::fs::create_dir_all(&paths.tmp).unwrap();
    let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
    let device = rik::device::Device {
        product: "iPhone5,1".into(),
        model: "n41".into(),
        version: "6.1.3".into(),
        build: "10B329".into(),
        ..rik::device::Device::default()
    };
    let manifest = rik::shsh::manifest(&paths, &platform, &tools, &device, "6.1.3", "10B329").unwrap();
    let value = rik::plist::parse(&std::fs::read(manifest).unwrap()).unwrap();
    assert_eq!(value.get("ProductVersion").and_then(|v| v.as_str()), Some("6.1.3"));
    std::fs::remove_dir_all(&paths.tmp).unwrap();
}

#[test]
#[ignore]
fn resolves_the_latest_release() {
    let platform = Platform::detect().unwrap();
    let paths = rik::config::Paths::discover().unwrap();
    let release = ipsw::latest_release(&paths, &platform, "iPhone8,1").unwrap();
    assert_eq!(release.version, "15.8.8");
    assert!(release.url.contains("15.8.8"));
}

#[test]
#[ignore]
fn fetches_ramdisk_keys() {
    let platform = Platform::detect().unwrap();
    let mut paths = rik::config::Paths::discover().unwrap();
    paths.tmp = std::env::temp_dir().join(format!("rik-rd-{}", std::process::id()));
    std::fs::create_dir_all(&paths.tmp).unwrap();
    let keys = keys::fetch(&paths, &platform, "iPhone8,1", "16A366").unwrap();
    assert!(keys.get("iBSS2").is_some() || keys.get("iBSS").is_some());
    std::fs::remove_dir_all(&paths.tmp).unwrap();
}

// the custom image test needs the stock IPSW for the product and build below
#[test]
#[ignore]
fn builds_a_custom_ipsw_from_a_stock_one() {
    let stock = std::path::PathBuf::from(std::env::var_os("RIK_TEST_IPSW").expect("RIK_TEST_IPSW"));
    let platform = Platform::detect().unwrap();
    let scratch = std::env::temp_dir().join(format!("rik-custom-{}", std::process::id()));
    let mut paths = rik::config::Paths::discover().unwrap();
    paths.root = scratch.clone();
    paths.saved = scratch.join("saved");
    paths.tmp = scratch.join("tmp");
    paths.ensure_layout().unwrap();
    let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
    let device = rik::device::Device {
        product: "iPod4,1".into(),
        model: "n81".into(),
        ..rik::device::Device::default()
    };
    let mut target = rik::restore::Target {
        version: "6.1.6".into(),
        build: "10B500".into(),
        ipsw: Some(stock),
        ..rik::restore::Target::default()
    };
    let options = rik::options::Options { jailbreak: true, ..rik::options::Options::default() };
    let custom = rik::custom::build_for_device(&paths, &platform, &tools, &device, &mut target, &options).unwrap();
    println!("custom ipsw: {}", custom.display());
}
