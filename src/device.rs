use crate::device_db;
use crate::error::{Error, Result};
use std::fmt;

pub const PROC_32BIT: u8 = 6;
pub const PROC_CHECKM8: u8 = 11;
pub const PROC_UNSUPPORTED: u8 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    None,
    Normal,
    Recovery,
    Dfu,
    Wtf,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::None => "none",
            Mode::Normal => "Normal",
            Mode::Recovery => "Recovery",
            Mode::Dfu => "DFU",
            Mode::Wtf => "WTF",
        }
    }

    pub fn from_irecovery(text: &str) -> Option<Self> {
        match text.trim() {
            "Normal" => Some(Mode::Normal),
            "Recovery" => Some(Mode::Recovery),
            "DFU" => Some(Mode::Dfu),
            "WTF" => Some(Mode::Wtf),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Device {
    pub product: String,
    pub name: String,
    pub model: String,
    pub mode: Mode,
    pub ecid: Option<u64>,
    pub version: String,
    pub build: String,
    pub udid: String,
    pub serial: String,
    pub pwnd: String,
    pub srtg: String,
    pub protocol: String,
    pub new_brandrom: Option<u8>,
    pub unactivated: bool,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            product: String::new(),
            name: String::new(),
            model: String::new(),
            mode: Mode::None,
            ecid: None,
            version: "Unknown".to_string(),
            build: String::new(),
            udid: String::new(),
            serial: String::new(),
            pwnd: String::new(),
            srtg: String::new(),
            protocol: String::new(),
            new_brandrom: None,
            unactivated: false,
        }
    }
}

impl Device {
    pub fn proc(&self) -> u8 {
        proc_for(&self.product)
    }

    pub fn display(&self) -> String {
        format!("{} ({} - {})", self.name, self.product, self.model)
    }

    pub fn version_major(&self) -> u32 {
        version_major(&self.version)
    }

    pub fn version_minor(&self) -> u32 {
        self.version.split('.').nth(1).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    pub fn is_32bit(&self) -> bool {
        self.proc() <= PROC_32BIT
    }

    pub fn is_checkm8(&self) -> bool {
        self.proc() <= PROC_CHECKM8 && self.proc() >= 4
    }

    pub fn use_image(&self) -> Option<(&'static str, &'static str)> {
        use_image(&self.product)
    }

    pub fn latest_image(&self) -> Option<(&'static str, &'static str)> {
        latest_image(&self.product).or_else(|| self.use_image())
    }

    pub fn has_baseband(&self) -> bool {
        baseband_for(&self.product).is_some()
    }

    pub fn can_powder(&self) -> bool {
        can_powder(&self.product)
    }

    pub fn can_drav6(&self) -> bool {
        can_drav6(&self.product)
    }

    pub fn is_9900_candidate(&self) -> bool {
        matches!(self.product.as_str(), "iPhone4,1" | "iPhone5,2" | "iPad2,7" | "iPad3,2" | "iPad3,6")
    }

    pub fn can_hacktivate(&self) -> bool {
        matches!(
            self.product.as_str(),
            "iPhone1,1" | "iPhone1,2" | "iPhone2,1" | "iPhone3,1" | "iPhone3,2"
        )
    }

    pub fn checkm8_ipad(&self) -> bool {
        self.product.starts_with("iPad6,") || self.product.starts_with("iPad7,")
    }

    pub fn usbliter8(&self) -> bool {
        let proc = self.proc();
        if proc != 12 && proc != 13 {
            return false;
        }
        !(self.product.starts_with("iPad8,")
            || matches!(self.product.as_str(), "iPad11,6" | "iPad11,7")
            || self.product.starts_with("iPad12,"))
    }

    pub fn supports_unsupported_notice(&self) -> bool {
        self.proc() >= PROC_UNSUPPORTED && !self.product.starts_with("AppleTV2,") && !self.product.starts_with("AppleTV3,")
    }
}

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display())
    }
}

pub fn validate_product(product: &str) -> Result<()> {
    let family = ["iPhone", "iPad", "iPod", "AppleTV"]
        .iter()
        .find(|prefix| product.starts_with(*prefix));
    let shape = family
        .map(|prefix| &product[prefix.len()..])
        .map(|rest| {
            let mut parts = rest.split(',');
            let a = parts.next().unwrap_or("");
            let b = parts.next().unwrap_or("");
            parts.next().is_none()
                && !a.is_empty()
                && !b.is_empty()
                && a.chars().all(|c| c.is_ascii_digit())
                && b.chars().all(|c| c.is_ascii_digit())
        })
        .unwrap_or(false);
    if shape {
        Ok(())
    } else {
        Err(Error::new(format!("unrecognized device type {}", product))
            .hint("* Enter a product type such as iPhone8,1, iPad4,4 or iPod5,1"))
    }
}

pub fn validate_build(build: &str) -> Result<String> {
    let text = build.trim();
    let valid = !text.is_empty()
        && text.len() <= 20
        && text.chars().all(|c| c.is_ascii_alphanumeric())
        && text.chars().any(|c| c.is_ascii_digit());
    if valid {
        Ok(text.to_string())
    } else {
        Err(Error::new(format!("invalid build id {}", build)))
    }
}

pub fn validate_version(version: &str) -> Result<String> {
    let text = version.trim();
    let valid = !text.is_empty()
        && text.len() <= 24
        && text.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !text.starts_with('.')
        && !text.ends_with('.')
        && !text.contains("..");
    if valid {
        Ok(text.to_string())
    } else {
        Err(Error::new(format!("invalid iOS version {}", version)))
    }
}

pub fn name_for(product: &str) -> String {
    device_db::product_name(product).map(str::to_string).unwrap_or_default()
}

pub fn proc_for(product: &str) -> u8 {
    match product {
        "AppleTV2,1" => return 4,
        "AppleTV3,1" => return 5,
        "AppleTV3,2" => return 6,
        "AppleTV5,3" => return 14,
        _ => {}
    }
    if product.starts_with("iPhone1,") || product == "iPod1,1" {
        return 1;
    }
    if product == "iPad1,1"
        || product.starts_with("iPhone2,")
        || product.starts_with("iPhone3,")
        || matches!(product, "iPod2,1" | "iPod3,1" | "iPod4,1")
    {
        return 4;
    }
    if product.starts_with("iPad2,")
        || matches!(product, "iPad3,1" | "iPad3,2" | "iPad3,3" | "iPhone4,1" | "iPod5,1")
    {
        return 5;
    }
    if product.starts_with("iPad3,") || product.starts_with("iPhone5,") {
        return 6;
    }
    if product.starts_with("iPad4,") || product.starts_with("iPhone6,") {
        return 7;
    }
    if product.starts_with("iPad5,") || product.starts_with("iPhone7,") || product == "iPod7,1" {
        return 8;
    }
    if product.starts_with("iPad6,") || product.starts_with("iPhone8,") {
        return 9;
    }
    if product.starts_with("iPad7,") || product.starts_with("iPhone9,") || product == "iPod9,1" {
        return 10;
    }
    if product.starts_with("iPhone10,") {
        return 11;
    }
    if product.starts_with("iPad8,") || product.starts_with("iPad11,") || product.starts_with("iPhone11,") {
        return 12;
    }
    if product.starts_with("iPad12,") || product.starts_with("iPhone12,") {
        return 13;
    }
    PROC_UNSUPPORTED
}

pub fn ota_images(product: &str) -> &'static [(&'static str, &'static str)] {
    match product {
        "iPad4,1" | "iPad4,2" | "iPad4,3" | "iPad4,4" | "iPad4,5" | "iPhone6,1" | "iPhone6,2" =>
            &[("10.3.3", "14G60")],
        "iPad2,1" | "iPad2,2" | "iPad2,3" | "iPhone4,1" =>
            &[("8.4.1", "12H321"), ("6.1.3", "10B329")],
        "iPad2,4" | "iPad2,5" | "iPad2,6" | "iPad2,7" | "iPad3,1" | "iPad3,2" | "iPad3,3"
        | "iPad3,4" | "iPad3,5" | "iPad3,6" | "iPhone5,1" | "iPhone5,2" | "iPod5,1" =>
            &[("8.4.1", "12H321")],
        _ => &[],
    }
}

pub fn use_image(product: &str) -> Option<(&'static str, &'static str)> {
    let pair = match product {
        "iPhone1,1" | "iPod1,1" => ("3.1.3", "7E18"),
        "iPhone1,2" | "iPod2,1" => ("4.2.1", "8C148"),
        "iPad1,1" | "iPod3,1" => ("5.1.1", "9B206"),
        "iPhone2,1" | "iPod4,1" => ("6.1.6", "10B500"),
        "iPhone3,1" | "iPhone3,2" | "iPhone3,3" => ("7.1.2", "11D257"),
        "iPad2,1" | "iPad2,2" | "iPad2,4" | "iPad2,5" | "iPad3,1" | "iPod5,1" => ("9.3.5", "13G36"),
        "iPad2,3" | "iPad2,6" | "iPad2,7" | "iPad3,2" | "iPad3,3" | "iPhone4,1" => ("9.3.6", "13G37"),
        "iPad3,4" | "iPad3,5" | "iPad3,6" | "iPhone5,1" | "iPhone5,2" | "iPhone5,3" | "iPhone5,4" => ("10.3.4", "14G61"),
        "iPad4,1" | "iPad4,2" | "iPad4,3" | "iPad4,4" | "iPad4,5" | "iPhone6,1" | "iPhone6,2" => ("10.3.3", "14G60"),
        "AppleTV2,1" => ("7.1.2", "11D258"),
        "AppleTV3,1" | "AppleTV3,2" => ("8.4.4", "12H1006"),
        "AppleTV5,3" => ("26.6.1", "23L781"),
        _ => return None,
    };
    Some(pair)
}

pub fn latest_image(product: &str) -> Option<(&'static str, &'static str)> {
    let pair = match product {
        _ if product.starts_with("iPad4,") => ("12.5.8", "16H88"),
        _ if product.starts_with("iPhone6,") || product.starts_with("iPhone7,") => ("12.5.8", "16H88"),
        "iPod7,1" => ("12.5.8", "16H88"),
        _ if product.starts_with("iPad5,") => ("15.8.8", "19H422"),
        _ if product.starts_with("iPhone8,") || product.starts_with("iPhone9,") => ("15.8.8", "19H422"),
        "iPod9,1" => ("15.8.8", "19H422"),
        _ if product.starts_with("iPad6,") || product.starts_with("iPhone10,") => ("16.7.16", "20H392"),
        "iPad7,11" | "iPad7,12" => ("18.7.12", "22H390"),
        _ if product.starts_with("iPad7,1") || product.starts_with("iPad7,2") || product.starts_with("iPad7,3")
            || product.starts_with("iPad7,4") || product.starts_with("iPad7,5") || product.starts_with("iPad7,6") =>
        {
            ("17.7.11", "21H461")
        }
        _ if product.starts_with("iPhone11,") => ("18.7.12", "22H390"),
        _ if product.starts_with("iPad8,") || product.starts_with("iPad11,") => ("26.7.3", "23H131"),
        _ => return None,
    };
    Some(pair)
}

pub fn baseband_for(product: &str) -> Option<(&'static str, &'static str)> {
    let pair = match product {
        "iPhone4,1" => ("Trek-6.7.00.Release.bbfw", "22a35425a3cdf8fa1458b5116cfb199448eecf49"),
        "iPad2,6" | "iPad2,7" => ("Mav5-11.80.00.Release.bbfw", "aa52cf75b82fc686f94772e216008345b6a2a750"),
        "iPhone5,1" | "iPhone5,2" | "iPad3,5" | "iPad3,6" => {
            ("Mav5-11.80.00.Release.bbfw", "8951cf09f16029c5c0533e951eb4c06609d0ba7f")
        }
        "iPad4,2" | "iPad4,3" | "iPad4,5" | "iPhone5,3" | "iPhone5,4" | "iPhone6,1" | "iPhone6,2" => {
            ("Mav7Mav8-7.60.00.Release.bbfw", "f397724367f6bed459cf8f3d523553c13e8ae12c")
        }
        _ => return None,
    };
    Some(pair)
}

pub fn latest_baseband_for(product: &str) -> Option<(&'static str, &'static str)> {
    match product {
        _ if product.starts_with("iPad4,") || product.starts_with("iPhone6,") => {
            Some(("Mav7Mav8-10.80.02.Release.bbfw", "f5db17f72a78d807a791138cd5ca87d2f5e859f0"))
        }
        _ => None,
    }
}

pub fn can_powder(product: &str) -> bool {
    product.starts_with("iPhone3,")
        || product.starts_with("iPhone4,")
        || product.starts_with("iPhone5,")
        || product == "iPad1,1"
        || product.starts_with("iPad2,")
        || product.starts_with("iPad3,")
        || matches!(product, "iPod3,1" | "iPod5,1")
}

pub fn can_drav6(product: &str) -> bool {
    matches!(
        product,
        "iPad2,1" | "iPad2,2" | "iPad2,3" | "iPhone4,1" | "iPod4,1"
    )
}

// the targets the original offers, ios 4.1 and 4.2 on the ipod need a two stage restore that
// is not ported
pub fn drav6_supports(product: &str, version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let release = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    let lowest = if product == "iPhone4,1" { (5, 0) } else { (4, 3) };
    let highest = if product == "iPod4,1" { (6, 1) } else { (9, 3) };
    can_drav6(product) && release >= lowest && release <= highest
}

// the signed system the exploit boots from
pub fn drav6_base(product: &str) -> Option<(&'static str, &'static str)> {
    match product {
        "iPad2,1" | "iPad2,2" | "iPad2,3" | "iPhone4,1" => Some(("6.1.3", "10B329")),
        "iPod4,1" => use_image(product),
        _ => None,
    }
}

pub fn version_major(version: &str) -> u32 {
    version.split('.').next().and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub fn parse_ecid(text: &str) -> Result<u64> {
    let text = text.trim();
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16)
    } else {
        text.parse::<u64>()
    };
    value.map_err(|_| Error::new(format!("invalid ECID {}", text)).hint("* The ECID must be a decimal number"))
}

// build ids ending in a letter are betas. the original skipped the IPSW hash check for them
pub fn build_is_beta(build: &str) -> bool {
    build
        .chars()
        .last()
        .map(|c| "bcdefgkmpquv".contains(c.to_ascii_lowercase()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_usb_errors_keep_the_cause_and_hide_device_ids() {
        use crate::platform::Host::Windows;
        let failure = no_device_error(Windows, Some(Err(Error::new("cannot start idevice_id"))));
        assert_eq!(failure.message, "cannot start idevice_id");
        let empty = no_device_error(Windows, Some(Ok("\r\n".into()))).to_string();
        assert!(!empty.contains("trusted"));
        let locked = no_device_error(Windows, Some(Ok("device-id".into()))).to_string();
        assert!(locked.contains("trusted"));
        assert!(!locked.contains("device-id"));
        assert!(!locked.contains("Linux"));
    }

    #[test]
    fn maps_processors() {
        assert_eq!(proc_for("iPhone1,1"), 1);
        assert_eq!(proc_for("iPhone3,3"), 4);
        assert_eq!(proc_for("iPhone4,1"), 5);
        assert_eq!(proc_for("iPhone5,4"), 6);
        assert_eq!(proc_for("iPhone6,2"), 7);
        assert_eq!(proc_for("AppleTV2,1"), 4);
        assert_eq!(proc_for("AppleTV3,2"), 6);
        assert_eq!(proc_for("iPhone7,1"), 8);
        assert_eq!(proc_for("iPhone8,1"), 9);
        assert_eq!(proc_for("iPhone9,4"), 10);
        assert_eq!(proc_for("iPhone10,6"), 11);
        assert_eq!(proc_for("iPhone11,8"), 12);
        assert_eq!(proc_for("iPhone12,8"), 13);
        assert_eq!(proc_for("iPhone13,2"), PROC_UNSUPPORTED);
    }

    #[test]
    fn lists_ota_presets_only_for_matching_products() {
        assert_eq!(ota_images("iPad2,3"), &[("8.4.1", "12H321"), ("6.1.3", "10B329")]);
        assert_eq!(ota_images("iPad2,4"), &[("8.4.1", "12H321")]);
        assert_eq!(ota_images("iPhone6,1"), &[("10.3.3", "14G60")]);
        assert!(ota_images("iPhone5,3").is_empty());
    }

    #[test]
    fn drav6_keeps_to_its_devices_and_versions() {
        for (product, version, allowed) in [
            ("iPhone4,1", "5.0", true),
            ("iPhone4,1", "4.3.5", false),
            ("iPhone4,1", "9.3.5", true),
            ("iPhone4,1", "10.3.3", false),
            ("iPad2,2", "4.3", true),
            ("iPod4,1", "6.1.5", true),
            ("iPod4,1", "7.1.2", false),
            ("iPod4,1", "4.2.1", false),
            ("iPhone3,1", "6.1.3", false),
        ] {
            assert_eq!(drav6_supports(product, version), allowed, "{product} {version}");
        }
        assert_eq!(drav6_base("iPhone4,1"), Some(("6.1.3", "10B329")));
        assert_eq!(drav6_base("iPod4,1"), Some(("6.1.6", "10B500")));
        assert_eq!(drav6_base("iPhone3,1"), None);
    }

    #[test]
    fn finds_images() {
        assert_eq!(use_image("iPhone6,1"), Some(("10.3.3", "14G60")));
        assert_eq!(latest_image("iPhone8,1"), Some(("15.8.8", "19H422")));
        assert_eq!(use_image("iPhone13,2"), None);
    }

    #[test]
    fn reads_ecids() {
        assert_eq!(parse_ecid("1234").unwrap(), 1234);
        assert_eq!(parse_ecid("0x4d2").unwrap(), 1234);
        assert!(parse_ecid("nope").is_err());
    }

    #[test]
    fn recognizes_the_seventh_nano() {
        assert!(is_nano7(&parse_fields("FirmwareVersion: xboot-n31-0.1")));
        assert!(!is_nano7(&parse_fields("FirmwareVersion: iBoot-1537.9.55")));
        assert_eq!(proc_for("iPod"), PROC_UNSUPPORTED);
    }

    #[test]
    fn matches_beta_builds() {
        assert!(build_is_beta("12A4265u"));
        assert!(!build_is_beta("16H88"));
    }
}

#[derive(Debug, Default, Clone)]
pub struct Entry {
    pub product: Option<String>,
    pub model: Option<String>,
    pub ecid: Option<String>,
    pub manual: bool,
    pub no_device: bool,
    pub pwned_recovery: bool,
}

// values can contain colons, only the first separates the key
pub fn parse_fields(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some((key, value)) = line.split_once(':') {
            out.push((key.trim().to_string(), value.trim().to_string()));
        } else if let Some((key, value)) = line.split_once('=') {
            out.push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    out
}

pub fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

// the 7th gen nano runs no ios and only its firmware string tells it apart
fn is_nano7(fields: &[(String, String)]) -> bool {
    field(fields, "FirmwareVersion") == Some("xboot-n31-0.1")
}

pub fn find_mode(tools: &crate::tools::Toolbox) -> Option<Mode> {
    let out = tools.capture_allow_fail("irecovery", &["-q"]).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Mode::from_irecovery(field(&parse_fields(&text), "MODE").unwrap_or(""))
}

pub struct Detect<'a> {
    pub paths: &'a crate::config::Paths,
    pub platform: &'a crate::platform::Platform,
    pub tools: &'a crate::tools::Toolbox,
    pub entry: Entry,
}

impl<'a> Detect<'a> {
    pub fn run(&self) -> Result<Device> {
        if self.entry.no_device {
            return self.without_device();
        }
        if self.platform.host == crate::platform::Host::Windows
            && self.tools.optional("ideviceinfo").is_none()
            && self.tools.optional("irecovery").is_none()
        {
            return Err(self.platform.host.missing_tool(&self.tools.dir, "ideviceinfo")
                .hint("* Install Apple Mobile Device Support for USB access, or use --no-device"));
        }
        crate::ui::log("Finding device in Normal mode...");
        let mut device = Device::default();
        let simple = self.tools.ideviceinfo(&["-s"]);
        let fields;
        if let Ok(text) = simple {
            device.mode = Mode::Normal;
            let mut values = parse_fields(&text);
            values.retain(|(_, value)| !value.is_empty());
            // lockdown can omit ProductType even when ideviceinfo -s succeeds
            let keys = ["ProductType", "HardwareModel", "ProductVersion", "BuildVersion", "UniqueDeviceID", "UniqueChipID"];
            if !is_nano7(&values) && keys.iter().any(|key| field(&values, key).is_none()) {
                let full = match field(&values, "UniqueDeviceID") {
                    Some(udid) => self.tools.ideviceinfo(&["-u", udid]),
                    None => self.tools.ideviceinfo(&[]),
                };
                match full {
                    Ok(text) => values.extend(parse_fields(&text)),
                    Err(error) => crate::ui::warn(&error.message),
                }
            }
            fields = values;
        } else if let Ok(text) = self.tools.ideviceinfo(&[]) {
            device.mode = Mode::Normal;
            fields = parse_fields(&text);
        } else if let Some(port) = self.tools.usbmuxd_port {
            // irecovery only sees local USB devices, never the forwarded endpoint
            let ids = self.tools.capture("idevice_id", &["-l"])?;
            if ids.trim().is_empty() {
                return Err(Error::new(format!("no device on usbmuxd port {}", port)));
            }
            return Err(Error::new("cannot read the device over usbmuxd")
                .hint("* Make sure the device is trusted and unlocked"));
        } else {
            crate::ui::log("Finding device in Recovery/DFU mode...");
            let text = self.tools.capture("irecovery", &["-q"]).unwrap_or_default();
            fields = parse_fields(&text);
            device.mode = field(&fields, "MODE").and_then(Mode::from_irecovery).unwrap_or(Mode::None);
        }
        if device.mode == Mode::Recovery && self.entry.pwned_recovery {
            device.mode = Mode::Dfu;
        }
        if device.mode == Mode::None {
            let host = self.platform.host;
            let usb = if host == crate::platform::Host::Windows {
                Some(self.tools.capture("idevice_id", &["-l"]))
            } else {
                None
            };
            return Err(no_device_error(host, usb));
        }

        device.product = field(&fields, "PRODUCT")
            .or_else(|| field(&fields, "ProductType"))
            .unwrap_or("")
            .to_string();
        device.model = field(&fields, "MODEL")
            .or_else(|| field(&fields, "HardwareModel"))
            .unwrap_or("")
            .to_string();
        device.version = field(&fields, "ProductVersion").unwrap_or("").to_string();
        device.build = field(&fields, "BuildVersion").unwrap_or("").to_string();
        device.udid = field(&fields, "UniqueDeviceID").unwrap_or("").to_string();
        device.serial = field(&fields, "SRNM")
            .or_else(|| field(&fields, "SerialNumber"))
            .unwrap_or("")
            .to_string();
        device.pwnd = field(&fields, "PWND").unwrap_or("").to_string();
        device.srtg = field(&fields, "SRTG").unwrap_or("").to_string();
        device.protocol = field(&fields, "ProtocolVersion").unwrap_or("").to_string();
        device.unactivated = field(&fields, "ActivationState").map(|v| v.contains("Unactivated")).unwrap_or(false);
        if device.version.is_empty() {
            device.version = "Unknown".to_string();
        }
        if let Some(ecid) = field(&fields, "ECID").or_else(|| field(&fields, "UniqueChipID")) {
            device.ecid = if ecid.starts_with("0x") || ecid.starts_with("0X") {
                parse_ecid(ecid).ok()
            } else {
                ecid.parse::<u64>().ok().or_else(|| parse_ecid(ecid).ok())
            };
        }
        if device.product.is_empty() {
            if let Some(product) = &self.entry.product {
                device.product = product.clone();
            }
        }
        if device.model.is_empty() {
            if let Some(model) = &self.entry.model {
                device.model = model.clone();
            }
        }
        if device.ecid.is_none() {
            if let Some(ecid) = &self.entry.ecid {
                device.ecid = Some(parse_ecid(ecid)?);
            }
        }

        if is_nano7(&fields) {
            device.product = "iPod".to_string();
            device.model = "n31".to_string();
            device.name = "iPod nano (7th gen)".to_string();
            return Ok(device);
        }

        device.model = device.model.to_ascii_lowercase();
        if let Some(stripped) = device.model.strip_suffix("ap") {
            device.model = stripped.to_string();
        }
        if !device.model.is_empty() && device.product.is_empty() {
            if let Some(product) = device_db::product_for_model(&device.model) {
                device.product = product.to_string();
            }
        }
        if self.entry.manual || device.product.is_empty() {
            self.manual_entry(&mut device)?;
        }

        if device.product == "iPad2,1" {
            device.model = "k93".to_string();
        }
        if !device.product.is_empty() && device.model.is_empty() {
            if let Some(model) = device_db::model_for_product(&device.product) {
                device.model = model.to_string();
            }
        }
        if device.product.is_empty() {
            return Err(Error::new("unrecognized device, cannot determine the product type")
                .hint("* Enter the device type with --device, for example --device=iPhone8,1"));
        }
        validate_product(&device.product)?;
        device.name = name_for(&device.product);
        if device.name.is_empty() {
            device.name = device.product.clone();
        }
        if device.mode == Mode::Recovery && device.version == "Unknown" {
            if let Ok(text) = self.tools.capture("irecovery", &["-s"]) {
                if let Some(line) = text.lines().find(|l| l.contains("iBoot-")) {
                    device.version = line.split_whitespace().nth(2).unwrap_or("Unknown").to_string();
                }
            }
        }
        if device.proc() == 1 && device.mode == Mode::Dfu && !device.srtg.starts_with("iBoot-636") {
            crate::ui::log("S5L8900 detected in DFU mode. WTF mode is required.");
            crate::ui::warn("Re-enter WTF mode before continuing");
        }
        if device.proc() >= PROC_UNSUPPORTED && !device.product.starts_with("AppleTV2,") && !device.product.starts_with("AppleTV3,") {
            crate::ui::warn("This device is mostly not supported by rust-ios-kit.");
            crate::ui::print("* Options will be limited to sideloading and other basic features.");
        }
        self.ensure_dirs(&device)?;
        Ok(device)
    }

    fn without_device(&self) -> Result<Device> {
        let mut device = Device { mode: Mode::None, ..Device::default() };
        if let Some(product) = &self.entry.product {
            device.product = product.clone();
            device.name = name_for(product);
            if device.name.is_empty() {
                device.name = product.clone();
            }
            if let Some(model) = &self.entry.model {
                device.model = model.to_ascii_lowercase();
            } else if let Some(model) = device_db::model_for_product(product) {
                device.model = model.to_string();
            }
        }
        if let Some(ecid) = &self.entry.ecid {
            device.ecid = Some(parse_ecid(ecid)?);
        }
        crate::ui::log("No device mode is enabled.");
        self.ensure_dirs(&device)?;
        Ok(device)
    }

    fn manual_entry(&self, device: &mut Device) -> Result<()> {
        crate::ui::log("Manual device/ECID entry is enabled.");
        let mut product = device.product.clone();
        while !(product.starts_with("iP") || product.starts_with("AppleTV")) {
            product = crate::ui::read_line("Enter device type (eg. iPad2,1): ")?;
        }
        device.product = product;
        let allowed: &[&str] = match device.product.as_str() {
            "iPhone8,1" => &["n71", "n71m"],
            "iPhone8,2" => &["n66", "n66m"],
            "iPhone8,4" => &["n69", "n69u"],
            "iPad6,11" => &["j71s", "j71t"],
            "iPad6,12" => &["j72s", "j72t"],
            _ => &[],
        };
        if !allowed.is_empty() {
            let mut model = device.model.clone();
            while !allowed.contains(&model.as_str()) {
                model = crate::ui::read_line("Enter device model (without ap, eg. n71): ")?;
            }
            device.model = model;
        }
        if device.mode != Mode::Normal && device.ecid.is_none() && !device.product.starts_with("iPhone1,") && device.product != "iPod1,1" {
            loop {
                let text = crate::ui::read_line("Enter device ECID (must be decimal): ")?;
                if let Ok(value) = text.parse::<u64>() {
                    device.ecid = Some(value);
                    break;
                }
                crate::ui::warn("The ECID must be a decimal number.");
            }
        }
        Ok(())
    }

    fn ensure_dirs(&self, device: &Device) -> Result<()> {
        self.paths.ensure_layout()?;
        if !device.product.is_empty() {
            crate::fs::create_dir(&self.paths.saved.join(&device.product))?;
        }
        Ok(())
    }
}

fn no_device_error(host: crate::platform::Host, usb: Option<Result<String>>) -> Error {
    let mut error = Error::new("no device found, connect the iOS device to proceed");
    match usb {
        Some(Err(err)) => return err.hint("* Check Apple Mobile Device Service or the configured usbmuxd endpoint"),
        Some(Ok(ids)) if ids.trim().is_empty() => {}
        _ => error = error.hint("* Make sure the device is trusted and unlocked"),
    }
    if host == crate::platform::Host::Linux {
        error = error.hint("* On Linux check that usbmuxd is running");
    }
    error.hint("* Try another USB port or cable, then restart the computer")
}

pub fn pairing_info(tools: &crate::tools::Toolbox, device: &mut Device) -> Result<()> {
    let text = tools.ideviceinfo(&[])?;
    let fields = parse_fields(&text);
    if let Some(serial) = field(&fields, "SerialNumber") {
        let text: String = serial.chars().skip(2).take(3).collect();
        if !text.is_empty() {
            device.serial = text;
        }
    }
    if let Some(state) = field(&fields, "ActivationState") {
        device.unactivated = state.contains("Unactivated");
    }
    Ok(())
}

// the first three serial characters identify the manufacturing half for most
// devices made after 2010. 3gs serials are week/year instead
pub fn manufacturing_note(device: &Device) -> Option<String> {
    if device.serial.len() < 4 {
        return None;
    }
    if device.product == "iPhone2,1" {
        let year = device.serial.chars().next()?.to_digit(10)? + 2010;
        let week: u32 = device.serial[1..].parse().unwrap_or(0);
        let year = if year == 2019 { 2009 } else { year };
        return Some(format!("Manufactured in Week {} - {}", week, year));
    }
    let half = match device.serial.chars().nth(1)? {
        'C' => "1st half 2010",
        'D' => "2nd half 2010",
        'F' => "1st half 2011",
        'G' => "2nd half 2011",
        'H' => "1st half 2012",
        'J' => "2nd half 2012",
        'K' => "1st half 2013",
        'L' => "2nd half 2013",
        'M' => "1st half 2014",
        'N' => "2nd half 2014",
        'P' => "1st half 2015",
        'Q' => "2nd half 2015",
        'R' => "1st half 2016",
        'S' => "2nd half 2016",
        'T' => "1st half 2017",
        'V' => "2nd half 2017",
        'W' => "1st half 2018",
        'X' => "2nd half 2018",
        'Y' => "1st half 2019",
        'Z' => "2nd half 2019",
        _ => return None,
    };
    Some(format!("Manufactured in {}", half))
}

#[cfg(test)]
mod detect_tests {
    use super::*;

    #[test]
    fn reads_tool_fields() {
        let text = "ProductType: iPhone8,1\nUniqueChipID: 123\nMODE: DFU\n";
        let fields = parse_fields(text);
        assert_eq!(field(&fields, "ProductType"), Some("iPhone8,1"));
        assert_eq!(field(&fields, "MODE"), Some("DFU"));
    }

    #[test]
    fn manufacturing_half_is_named() {
        let device = Device { serial: "XDNP".into(), product: "iPhone5,1".into(), ..Device::default() };
        assert_eq!(manufacturing_note(&device).as_deref(), Some("Manufactured in 2nd half 2010"));
    }
}

#[cfg(test)]
mod safety_tests {
    use super::*;

    #[test]
    fn product_names_cannot_carry_paths() {
        assert!(validate_product("iPhone8,1").is_ok());
        assert!(validate_product("iPhone8,1/../../x").is_err());
        assert!(validate_product("iPhone").is_err());
        assert!(validate_product("AppleTV2,1").is_ok());
    }

    #[test]
    fn builds_and_versions_are_bounded() {
        assert_eq!(validate_build("12H321").unwrap(), "12H321");
        assert!(validate_build("12H321/../x").is_err());
        assert_eq!(validate_version("10.3.3").unwrap(), "10.3.3");
        assert!(validate_version("../10").is_err());
        assert!(validate_version("10..3").is_err());
    }
}
