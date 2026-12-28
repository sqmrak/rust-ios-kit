use crate::cli::{Action, DeviceArg, Options};
use crate::config::Paths;
use crate::device::{Detect, Device, Entry, Mode};
use crate::error::{Error, Result};
use crate::platform::{self, Platform};
use crate::tools::Toolbox;
use crate::{actions, menu, ramdisk, ramdisk32, restore, ui};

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
    ui::init(opts.no_color, opts.debug);
    ui::configure(opts.language, opts.old_menu, opts.no_animation);
    let env_colors = std::env::var("RIK_TUI_COLORS").ok();
    if let Some(colors) = opts.tui_colors.as_deref().or(env_colors.as_deref()) {
        ui::configure_palette(colors)?;
    }
    ui::clear();
    ui::print(" *** rust-ios-kit ***");
    ui::print(" - a rust rewrite of Legacy iOS Kit -");
    ui::line();
    if platform::is_root() && !opts.run_as_root {
        return Err(Error::new("running rust-ios-kit as root is not allowed"));
    }
    let paths = Paths::discover()?;
    paths.ensure_layout()?;
    let _scratch = Scratch(&paths);
    let host = Platform::detect()?;
    ui::log(&format!("Running on platform: {}", host.display()));
    let mut tools = Toolbox::new(&paths, &host)?;
    if opts.enable_sudoloop && !platform::is_root() {
        if crate::frontend::get().is_some() {
            return Err(Error::new("--enable-sudoloop needs a terminal for the password, use rust-ios-kit"));
        }
        platform::keep_sudo()?;
        tools.use_sudo();
    }
    platform::set_keep_finder_stopped(opts.no_finder);
    let _finder = platform::pause_finder(&host);
    let _muxd = crate::usbmuxd::start(&paths, &host, opts.disable_usbmuxd || opts.device_arg == DeviceArg::None)?;
    let Some(device) = find_device(&paths, &host, &tools, &opts)? else {
        return Ok(());
    };
    if let Some(front) = crate::frontend::get() {
        front.device(&device);
    }
    match opts.action {
        Action::Menu | Action::SshrdMenu => menu::run(&paths, &host, &tools, device, &opts),
        Action::DfuHelper => actions::dfu_helper(&tools, &device),
        Action::ExitRecovery => actions::exit_recovery(&tools),
        Action::Shutdown => actions::shutdown(&tools),
        Action::Restart => actions::restart(&tools),
        Action::Pwn => restore::pwn_dfu(&paths, &host, &tools, &device, opts.pwned_dfu),
        Action::Kdfu => restore::enter_kdfu(&paths, &host, &tools, &device),
        Action::Sshrd => boot_ramdisk(&paths, &host, &tools, device, opts.build_id.clone(), false),
        Action::JustBoot => {
            let build = opts.build_id.clone().ok_or_else(|| Error::new("--just-boot needs --build-id"))?;
            boot_ramdisk(&paths, &host, &tools, device, Some(build), true)
        }
        Action::RestoreUpdate => restore::restore_latest(&paths, &host, &tools, &device, false, true),
        Action::CustomIpswRestore => restore::restore_latest(&paths, &host, &tools, &device, true, false),
        Action::Baseband => actions::dump(&paths, &host, &tools, &device, "baseband").map(|_| ()),
        Action::ActRec => actions::dump(&paths, &host, &tools, &device, "activation").map(|_| ()),
        Action::CustomIpsw => {
            ui::warn("Custom IPSW creation is part of the Restore/Downgrade menu");
            menu::run(&paths, &host, &tools, device, &opts)
        }
    }
}

// only the menu can ask the user to reconnect
fn find_device(paths: &Paths, host: &Platform, tools: &Toolbox, opts: &Options) -> Result<Option<Device>> {
    let mut entry = Entry {
        product: opts.product.clone(),
        model: opts.model.clone(),
        ecid: opts.ecid.clone(),
        manual: opts.device_arg == DeviceArg::Entry,
        no_device: opts.device_arg == DeviceArg::None,
        sshrd_menu: opts.action == Action::SshrdMenu,
        pwned_recovery: opts.pwned_recovery,
    };
    loop {
        let detect = Detect { paths, platform: host, tools, entry: entry.clone() };
        match detect.run() {
            Ok(device) => return Ok(Some(device)),
            Err(error) if opts.action == Action::Menu => {
                ui::report(&error);
                let options = ["Try Again", "Continue Without a Device", "Exit"];
                match ui::select_menu("No Device Found", &[], &options)? {
                    0 => {}
                    1 => entry.no_device = true,
                    _ => return Ok(None),
                }
            }
            Err(error) => return Err(error),
        }
    }
}

fn boot_ramdisk(paths: &Paths, host: &Platform, tools: &Toolbox, mut device: Device, build: Option<String>, just_boot: bool) -> Result<()> {
    if device.mode != Mode::Dfu {
        restore::enter_pwned(paths, host, tools, &device)?;
        device.mode = Mode::Dfu;
    }
    if device.is_32bit() {
        let ramdisk = ramdisk32::Ramdisk32::new(paths, host, tools, &device, build);
        let dir = ramdisk.prepare()?;
        if just_boot { ramdisk.boot_just(&dir) } else { ramdisk.boot(&dir) }
    } else {
        let ramdisk = ramdisk::Ramdisk::new(paths, host, tools, &device, build);
        let dir = ramdisk.prepare()?;
        if just_boot { ramdisk.boot_just(&dir) } else { ramdisk.boot(&dir) }
    }
}
