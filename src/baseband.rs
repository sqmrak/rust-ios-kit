// a restore with a newer baseband needs its digests in the build manifest. the values are
// the ones ipsw_bbreplace of the original script writes, per modem family
use crate::error::{Error, Result};
use crate::plist::{self, Value};

pub struct Family {
    pub products: &'static [&'static str],
    // manifest keys holding the two bootloader versions
    pub version_keys: [&'static str; 2],
    pub versions: [i64; 2],
    pub digests: &'static [(&'static str, &'static str)],
}

pub const FAMILIES: &[Family] = &[
    Family {
        products: &["iPhone4,1"],
        version_keys: ["eDBL-Version", "RestoreDBL-Version"],
        versions: [-1577031936, -1575983360],
        digests: &[
            ("RestoreDBL-PartialDigest", "XAAAAADHAQCqerR8d+PvcfusucizfQ4ECBI0TA=="),
            ("AMSS-HashTableDigest", "Q1TLjk+/PjayCzSJJo68FTtdhyE="),
            ("OSBL-DownloadDigest", "KkJI7ufv5tfNoqHcrU7gqoycmXA="),
            ("eDBL-PartialDigest", "eAAAAADIAQDxcjzF1q5t+nvLBbvewn/arYVkLw=="),
            ("AMSS-DownloadDigest", "3CHVk7EmtGjL14ApDND81cqFqhM="),
        ],
    },
    Family {
        products: &["iPhone5,1", "iPhone5,2", "iPad2,6", "iPad2,7", "iPad3,5", "iPad3,6"],
        version_keys: ["RestoreSBL1-Version", "SBL1-Version"],
        versions: [-1559114512, -1560163088],
        digests: &[
            ("APPS-DownloadDigest", "2bmJ7Vd+WAmogV+hjq1a86UlBvA="),
            ("APPS-HashTableDigest", "oNmIZf39zd94CPiiKOpKvhGJbyg="),
            ("DSP1-DownloadDigest", "dFi5J+pSSqOfz31fIvmah2GJO+E="),
            ("DSP1-HashTableDigest", "HXUnmGmwIHbVLxkT1rHLm5V6iDM="),
            ("DSP2-DownloadDigest", "oA5eQ8OurrWrFpkUOhD/3sGR3y8="),
            ("DSP2-HashTableDigest", "L7v8ulq1z1Pr7STR47RsNbxmjf0="),
            ("DSP3-DownloadDigest", "MZ1ERfoeFcbe79pFAl/hbWUSYKc="),
            ("DSP3-HashTableDigest", "sKmLhQcjfaOliydm+iwxucr9DGw="),
            ("RPM-DownloadDigest", "oiW/8qZhN0r9OaLdUHCT+MMGknY="),
            ("RestoreSBL1-PartialDigest", "fAAAAEAQAgAH58t5X9KETIPrycULi8dg7b2rSw=="),
            ("SBL1-PartialDigest", "ZAAAAIC9AQAfgUcPMN/lMt+U8s6bxipdy6td6w=="),
            ("SBL2-DownloadDigest", "kHLoJsT9APu4Xwu/aRjNK10Hx84="),
        ],
    },
    Family {
        products: &["iPhone5,3", "iPhone5,4"],
        version_keys: ["RestoreSBL1-Version", "SBL1-Version"],
        versions: [-1542379296, -1543427872],
        digests: &[
            ("APPS-DownloadDigest", "TSVi7eYY4FiAzXynDVik6TY2S1c="),
            ("APPS-HashTableDigest", "xd/JBOTxYJWmLkTWqLWl8GeINgU="),
            ("DSP1-DownloadDigest", "RigCEz69gUymh2UdyJdwZVx74Ic="),
            ("DSP1-HashTableDigest", "a3XhREtzynTWtyQGqi/RXorXSVE="),
            ("DSP2-DownloadDigest", "3JTgHWvC+XZYWa5U5MPvle+imj4="),
            ("DSP2-HashTableDigest", "Hvppb92/1o/cWQbl8ftoiW5jOLg="),
            ("DSP3-DownloadDigest", "R60ZfsOqZX+Pd/UnEaEhWfNvVlY="),
            ("DSP3-HashTableDigest", "DFQWkktFWNh90G2hOfwO14oEbrI="),
            ("RPM-DownloadDigest", "Rsn+u2mOpYEmdrw98yA8EDT5LiE="),
            ("RestoreSBL1-PartialDigest", "cAAAAIC9AQBLeCHzsjHo8Q7+IzELZTV/ri/Vow=="),
            ("SBL1-PartialDigest", "eAAAAEBsAQB9b44LqXjR3izAYl5gB4j3Iqegkg=="),
            ("SBL2-DownloadDigest", "iog3IVe+8VqgQzP2QspgFRUNwn8="),
        ],
    },
];

pub const UNIQUE_BUILD_IDS: &[(&str, &str)] = &[
    ("iPhone4,1", "d9Xbp0xyiFOxDvUcKMsoNjIvhwQ="),
    ("iPhone5,1", "IcrFKRzWDvccKDfkfMNPOPYHEV0="),
    ("iPhone5,2", "lnU0rtBUK6gCyXhEtHuwbEz/IKY="),
    ("iPhone5,3", "dwrol4czV3ijtNHh3w1lWIdsNdA="),
    ("iPhone5,4", "Z4ST0TczwAhpfluQFQNBg7Y3BVE="),
    ("iPad2,6", "L73HfN42pH7qAzlWmsEuIZZg2oE="),
    ("iPad2,7", "z/vJsvnUovZ+RGyXKSFB6DOjt1k="),
    ("iPad3,5", "849RPGQ9kNXGMztIQBhVoU/l5lM="),
    ("iPad3,6", "cO+N+Eo8ynFf+0rnsIWIQHTo6rg="),
];

// the modem firmware a 32 bit device gets on restore, with its sha1
pub fn firmware(product: &str) -> Option<(&'static str, &'static str)> {
    match product {
        "iPhone4,1" => Some(("Trek-6.7.00.Release.bbfw", "22a35425a3cdf8fa1458b5116cfb199448eecf49")),
        "iPad2,6" | "iPad2,7" => Some(("Mav5-11.80.00.Release.bbfw", "aa52cf75b82fc686f94772e216008345b6a2a750")),
        "iPhone5,1" | "iPhone5,2" | "iPad3,5" | "iPad3,6" => {
            Some(("Mav5-11.80.00.Release.bbfw", "8951cf09f16029c5c0533e951eb4c06609d0ba7f"))
        }
        "iPhone5,3" | "iPhone5,4" => Some(("Mav7Mav8-7.60.00.Release.bbfw", "f397724367f6bed459cf8f3d523553c13e8ae12c")),
        _ => None,
    }
}

pub fn family(product: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|family| family.products.contains(&product))
}

// like the sed of the original, the old version numbers and path are replaced wherever
// they appear, the digests only in the identity used for the restore
pub fn rewrite_manifest(manifest: &mut Value, identity: usize, product: &str) -> Result<()> {
    let family = family(product).ok_or_else(|| Error::new(format!("no baseband data for {product}")))?;
    let (file, _) = firmware(product).ok_or_else(|| Error::new(format!("no baseband firmware for {product}")))?;
    let unique = UNIQUE_BUILD_IDS
        .iter()
        .find(|(name, _)| *name == product)
        .ok_or_else(|| Error::new(format!("no baseband build id for {product}")))?
        .1;
    let base = format!("BuildIdentities.{identity}.Manifest.BasebandFirmware");
    let read = |key: &str| manifest.path(&format!("{base}.{key}")).cloned();
    let missing = || Error::new("the build manifest has no baseband entry");
    let old = [
        read(family.version_keys[0]).ok_or_else(missing)?,
        read(family.version_keys[1]).ok_or_else(missing)?,
        read("Info.Path").ok_or_else(missing)?,
    ];
    let new = [
        Value::Integer(family.versions[0]),
        Value::Integer(family.versions[1]),
        Value::String(format!("Firmware/{file}")),
    ];
    replace_all(manifest, &old, &new);

    let target = manifest
        .path_mut(&format!("BuildIdentities.{identity}"))
        .ok_or_else(missing)?;
    target.dict_set("UniqueBuildID", Value::Data(plist::base64_decode(unique)?));
    let entry = target.path_mut("Manifest.BasebandFirmware").ok_or_else(missing)?;
    for (key, value) in family.digests {
        entry.dict_set(key, Value::Data(plist::base64_decode(value)?));
    }
    Ok(())
}

fn replace_all(value: &mut Value, old: &[Value], new: &[Value]) {
    if let Some(at) = old.iter().position(|item| item == value) {
        *value = new[at].clone();
        return;
    }
    match value {
        Value::Dict(entries) => entries.iter_mut().for_each(|(_, child)| replace_all(child, old, new)),
        Value::Array(items) => items.iter_mut().for_each(|child| replace_all(child, old, new)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_device_with_new_firmware_has_digests() {
        for (product, _) in UNIQUE_BUILD_IDS {
            assert!(firmware(product).is_some() && family(product).is_some(), "{product}");
        }
        for family in FAMILIES {
            for (name, value) in family.digests {
                assert!(plist::base64_decode(value).is_ok(), "{name}");
            }
        }
    }

    #[test]
    fn rewrites_the_versions_path_and_digests() {
        let xml = b"<dict><key>BuildIdentities</key><array><dict><key>UniqueBuildID</key><data>AAAA</data><key>Manifest</key><dict><key>BasebandFirmware</key><dict><key>eDBL-Version</key><integer>1</integer><key>RestoreDBL-Version</key><integer>2</integer><key>Info</key><dict><key>Path</key><string>Firmware/Trek-5.bbfw</string></dict></dict></dict></dict></array></dict>";
        let mut manifest = plist::parse(xml).unwrap();
        rewrite_manifest(&mut manifest, 0, "iPhone4,1").unwrap();
        let entry = manifest.path("BuildIdentities.0.Manifest.BasebandFirmware").unwrap();
        assert_eq!(entry.get("eDBL-Version"), Some(&Value::Integer(-1577031936)));
        assert_eq!(entry.path("Info.Path").and_then(Value::as_str), Some("Firmware/Trek-6.7.00.Release.bbfw"));
        assert!(matches!(entry.get("AMSS-DownloadDigest"), Some(Value::Data(_))));
    }
}
