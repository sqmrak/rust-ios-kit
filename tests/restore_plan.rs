use rik::device::{self, Device};
use rik::ramdisk::ssh_tar_source;
use rik::restore::{bbsep_source, has_cellular};
use rik::trollstore;

fn device(product: &str, version: &str) -> Device {
    Device { product: product.into(), version: version.into(), ..Device::default() }
}

#[test]
fn a_ten_point_x_target_takes_the_signed_ten_firmware() {
    let phone = device("iPhone6,1", "12.5.8");
    let source = bbsep_source(&phone, 10).unwrap();
    assert_eq!((source.version, source.build), ("10.3.3", "14G60"));
    let source = bbsep_source(&phone, 11).unwrap();
    assert_eq!((source.version, source.build), ("12.5.8", "16H88"));
}

#[test]
fn every_32_bit_device_with_a_baseband_names_its_file() {
    for product in ["iPhone4,1", "iPhone5,2", "iPad2,6", "iPad3,5"] {
        let source = bbsep_source(&device(product, "9.3.5"), 8).unwrap();
        let (name, sha1) = source.baseband.unwrap_or_else(|| panic!("{product} has no baseband"));
        assert!(name.ends_with(".bbfw"), "{name}");
        assert_eq!(sha1.len(), 40, "{product}");
    }
}

#[test]
fn only_cellular_devices_ask_for_a_baseband() {
    assert!(has_cellular(&device("iPhone10,3", "16.0")));
    assert!(!has_cellular(&device("iPod9,1", "15.0")));
}

#[test]
fn the_ramdisk_tar_follows_the_build() {
    let old = ssh_tar_source("18C66").unwrap();
    let new = ssh_tar_source("20H18").unwrap();
    assert_ne!(old, new);
    assert_eq!(ssh_tar_source("15E216").unwrap(), old);
    assert_eq!(ssh_tar_source("21A329").unwrap(), new);
    for refused in ["22A100", "15A372", "14G60", ""] {
        assert!(ssh_tar_source(refused).is_err(), "{refused}");
    }
}

#[test]
fn trollstore_needs_a_new_enough_processor_and_system() {
    assert!(trollstore::supported(&device("iPhone10,3", "16.6")));
    assert!(!trollstore::supported(&device("iPhone10,3", "17.1")));
    assert!(!trollstore::supported(&device("iPhone5,2", "16.0")));
}

#[test]
fn every_known_image_has_a_valid_build() {
    for major in 1..=15 {
        for minor in 1..=12 {
            for family in ["iPhone", "iPad", "iPod"] {
                let product = format!("{family}{major},{minor}");
                for (version, build) in device::use_image(&product).into_iter().chain(device::latest_image(&product)) {
                    device::validate_version(version).unwrap();
                    device::validate_build(build).unwrap();
                }
            }
        }
    }
}
