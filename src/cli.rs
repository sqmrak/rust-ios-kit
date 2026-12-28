use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Menu,
    DfuHelper,
    ExitRecovery,
    JustBoot,
    Kdfu,
    Pwn,
    Sshrd,
    SshrdMenu,
    RestoreUpdate,
    CustomIpsw,
    Baseband,
    ActRec,
    Shutdown,
    Restart,
    CustomIpswRestore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceArg {
    Auto,
    Entry,
    None,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub debug: bool,
    pub no_color: bool,
    pub old_menu: bool,
    pub language: crate::ui::Language,
    pub language_explicit: bool,
    pub no_animation: bool,
    pub tui_colors: Option<String>,
    pub no_internet_check: bool,
    pub no_version_check: bool,
    pub run_as_root: bool,
    pub no_finder: bool,
    pub skip_verify: bool,
    pub disable_usbmuxd: bool,
    pub enable_sudoloop: bool,
    pub action: Action,
    pub device_arg: DeviceArg,
    pub product: Option<String>,
    pub model: Option<String>,
    pub ecid: Option<String>,
    pub build_id: Option<String>,
    pub bootargs: Option<String>,
    pub ra1n_timeout: Option<String>,
    pub jailbreak: bool,
    pub memory: bool,
    pub verbose: bool,
    pub hacktivate: bool,
    pub stashing: bool,
    pub disable_bbupdate: bool,
    pub dead_bb: bool,
    pub disable_actrec: bool,
    pub activation_records: bool,
    pub gasgauge_patch: bool,
    pub pwned_dfu: bool,
    pub pwned_recovery: bool,
    pub skip_first: bool,
    pub skip_blob: bool,
    pub use_pwndfu: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            debug: false,
            no_color: false,
            old_menu: false,
            language: crate::ui::Language::system(),
            language_explicit: false,
            no_animation: false,
            tui_colors: None,
            no_internet_check: false,
            no_version_check: false,
            run_as_root: false,
            no_finder: false,
            skip_verify: false,
            disable_usbmuxd: false,
            enable_sudoloop: false,
            action: Action::Menu,
            device_arg: DeviceArg::Auto,
            product: None,
            model: None,
            ecid: None,
            build_id: None,
            bootargs: None,
            ra1n_timeout: None,
            jailbreak: false,
            memory: false,
            verbose: false,
            hacktivate: false,
            stashing: false,
            disable_bbupdate: false,
            dead_bb: false,
            disable_actrec: false,
            activation_records: false,
            gasgauge_patch: false,
            pwned_dfu: false,
            pwned_recovery: false,
            skip_first: false,
            skip_blob: false,
            use_pwndfu: false,
        }
    }
}

pub fn parse(args: Vec<String>) -> Result<Options> {
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("rust-ios-kit {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }
    let mut opts = Options::default();
    let mut i = 0;
    let mut show_help = false;
    while i < args.len() {
        let arg = &args[i];
        let value = |i: &mut usize, flag: &str| -> Result<String> {
            *i += 1;
            args.get(*i).cloned().ok_or_else(|| Error::new(format!("{} needs a value", flag)))
        };
        match arg.as_str() {
            "--debug" => {
                opts.debug = true;
                opts.old_menu = true;
            }
            "--disable-usbmuxd" => opts.disable_usbmuxd = true,
            "--enable-sudoloop" => opts.enable_sudoloop = true,
            "--help" | "-h" => show_help = true,
            "--lang" => set_language(&mut opts, &value(&mut i, "--lang")?)?,
            "--no-animation" => opts.no_animation = true,
            "--tui-colors" => opts.tui_colors = Some(value(&mut i, "--tui-colors")?),
            "--no-color" => opts.no_color = true,
            "--no-finder" => opts.no_finder = true,
            "--old-menu" => opts.old_menu = true,
            "--skip-verify" => opts.skip_verify = true,
            "--activation-records" => opts.activation_records = true,
            "--build-id" => opts.build_id = Some(value(&mut i, "--build-id")?),
            "--bootargs" => opts.bootargs = Some(value(&mut i, "--bootargs")?),
            "--dead-bb" => {
                opts.dead_bb = true;
                opts.disable_bbupdate = true;
            }
            "--disable-actrec" => opts.disable_actrec = true,
            "--disable-bbupdate" => opts.disable_bbupdate = true,
            "--enable-stashing" => opts.stashing = true,
            "--ipsw-hacktivate" => opts.hacktivate = true,
            "--ipsw-verbose" => opts.verbose = true,
            "--jailbreak" => opts.jailbreak = true,
            "--gasgauge-patch" | "--multipatch" => opts.gasgauge_patch = true,
            "--memory" => opts.memory = true,
            "--pwned-dfu" => opts.pwned_dfu = true,
            "--pwned-recovery" => opts.pwned_recovery = true,
            "--ra1n-timeout" => opts.ra1n_timeout = Some(value(&mut i, "--ra1n-timeout")?),
            "--skip-first" => opts.skip_first = true,
            "--skip-blob" => opts.skip_blob = true,
            "--use-pwndfu" => opts.use_pwndfu = true,
            "--entry-device" => opts.device_arg = DeviceArg::Entry,
            "--no-device" => opts.device_arg = DeviceArg::None,
            "--device" => {
                if opts.device_arg == DeviceArg::Auto {
                    opts.device_arg = DeviceArg::Entry;
                }
                opts.product = Some(value(&mut i, "--device")?);
            }
            "--ecid" => {
                if opts.device_arg == DeviceArg::Auto {
                    opts.device_arg = DeviceArg::Entry;
                }
                opts.ecid = Some(value(&mut i, "--ecid")?);
            }
            "--model" => {
                if opts.device_arg == DeviceArg::Auto {
                    opts.device_arg = DeviceArg::Entry;
                }
                opts.model = Some(value(&mut i, "--model")?);
            }
            "--dfuhelper" => opts.action = Action::DfuHelper,
            "--exit-recovery" => opts.action = Action::ExitRecovery,
            "--just-boot" => opts.action = Action::JustBoot,
            "--kdfu" => opts.action = Action::Kdfu,
            "--pwn" => opts.action = Action::Pwn,
            "--sshrd" => opts.action = Action::Sshrd,
            "--sshrd-menu" => {
                opts.device_arg = DeviceArg::Entry;
                opts.action = Action::SshrdMenu;
            }
            // keep accepting the old flag in scripts that start the menu offline
            "--no-internet-check" => opts.no_internet_check = true,
            "--no-version-check" => opts.no_version_check = true,
            "--run-as-root" => opts.run_as_root = true,
            other => {
                if let Some(v) = other.strip_prefix("--lang=") {
                    set_language(&mut opts, v)?;
                } else if let Some(v) = other.strip_prefix("--tui-colors=") {
                    opts.tui_colors = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--build-id=") {
                    opts.build_id = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--bootargs=") {
                    opts.bootargs = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--ra1n-timeout=") {
                    opts.ra1n_timeout = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--device=") {
                    if opts.device_arg == DeviceArg::Auto {
                        opts.device_arg = DeviceArg::Entry;
                    }
                    opts.product = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--ecid=") {
                    if opts.device_arg == DeviceArg::Auto {
                        opts.device_arg = DeviceArg::Entry;
                    }
                    opts.ecid = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--model=") {
                    if opts.device_arg == DeviceArg::Auto {
                        opts.device_arg = DeviceArg::Entry;
                    }
                    opts.model = Some(v.to_string());
                } else if other.starts_with('-') {
                    return Err(Error::new(format!("unknown option {}\n{}", other, help_text())));
                }
            }
        }
        i += 1;
    }
    if show_help {
        let help = match opts.language {
            crate::ui::Language::English => help_text(),
            crate::ui::Language::Russian => crate::ui_ru::HELP,
            crate::ui::Language::Chinese => crate::ui_zh::HELP,
        };
        println!("{help}");
        std::process::exit(0);
    }
    if opts.action == Action::JustBoot && opts.build_id.is_none() {
        return Err(Error::new("Just Boot (--just-boot) requires a build ID (--build-id=<id>)"));
    }
    Ok(opts)
}

fn set_language(opts: &mut Options, value: &str) -> Result<()> {
    opts.language = crate::ui::Language::from_code(value)
        .ok_or_else(|| Error::new("--lang expects en, ru or zh"))?;
    opts.language_explicit = true;
    Ok(())
}

pub fn help_text() -> &'static str {
    " *** rust-ios-kit ***
  - a rust rewrite of Legacy iOS Kit -

Usage: rust-ios-kit [Options]

General options:
    --debug                   Enable command tracing and debug mode
    --device=<type>           Specify device type (eg. iPhone8,1)
    --dfuhelper               Launch the DFU Mode Helper only
    --disable-usbmuxd         Do not start the bundled usbmuxd on Linux
    --enable-sudoloop         Run device tools through sudo on Linux
    --ecid=<ecid>             Specify the device ECID (decimal)
    --entry-device            Enable manual device type and ECID entry
    --exit-recovery           Attempt to exit recovery mode
    --kdfu                    Enter kDFU mode with the connected device
    --help                    Display this help
    --model=<model>           Specify the board model (eg. n71)
    --lang=<en|ru|zh>         Set the interface language
    --no-animation            Disable menu transitions
    --tui-colors=<role=hex>   Override TUI colors, comma separated
    --no-color                Disable colors
    --no-finder               Keep Finder device detection disabled on macOS
    --no-device               Enable no device mode
    --old-menu                Use the numbered menus
    --pwn                     Pwn the connected device
    --skip-verify             Skip IPSW verification checks
    --sshrd                   Enter SSH ramdisk mode
    --sshrd-menu              Re-enter the SSH ramdisk menu

For 32-bit devices:
    --activation-records      Dump and stitch activation records
    --build-id=<build>        Build ID for an SSH ramdisk or tether boot
    --bootargs=<bootargs>     Custom boot arguments
    --dead-bb                 Disable baseband update without dumping it
    --disable-actrec          Disable activation record stitching
    --disable-bbupdate        Disable baseband update and dump/stitch baseband
    --enable-stashing         Enable Cydia stashing
    --ipsw-hacktivate         Hacktivate while creating an IPSW
    --ipsw-verbose            Enable verbose boot
    --jailbreak               Enable the jailbreak option
    --just-boot               Tether boot the device (requires --build-id)
    --multipatch              Apply the gas gauge and invalid ticket patches
    --memory                  Use system RAM while creating an IPSW
    --pwned-dfu               Assume the device is in pwned DFU mode
    --pwned-recovery          Assume the device is in pwned recovery mode
    --ra1n-timeout=<value>    RA1N_ABORT_TIMEOUT for litera1n A6(X)
    --skip-first              Skip the first restore for powdersn0w 4.2.x and lower

For 64-bit checkm8 devices:
    --skip-blob               Pass --skip-blob to futurerestore
    --use-pwndfu              Pass --use-pwndfu to futurerestore

Defaults:
    IPSW path: <project>/<name>.ipsw
    SHSH path: <project>/saved/shsh/<name>.shsh
"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_equals_and_separate_values() {
        let opts = parse(vec!["--device=iPhone8,1".into(), "--ecid".into(), "123".into(), "--jailbreak".into()]).unwrap();
        assert_eq!(opts.product.as_deref(), Some("iPhone8,1"));
        assert_eq!(opts.ecid.as_deref(), Some("123"));
        assert!(opts.jailbreak);
        assert_eq!(opts.device_arg, DeviceArg::Entry);
    }

    #[test]
    fn just_boot_needs_a_build() {
        assert!(parse(vec!["--just-boot".into()]).is_err());
        assert!(parse(vec!["--just-boot".into(), "--build-id=12H321".into()]).is_ok());
    }
}
