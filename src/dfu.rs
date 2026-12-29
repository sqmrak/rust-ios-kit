use crate::device::{Device, Mode};
use crate::error::{Error, Result};
use crate::restore;
use crate::tools::Toolbox;
use crate::ui;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub text: &'static str,
    pub seconds: u32,
    // seconds left when irecovery reboots a device out of recovery, the buttons must already be down
    pub reboot_at: Option<u32>,
}

const fn step(text: &'static str, seconds: u32) -> Step {
    Step { text, seconds, reboot_at: None }
}

fn generation(product: &str) -> Option<(&str, u32)> {
    let digits = product.find(|c: char| c.is_ascii_digit())?;
    let major = product[digits..].split(',').next()?.parse().ok()?;
    Some((&product[..digits], major))
}

// A11 phones and iPads without a home button use the volume keys
pub fn uses_volume_keys(product: &str) -> bool {
    match generation(product) {
        Some(("iPhone", major)) => major >= 10,
        Some(("iPad", major)) => major == 8 || major >= 13,
        _ => false,
    }
}

pub fn plan(product: &str, mode: Mode) -> Vec<Step> {
    if product.starts_with("iPhone1,") || product == "iPod1,1" {
        return vec![
            step("Hold TOP and HOME buttons.", 10),
            step("Release TOP button and keep holding HOME button.", 15),
        ];
    }
    if uses_volume_keys(product) {
        let ipad = product.starts_with("iPad");
        let hold_both = if ipad { "Press and hold VOL DOWN and TOP buttons." } else { "Press and hold VOL DOWN and SIDE buttons." };
        let release = if ipad {
            "Release TOP button and keep holding VOL DOWN button."
        } else {
            "Release SIDE button and keep holding VOL DOWN button."
        };
        if mode == Mode::Recovery {
            return vec![Step { text: hold_both, seconds: 4, reboot_at: Some(2) }, step(release, 8)];
        }
        return vec![
            step("Press the VOL UP button now.", 1),
            step("Press the VOL DOWN button now.", 1),
            step(if ipad { "Press and hold the TOP button." } else { "Press and hold the SIDE button." }, 11),
            step(hold_both, 5),
            step(release, 8),
        ];
    }
    let side = product.starts_with("iPhone7,")
        || product.starts_with("iPhone9,")
        || matches!(product, "iPhone8,1" | "iPhone8,2");
    let volume = product.starts_with("iPhone9,") || product == "iPod9,1";
    let (hold, release) = match (side, volume) {
        (true, true) => ("Hold SIDE and VOL DOWN buttons.", "Release SIDE button and keep holding VOL DOWN button."),
        (true, false) => ("Hold SIDE and HOME buttons.", "Release SIDE button and keep holding HOME button."),
        (false, true) => ("Hold TOP and VOL DOWN buttons.", "Release TOP button and keep holding VOL DOWN button."),
        (false, false) => ("Hold TOP and HOME buttons.", "Release TOP button and keep holding HOME button."),
    };
    vec![step(hold, if mode == Mode::Recovery { 8 } else { 10 }), step(release, 8)]
}

pub fn apple_tv_steps(product: &str) -> Option<&'static [&'static str]> {
    if product.starts_with("AppleTV2,") || product.starts_with("AppleTV3,") {
        Some(&[
            "Connect the Apple TV to power and to the computer with a micro-USB cable.",
            "Hold Down and Menu until the light flashes very quickly, about 6 seconds, then release.",
            "Right away hold Play and Menu until the light flashes very quickly, then release.",
        ])
    } else if product.starts_with("AppleTV5,") {
        Some(&[
            "Connect the Apple TV to power and to the computer with a USB-C cable.",
            "Hold Menu and Play until the light flashes rapidly, about 6 seconds, then release.",
        ])
    } else {
        None
    }
}

fn target_mode(device: &Device) -> Mode {
    if device.proc() == 1 { Mode::Wtf } else { Mode::Dfu }
}

fn found(tools: &Toolbox, mode: Mode) -> bool {
    crate::device::find_mode(tools) == Some(mode)
}

// counts one step down, true once the device shows up in the wanted mode
fn run_step(tools: &Toolbox, step: &Step, mode: Mode) -> Result<bool> {
    ui::print(&format!("* {}", ui::tr(step.text)));
    for left in (1..=step.seconds).rev() {
        restore::stop_requested()?;
        if step.reboot_at == Some(left) {
            tools.run("irecovery", &["-n"])?;
        }
        ui::countdown(step.text, left, step.seconds);
        if found(tools, mode) {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    // the device can show up during the last second
    Ok(found(tools, mode))
}

// guides the user until the device is in DFU (WTF on the first generation)
pub fn enter(tools: &Toolbox, device: &Device) -> Result<()> {
    let wanted = target_mode(device);
    let mut mode = crate::device::find_mode(tools).unwrap_or(device.mode);
    if mode == wanted {
        ui::log(&format!("Device is already in {} mode", wanted.as_str()));
        return Ok(());
    }
    if let Some(steps) = apple_tv_steps(&device.product) {
        let details: Vec<String> = steps.iter().map(|text| text.to_string()).collect();
        if !ui::confirm_with_details("Start DFU mode now?", &details, true)? {
            return Err(Error::new("DFU mode was not entered"));
        }
        return restore::wait_for_mode(tools, wanted, 50);
    }
    loop {
        let details: Vec<String> = plan(&device.product, mode).iter().map(|step| ui::tr(step.text).into_owned()).collect();
        if !ui::confirm_with_details("Get ready to enter DFU mode. Start the countdown?", &details, true)? {
            return Err(Error::new("DFU mode was not entered"));
        }
        // the buttons may have been used while the question was open
        if found(tools, wanted) {
            ui::log(&format!("Device is already in {} mode", wanted.as_str()));
            return Ok(());
        }
        for step in plan(&device.product, mode) {
            if run_step(tools, &step, wanted)? {
                ui::log(&format!("Found device in {} mode.", wanted.as_str()));
                return Ok(());
            }
        }
        match restore::wait_for_mode(tools, wanted, 3) {
            Ok(()) => return Ok(()),
            Err(_) => {
                restore::stop_requested()?;
                if !ui::confirm("Failed to detect DFU mode. Would you like to retry?", true)? {
                    return Err(Error::new("failed to enter DFU mode"));
                }
                mode = crate::device::find_mode(tools).unwrap_or(mode);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(product: &str, mode: Mode) -> Vec<u32> {
        plan(product, mode).iter().map(|step| step.seconds).collect()
    }

    #[test]
    fn home_button_devices_hold_two_buttons() {
        assert_eq!(seconds("iPhone5,2", Mode::None), [10, 8]);
        assert_eq!(seconds("iPhone5,2", Mode::Recovery), [8, 8]);
        assert_eq!(plan("iPhone9,1", Mode::None)[0].text, "Hold SIDE and VOL DOWN buttons.");
        assert_eq!(plan("iPhone8,4", Mode::None)[0].text, "Hold TOP and HOME buttons.");
        assert_eq!(plan("iPad11,1", Mode::None)[0].text, "Hold TOP and HOME buttons.");
    }

    #[test]
    fn volume_key_devices_reboot_from_recovery() {
        let steps = plan("iPhone10,3", Mode::Recovery);
        assert_eq!(steps[0].reboot_at, Some(2));
        assert_eq!(seconds("iPhone10,3", Mode::Recovery), [4, 8]);
        assert_eq!(seconds("iPad8,1", Mode::None), [1, 1, 11, 5, 8]);
    }

    #[test]
    fn first_generation_holds_longer() {
        assert_eq!(seconds("iPhone1,2", Mode::Recovery), [10, 15]);
    }

    #[test]
    fn apple_tv_uses_the_remote() {
        assert_eq!(apple_tv_steps("AppleTV3,2").map(<[_]>::len), Some(3));
        assert!(apple_tv_steps("iPhone5,1").is_none());
    }
}
