use crate::options::{DeviceArg, Options};
use crate::config::Paths;
use crate::device::{Detect, Device, Entry};
use crate::error::{Error, Result};
use crate::platform::{self, Platform};
use crate::tools::Toolbox;
use crate::{menu, ui};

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
    let Some(device) = find_device(&paths, &host, &tools, &opts)? else {
        return Ok(());
    };
    if let Some(front) = crate::frontend::get() {
        front.device(&device);
    }
    menu::run(&paths, &host, &tools, device, &opts)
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
