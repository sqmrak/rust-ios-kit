use crate::options::{DeviceArg, Options};
use crate::config::Paths;
use crate::device::{field, parse_ecid, parse_fields, Detect, Device, Entry};
use crate::error::{Error, Result};
use crate::platform::{self, Platform};
use crate::tools::{Pin, Toolbox};
use crate::{json, menu, ui};

// the caller owns RIK_TMP across runs
struct Scratch<'a>(&'a Paths);

impl Drop for Scratch<'_> {
    fn drop(&mut self) {
        if std::env::var_os("RIK_TMP").is_none() {
            if let Err(error) = crate::fs::remove_dir(&self.0.tmp) {
                ui::warn(&error.message);
            }
        }
    }
}

pub fn run(opts: Options) -> Result<()> {
    ui::init(opts.debug);
    ui::set_language(opts.language);
    if platform::is_root() && !opts.run_as_root {
        return Err(Error::new("running rust-ios-kit as root is not allowed"));
    }
    let paths = Paths::discover()?;
    paths.ensure_layout()?;
    let _scratch = Scratch(&paths);
    let host = Platform::detect()?;
    ui::log(&format!("Running on platform: {}", host.display()));
    let mut tools = Toolbox::new(&paths, &host)?;
    tools.usbmuxd_port = opts.usbmuxd_port;
    if let Some(port) = tools.usbmuxd_port {
        ui::log(&format!("usbmuxd: 127.0.0.1:{}", port));
    }
    platform::set_keep_finder_stopped(opts.no_finder);
    let _finder = platform::pause_finder(&host);
    let skip_daemon = opts.disable_usbmuxd || tools.usbmuxd_port.is_some() || opts.device_arg == DeviceArg::None;
    let _muxd = crate::usbmuxd::start(&paths, &host, skip_daemon)?;
    if opts.device_arg != DeviceArg::None {
        select_target(&tools, &opts)?;
    }
    let Some(device) = find_device(&paths, &host, &tools, &opts)? else {
        return Ok(());
    };
    if let Some(front) = crate::frontend::get() {
        front.device(&device);
    }
    menu::run(&paths, &host, &tools, device, &opts)
}

struct Candidate {
    product: String,
    mode: String,
    pin: Pin,
}

fn normal_candidates(tools: &Toolbox) -> Vec<Candidate> {
    // a missing helper or an idle usbmuxd means no device is in normal mode
    let ids = tools.capture("idevice_id", &["-l"]).unwrap_or_default();
    ids.lines()
        .map(str::trim)
        .filter(|udid| !udid.is_empty())
        .map(|udid| {
            let info = tools.capture("ideviceinfo", &["-u", udid, "-s"]).unwrap_or_default();
            let fields = parse_fields(&info);
            Candidate {
                product: field(&fields, "ProductType").unwrap_or("Unknown").to_string(),
                mode: "Normal".into(),
                pin: Pin {
                    ecid: field(&fields, "UniqueChipID").and_then(|text| parse_ecid_field(text)),
                    udid: Some(udid.to_string()),
                },
            }
        })
        .collect()
}

// irecoverycheck lists every device in recovery, dfu or wtf mode
fn recovery_candidates(tools: &Toolbox) -> Vec<Candidate> {
    if tools.optional("irecoverycheck").is_none() {
        return Vec::new();
    }
    tools
        .capture("irecoverycheck", &[])
        .and_then(|text| parse_recovery(&text))
        .unwrap_or_else(|error| {
            ui::warn(&error.message);
            Vec::new()
        })
}

fn parse_recovery(text: &str) -> Result<Vec<Candidate>> {
    let list = json::parse(text.as_bytes())?;
    let entries = list.as_array().ok_or_else(|| Error::new("irecoverycheck did not return a list"))?;
    Ok(entries
        .iter()
        .filter(|entry| entry.get("status").and_then(json::Value::as_str).unwrap_or("connected") == "connected")
        .map(|entry| {
            let text = |key: &str| entry.get(key).and_then(json::Value::as_str).filter(|text| !text.is_empty());
            let ecid = match entry.get("ecid") {
                Some(json::Value::String(text)) => parse_ecid_field(text),
                other => other.and_then(json::Value::as_f64).map(|value| value as u64),
            };
            Candidate {
                product: text("product_type").or_else(|| text("display_name")).unwrap_or("Unknown").to_string(),
                mode: text("mode").unwrap_or("Unknown").to_string(),
                pin: Pin { ecid, udid: None },
            }
        })
        .collect())
}

fn parse_ecid_field(text: &str) -> Option<u64> {
    text.parse().ok().or_else(|| parse_ecid(text).ok())
}

// pins the device named on the command line, or asks when several are connected
fn select_target(tools: &Toolbox, opts: &Options) -> Result<()> {
    let ecid = opts.ecid.as_deref().map(parse_ecid).transpose()?;
    if ecid.is_some() || opts.udid.is_some() {
        let udid = opts.udid.clone().or_else(|| {
            normal_candidates(tools).into_iter().find(|entry| entry.pin.ecid == ecid).and_then(|entry| entry.pin.udid)
        });
        tools.pin(Pin { ecid, udid });
        return Ok(());
    }
    let mut candidates = normal_candidates(tools);
    candidates.extend(recovery_candidates(tools));
    if candidates.len() < 2 {
        return Ok(());
    }
    let labels: Vec<String> = candidates
        .iter()
        .map(|entry| {
            let ecid = entry.pin.ecid.map_or_else(|| "Unknown".into(), |ecid| ecid.to_string());
            format!("{} | {} | {}", entry.product, entry.mode, ecid)
        })
        .collect();
    let items: Vec<&str> = labels.iter().map(String::as_str).collect();
    let choice = ui::select_menu("Select a device", &[], &items)?;
    if let Some(entry) = candidates.into_iter().nth(choice) {
        tools.pin(entry.pin);
    }
    Ok(())
}

fn find_device(paths: &Paths, host: &Platform, tools: &Toolbox, opts: &Options) -> Result<Option<Device>> {
    let mut entry = Entry {
        product: opts.product.clone(),
        model: opts.model.clone(),
        ecid: opts.ecid.clone(),
        manual: opts.device_arg == DeviceArg::Entry,
        no_device: opts.device_arg == DeviceArg::None,
        pwned_recovery: opts.pwned_recovery,
    };
    loop {
        let detect = Detect { paths, platform: host, tools, entry: entry.clone() };
        match detect.run() {
            Ok(device) => return Ok(Some(device)),
            Err(error) => {
                ui::report(&error);
                let options = ["Try Again", "Continue Without a Device", "Exit"];
                match ui::select_menu("No Device Found", &[], &options)? {
                    0 => {}
                    1 => entry.no_device = true,
                    _ => return Ok(None),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recovery_list_is_read() {
        let text = r#"[{"status":"connected","product_type":"iPhone5,2","mode":"DFU","ecid":1234},
            {"status":"disconnected","ecid":5},{"display_name":"iPad","mode":"Recovery","ecid":"0x4d2"}]"#;
        let found = parse_recovery(text).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].product.as_str(), found[0].pin.ecid), ("iPhone5,2", Some(1234)));
        assert_eq!((found[1].product.as_str(), found[1].pin.ecid), ("iPad", Some(1234)));
        assert!(parse_recovery("{}").is_err());
    }
}
