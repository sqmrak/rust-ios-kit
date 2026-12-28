use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceArg {
    Auto,
    Entry,
    None,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub debug: bool,
    pub language: crate::ui::Language,
    pub language_explicit: bool,
    pub no_animation: bool,
    pub run_as_root: bool,
    pub no_finder: bool,
    pub skip_verify: bool,
    pub disable_usbmuxd: bool,
    pub usbmuxd_port: Option<std::num::NonZeroU16>,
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
            language: crate::ui::Language::system(),
            language_explicit: false,
            no_animation: false,
            run_as_root: false,
            no_finder: false,
            skip_verify: false,
            disable_usbmuxd: false,
            usbmuxd_port: None,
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
    let mut opts = Options::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let value = |i: &mut usize, flag: &str| -> Result<String> {
            *i += 1;
            args.get(*i).cloned().ok_or_else(|| Error::new(format!("{} needs a value", flag)))
        };
        match arg.as_str() {
            "--debug" => opts.debug = true,
            "--usbmuxd-port" => set_usbmuxd_port(&mut opts, &value(&mut i, "--usbmuxd-port")?)?,
            "--disable-usbmuxd" => opts.disable_usbmuxd = true,
            "--lang" => set_language(&mut opts, &value(&mut i, "--lang")?)?,
            "--no-animation" => opts.no_animation = true,
            "--no-finder" => opts.no_finder = true,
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
            "--run-as-root" => opts.run_as_root = true,
            other => {
                if let Some(v) = other.strip_prefix("--usbmuxd-port=") {
                    set_usbmuxd_port(&mut opts, v)?;
                } else if let Some(v) = other.strip_prefix("--lang=") {
                    set_language(&mut opts, v)?;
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
                } else {
                    return Err(Error::new(format!("unknown option {other}")));
                }
            }
        }
        i += 1;
    }
    if opts.usbmuxd_port.is_some() && opts.device_arg != DeviceArg::Auto {
        return Err(Error::new("--usbmuxd-port needs automatic device detection"));
    }
    Ok(opts)
}

fn set_usbmuxd_port(opts: &mut Options, value: &str) -> Result<()> {
    opts.usbmuxd_port = Some(value.parse().map_err(|_| Error::new("--usbmuxd-port expects 1 to 65535"))?);
    Ok(())
}

fn set_language(opts: &mut Options, value: &str) -> Result<()> {
    opts.language = crate::ui::Language::from_code(value)
        .ok_or_else(|| Error::new("--lang expects en, ru or zh"))?;
    opts.language_explicit = true;
    Ok(())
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
    fn usbmuxd_port_requires_a_valid_port_and_detection() {
        for value in ["0", "65536", "", "-1", "host:22"] {
            assert!(parse(vec![format!("--usbmuxd-port={value}")]).is_err());
        }
        assert!(parse(vec!["--no-device".into(), "--usbmuxd-port=1".into()]).is_err());
        let opts = parse(vec!["--usbmuxd-port".into(), "65535".into()]).unwrap();
        assert_eq!(opts.usbmuxd_port.unwrap().get(), 65535);
    }

    #[test]
    fn actions_cannot_start_from_arguments() {
        for flag in ["--dfuhelper", "--exit-recovery", "--just-boot", "--sshrd", "--help"] {
            assert!(parse(vec![flag.into()]).is_err());
        }
    }
}
