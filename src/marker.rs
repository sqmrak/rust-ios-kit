// lik_metadata.txt inside a custom IPSW tells what it was built for, the original script reads
// it when it restores the image
use crate::error::{Error, Result};
use crate::fs;
use crate::shell::CommandSpec;
use std::path::Path;

pub const NAME: &str = "lik_metadata.txt";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marker {
    // set when the image carries activation records or the baseband of one device
    pub ecid: Option<u64>,
    pub base_version: String,
    pub powder: bool,
    pub tethered: bool,
    pub other: bool,
    pub special: bool,
    pub jailbreak: bool,
    pub gasgauge: bool,
}

impl Marker {
    pub fn text(&self) -> String {
        let flag = |on: bool| if on { "1" } else { "" };
        let mut text = self.ecid.map(|ecid| format!("device_ecid={ecid}\n")).unwrap_or_default();
        for (key, value) in [
            ("device_base_vers", self.base_version.as_str()),
            ("device_target_powder", flag(self.powder)),
            ("device_target_tethered", flag(self.tethered)),
            ("device_target_other", flag(self.other)),
            ("device_type_special", flag(self.special)),
            ("ipsw_jailbreak", flag(self.jailbreak)),
            ("ipsw_gasgauge_patch", flag(self.gasgauge)),
        ] {
            text.push_str(&format!("{key}={value}\n"));
        }
        text
    }
}

pub fn write(marker: &Marker, image: &Path, work: &Path) -> Result<()> {
    fs::write_string(&work.join(NAME), &marker.text())?;
    let image = std::path::absolute(image).map_err(|e| Error::io(image, "resolve the IPSW path", e))?;
    CommandSpec::new("zip").arg("-0").arg(image).arg(NAME).cwd(work).run_streamed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_follow_the_original_script() {
        let marker = Marker { ecid: Some(42), base_version: "9.3.6".into(), powder: true, jailbreak: true, ..Marker::default() };
        assert_eq!(
            marker.text(),
            "device_ecid=42\ndevice_base_vers=9.3.6\ndevice_target_powder=1\ndevice_target_tethered=\n\
             device_target_other=\ndevice_type_special=\nipsw_jailbreak=1\nipsw_gasgauge_patch=\n"
        );
        assert!(!Marker::default().text().contains("device_ecid"));
    }
}
