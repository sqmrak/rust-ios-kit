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
    pub udid: Option<String>,
    pub build_id: Option<String>,
    pub bootargs: Option<String>,
    pub ra1n_timeout: Option<String>,
    pub jailbreak: bool,
    pub memory: bool,
    pub verbose: bool,
    pub hacktivate: bool,
    pub stashing: bool,
    pub cydia: bool,
    pub melder: bool,
    pub openssh: bool,
    pub debs: bool,
    pub debs_path: Option<std::path::PathBuf>,
    // megabytes added to the system partition of a custom image
    pub system_partition: u32,
    pub disable_bbupdate: bool,
    pub dead_bb: bool,
    pub activation_records: bool,
    pub gasgauge_patch: bool,
    pub pwned_dfu: bool,
    pub pwned_recovery: bool,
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
            udid: None,
            build_id: None,
            bootargs: None,
            ra1n_timeout: None,
            jailbreak: true,
            memory: true,
            verbose: true,
            hacktivate: false,
            stashing: false,
            cydia: true,
            melder: true,
            openssh: true,
            debs: false,
            debs_path: None,
            system_partition: DEFAULT_SYSTEM_PARTITION,
            disable_bbupdate: false,
            dead_bb: false,
            activation_records: false,
            gasgauge_patch: false,
            pwned_dfu: false,
            pwned_recovery: false,
            skip_blob: false,
            use_pwndfu: false,
        }
    }
}

pub const DEFAULT_SYSTEM_PARTITION: u32 = 500;
pub const MIN_SYSTEM_PARTITION: u32 = 50;

impl Options {
    // the folder of the additional packages, only when they are switched on
    pub fn debs_folder(&self) -> Option<std::path::PathBuf> {
        self.debs.then(|| self.debs_path.clone()).flatten()
    }

    // --ipsw-name=0 and --ipsw-name=1
    fn set_toggle(&mut self, name: &str, value: &str) -> Result<()> {
        let on = match value {
            "0" => false,
            "1" => true,
            _ => return Err(Error::new(format!("--ipsw-{name} expects 0 or 1"))),
        };
        let field = match name {
            "actrec" => &mut self.activation_records,
            "cydia" => &mut self.cydia,
            "debs" => &mut self.debs,
            "hacktivate" => &mut self.hacktivate,
            "jailbreak" => &mut self.jailbreak,
            "melder" => &mut self.melder,
            "memory" => &mut self.memory,
            "openssh" => &mut self.openssh,
            "stashing" => &mut self.stashing,
            "verbose" => &mut self.verbose,
            _ => return Err(Error::new(format!("unknown option --ipsw-{name}"))),
        };
        *field = on;
        Ok(())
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
            "--build-id" => opts.build_id = Some(value(&mut i, "--build-id")?),
            "--bootargs" => opts.bootargs = Some(value(&mut i, "--bootargs")?),
            "--dead-bb" => {
                opts.dead_bb = true;
                opts.disable_bbupdate = true;
            }
            "--disable-bbupdate" => opts.disable_bbupdate = true,
            "--gasgauge-patch" | "--multipatch" => opts.gasgauge_patch = true,
            "--pwned-dfu" => opts.pwned_dfu = true,
            "--pwned-recovery" => opts.pwned_recovery = true,
            "--ra1n-timeout" => opts.ra1n_timeout = Some(value(&mut i, "--ra1n-timeout")?),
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
            "--udid" => opts.udid = Some(value(&mut i, "--udid")?),
            "--ipsw-debs-path" => opts.debs_path = Some(value(&mut i, "--ipsw-debs-path")?.into()),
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
                } else if let Some(v) = other.strip_prefix("--udid=") {
                    opts.udid = Some(v.to_string());
                } else if let Some(v) = other.strip_prefix("--ipsw-debs-path=") {
                    opts.debs_path = Some(v.into());
                } else if let Some((name, v)) = other.strip_prefix("--ipsw-").and_then(|rest| rest.split_once('=')) {
                    opts.set_toggle(name, v)?;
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
        let opts = parse(vec!["--device=iPhone8,1".into(), "--ecid".into(), "123".into(), "--ipsw-jailbreak=0".into()]).unwrap();
        assert_eq!(opts.product.as_deref(), Some("iPhone8,1"));
        assert_eq!(opts.ecid.as_deref(), Some("123"));
        assert!(!opts.jailbreak);
        assert_eq!(opts.device_arg, DeviceArg::Entry);
    }

    #[test]
    fn ipsw_switches_take_0_or_1() {
        let opts = parse(vec!["--ipsw-cydia=0".into(), "--ipsw-stashing=1".into()]).unwrap();
        assert!(!opts.cydia && opts.stashing && opts.melder && opts.openssh);
        for flag in ["--ipsw-cydia=yes", "--ipsw-nothing=1", "--jailbreak", "--skip-first"] {
            assert!(parse(vec![flag.into()]).is_err(), "{flag}");
        }
        assert_eq!(parse(vec!["--ipsw-debs-path=/x".into()]).unwrap().debs_folder(), None);
        let opts = parse(vec!["--ipsw-debs=1".into(), "--ipsw-debs-path=/x".into()]).unwrap();
        assert_eq!(opts.debs_folder(), Some("/x".into()));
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
