use crate::actions;
use crate::options::Options;
use crate::config::Paths;
use crate::custom;
use crate::device::{self, Device, Mode, PROC_32BIT};
use crate::error::{Error, Result};
use crate::ipsw;
use crate::platform::Platform;
use crate::restore::{self, Target};
use crate::session::Session;
use crate::shsh;
use crate::tools::Toolbox;
use crate::ui;

fn restore_dumps(device: &Device, opts: &Options) -> Result<Vec<&'static str>> {
    let mut dumps = Vec::new();
    // the image builder only reads a modem archive for a separate baseband image
    if opts.disable_bbupdate && !opts.dead_bb && device.has_baseband() {
        dumps.push(("baseband", "Disable Baseband Update"));
    }
    if opts.activation_records {
        dumps.push(("activation", "Activation Records Option"));
    }
    if device.mode != Mode::Normal && !dumps.is_empty() {
        let settings: Vec<_> = dumps.iter().map(|(_, label)| ui::tr(label)).collect();
        return Err(Error::new(format!("{} → {}\n{}", ui::tr("Restore Options"), settings.join(", "),
            ui::tr("Saving this data requires a jailbroken device in Normal mode with OpenSSH."))));
    }
    Ok(dumps.into_iter().map(|(kind, _)| kind).collect())
}

pub fn run(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: Device,
    opts: &Options,
) -> Result<()> {
    let mut session = Session::new(paths, platform, tools, device, opts.clone());
    session.main_menu()
}

impl<'a> Session<'a> {
    fn select(&self, title: &str, options: &[&str]) -> Result<usize> {
        let device = if self.device.mode == Mode::None {
            "No device connected".to_string()
        } else {
            format!("{} · {}", self.device.name, self.device.mode.as_str())
        };
        let details = if let Some(ecid) = self.device.ecid {
            format!("iOS {}   ·   ECID {}", self.device.version, ecid)
        } else if self.device.mode != Mode::None {
            format!("iOS {}", self.device.version)
        } else {
            self.platform.display()
        };
        ui::select_menu(title, &[device, details], options)
    }

    fn main_menu(&mut self) -> Result<()> {
        let mut back = false;
        while !back {
            let mut items: Vec<&str> = Vec::new();
            if self.device.mode != Mode::None {
                if !self.device.name.starts_with("iPod nano") {
                    items.push("Restore/Downgrade");
                    if self.device.is_32bit() || self.device.product.starts_with("AppleTV2,") || self.device.product.starts_with("AppleTV3,") {
                        items.push("Jailbreak Device");
                    }
                }
                if matches!(self.device.mode, Mode::Recovery | Mode::Dfu) && self.can_just_boot() {
                    items.push("Just Boot");
                }
                if self.device.unactivated {
                    items.push("Attempt Activation");
                } else if self.device.mode == Mode::Recovery {
                    items.push("Exit Recovery Mode");
                }
                if self.device.mode == Mode::Normal && crate::trollstore::supported(&self.device) {
                    items.push("Install TrollStore");
                }
            }
            if self.device.proc() != 1
                && self.device.product != "iPod2,1"
                && !self.device.product.starts_with("AppleTV")
            {
                items.push("Save SHSH Blobs");
            }
            if self.device.mode == Mode::Normal {
                if self.device.version_major() >= 6 {
                    items.push("Sideload IPA");
                }
                items.push("App Management");
            }
            if matches!(self.device.mode, Mode::Normal | Mode::None) {
                items.push("Data Management");
            }
            if self.device.mode != Mode::None {
                items.push("Useful Utilities");
            }
            items.push("Misc Utilities");
            if self.device.mode == Mode::Normal && self.device.version_major() >= 7 {
                items.push("Pair Device");
            }
            items.push("Exit");
            if self.tools.usbmuxd_port.is_some() {
                items.retain(|item| matches!(*item, "App Management" | "Data Management" | "Pair Device" | "Misc Utilities" | "Exit"));
            }
            let choice = self.select("Main Menu", &items)?;
            if items[choice] == "Exit" {
                back = true;
                continue;
            }
            // a failed or canceled action returns to the main menu instead of ending the program
            if let Err(error) = self.open(items[choice]) {
                if crate::frontend::quitting() {
                    return Err(error);
                }
                ui::report(&error);
                ui::pause()?;
            }
        }
        Ok(())
    }

    fn open(&mut self, item: &str) -> Result<()> {
        match item {
            "Restore/Downgrade" => self.restore_menu()?,
            "Jailbreak Device" => self.jailbreak()?,
            "Save SHSH Blobs" => self.shsh_menu()?,
            "Sideload IPA" => self.sideload_menu()?,
            "App Management" => self.app_menu()?,
            "Data Management" => self.data_menu()?,
            "Useful Utilities" => self.useful_menu()?,
            "Misc Utilities" => self.misc_menu()?,
            "Just Boot" => self.report(Self::just_boot)?,
            "Exit Recovery Mode" => self.report(|session| actions::exit_recovery(session.tools))?,
            "Attempt Activation" => self.report(|session| actions::activate(session.tools))?,
            "Install TrollStore" => self.report(|session| crate::trollstore::trollrestore(session.paths, session.tools))?,
            "Pair Device" => self.report(|session| restore::pair(session.tools))?,
            _ => {}
        }
        Ok(())
    }

    fn report(&mut self, action: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        if let Err(error) = action(self) {
            ui::report(&error);
        }
        ui::pause()?;
        self.refresh()
    }

    fn can_just_boot(&self) -> bool {
        let product = self.device.product.as_str();
        product.starts_with("AppleTV2,")
            || product.starts_with("AppleTV3,")
            || (self.device.proc() > 1 && self.device.proc() <= device::PROC_CHECKM8 && product != "iPod2,1")
            || self.device.usbliter8()
    }

    fn just_boot(&mut self) -> Result<()> {
        if self.device.usbliter8() {
            return self.just_boot_a12a13();
        }
        let build = match &self.opts.build_id {
            Some(build) => build.clone(),
            None => actions::read_build_id()?,
        };
        let build = device::validate_build(&build)?;
        self.enter_pwned()?;
        if self.device.is_32bit() {
            let ramdisk = crate::ramdisk32::Ramdisk32::new(self.paths, self.platform, self.tools, &self.device, Some(build));
            let dir = ramdisk.prepare()?;
            ramdisk.boot_just(&dir)
        } else {
            let ramdisk = crate::ramdisk::Ramdisk::new(self.paths, self.platform, self.tools, &self.device, Some(build));
            let dir = ramdisk.prepare()?;
            ramdisk.boot_just(&dir)
        }
    }

    fn just_boot_a12a13(&mut self) -> Result<()> {
        let product = self.device.product.clone();
        let folders = crate::a12a13::boot_folders(self.paths, &product);
        if folders.is_empty() {
            return Err(Error::new("there are no boot files for this device")
                .hint("* They are saved by a tethered restore from this computer"));
        }
        let mut items: Vec<&str> = folders.iter().map(String::as_str).collect();
        items.push("Go Back");
        let choice = self.select("Just Boot", &items)?;
        let Some(folder) = folders.get(choice) else {
            return Ok(());
        };
        restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu)?;
        crate::a12a13::send(self.platform, self.tools, &self.paths.saved.join(&product).join(folder).join("iBSS.boot"))
    }

    fn enter_pwned(&mut self) -> Result<()> {
        if self.device.mode != Mode::Dfu {
            restore::enter_pwned(self.paths, self.platform, self.tools, &self.device)?;
            self.refresh()?;
        }
        Ok(())
    }

    fn restore_menu(&mut self) -> Result<()> {
        loop {
            let mut items: Vec<String> = Vec::new();
            if let Some((version, _)) = self.device.latest_image() {
                items.push(format!("Latest iOS ({})", version));
            }
            for (version, _) in device::ota_images(&self.device.product) {
                items.push(format!("iOS {}", version));
            }
            if (self.device.is_32bit() && matches!(self.device.proc(), 5 | 6)) || self.device.usbliter8() {
                items.push("Tethered Restore".to_string());
            }
            if self.device.can_drav6() {
                items.push("DRA v6 (any iOS)".to_string());
            }
            items.push("Enter iOS Version".to_string());
            items.push("Select Local IPSW".to_string());
            items.push("IPSW Downloader".to_string());
            items.push("Restore Options".to_string());
            items.push("Go Back".to_string());
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            let choice = self.select("Restore/Downgrade", &refs)?;
            if items[choice] == "Go Back" {
                return Ok(());
            }
            if items[choice] == "Restore Options" {
                self.restore_options()?;
                continue;
            }
            if items[choice] == "IPSW Downloader" {
                match actions::ipsw_downloader(self.paths, self.platform, &self.device) {
                    Ok(path) => {
                        ui::log(&format!("IPSW: {}", path.display()));
                    }
                    Err(e) => ui::warn(&e.message),
                }
                ui::pause()?;
                continue;
            }
            if items[choice] == "DRA v6 (any iOS)" {
                if let Err(error) = self.drav6_menu() {
                    ui::report(&error);
                    ui::pause()?;
                }
                continue;
            }
            let tethered = items[choice] == "Tethered Restore";
            let picked = if items[choice] == "Select Local IPSW" {
                self.pick_local_ipsw()
            } else if items[choice] == "Enter iOS Version" || tethered {
                if tethered {
                    ui::warn("A tethered restore requires pwnDFU and wipes the device");
                    if self.device.usbliter8() {
                        ui::print("* Supported iOS versions: 14.0 to 17.7, A13 from 16.0");
                    }
                }
                let version = ui::read_line("Enter the iOS version (eg. 10.3.3): ")?;
                self.pick_version(version.trim())
            } else if items[choice].starts_with("Latest") {
                self.pick_latest()
            } else {
                self.pick_version(items[choice].trim_start_matches("iOS "))
            };
            match picked {
                Ok(()) => {
                    self.target.tethered = tethered;
                    if tethered && self.device.usbliter8() {
                        if let Err(error) = self.pick_a12a13_base() {
                            ui::report(&error);
                            ui::pause()?;
                            continue;
                        }
                    }
                    if self.run_restore()? {
                        self.refresh()?;
                    }
                }
                Err(e) => {
                    ui::warn(&e.message);
                    ui::pause()?;
                }
            }
        }
    }

    // the window uses the marker to distinguish switches from menu cards
    fn restore_options(&mut self) -> Result<()> {
        loop {
            let custom = self.device.is_32bit();
            let jailbreak = self.opts.jailbreak;
            let cydia = self.opts.cydia;
            let hacktivation = ["iPhone1,", "iPhone2,", "iPhone3,", "iPad1,", "iPod4,"]
                .iter()
                .any(|prefix| self.device.product.starts_with(prefix));
            let debs = self.opts.debs;
            let mut switches: Vec<(&str, &mut bool)> = vec![("Skip IPSW Verification", &mut self.opts.skip_verify)];
            if custom {
                switches.push(("Jailbreak Option", &mut self.opts.jailbreak));
                if jailbreak {
                    if hacktivation {
                        switches.push(("Hacktivate Option", &mut self.opts.hacktivate));
                    }
                    switches.push(("Install Cydia", &mut self.opts.cydia));
                    switches.push(("Install Melder", &mut self.opts.melder));
                    switches.push(("Install OpenSSH", &mut self.opts.openssh));
                    if cydia {
                        switches.push(("Cydia Stashing", &mut self.opts.stashing));
                    }
                    switches.push(("Additional DEB Packages", &mut self.opts.debs));
                }
                switches.push(("Verbose Boot", &mut self.opts.verbose));
                switches.push(("Memory Option", &mut self.opts.memory));
                switches.push(("Disable Baseband Update", &mut self.opts.disable_bbupdate));
                switches.push(("Activation Records Option", &mut self.opts.activation_records));
                switches.push(("Multipatch Option", &mut self.opts.gasgauge_patch));
            } else {
                switches.push(("Skip Blob Check", &mut self.opts.skip_blob));
                switches.push(("Use Pwned DFU", &mut self.opts.use_pwndfu));
            }
            if self.platform.host == crate::platform::Host::MacOs {
                switches.push(("Keep Finder Disabled", &mut self.opts.no_finder));
            }
            let mut items: Vec<String> = switches
                .iter()
                .map(|(label, on)| format!("[{}] {}", if **on { "x" } else { " " }, ui::tr(label)))
                .collect();
            if custom {
                items.push("System Partition Size".to_string());
            }
            items.push("Go Back".to_string());
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            let device = [
                format!("{} · iOS {}", self.device.name, self.device.version),
                format!("{}: +{} MB", ui::tr("System Partition Size"), self.opts.system_partition),
            ];
            let choice = ui::select_menu("Restore Options", &device, &refs)?;
            match switches.get_mut(choice) {
                Some((_, on)) => {
                    **on = !**on;
                    crate::platform::set_keep_finder_stopped(self.opts.no_finder);
                }
                None if items[choice] == "System Partition Size" => self.ask_system_partition()?,
                None => return Ok(()),
            }
            if self.opts.debs && !debs {
                self.ask_debs_folder()?;
            }
        }
    }

    fn ask_system_partition(&mut self) -> Result<()> {
        let value = ui::read_line("Enter the additional size in MB (minimum 50, empty to cancel): ")?;
        match value.trim().parse::<u32>() {
            Ok(size) if size >= crate::options::MIN_SYSTEM_PARTITION => self.opts.system_partition = size,
            _ if value.trim().is_empty() => {}
            _ => ui::warn("The size must be a number of 50 or greater"),
        }
        Ok(())
    }

    // the switch stays off when the folder cannot be used
    fn ask_debs_folder(&mut self) -> Result<()> {
        let value = ui::read_line("Enter the path to the folder with .deb files: ")?;
        if value.trim().is_empty() {
            self.opts.debs = false;
            return Ok(());
        }
        let folder = std::path::PathBuf::from(value.trim());
        match crate::dpkg::deb_files(&folder) {
            Ok(_) => self.opts.debs_path = Some(folder),
            Err(error) => {
                ui::report(&error);
                self.opts.debs = false;
            }
        }
        Ok(())
    }

    fn pick_latest(&mut self) -> Result<()> {
        let (version, build) = self
            .device
            .latest_image()
            .ok_or_else(|| Error::new("no latest image is known for this device"))?;
        self.target = Target {
            version: version.to_string(),
            build: build.to_string(),
            signed: true,
            skip_verify: self.opts.skip_verify,
            ..Target::default()
        };
        Ok(())
    }

    fn pick_version(&mut self, version: &str) -> Result<()> {
        let (version, build, signed) = if let Some((version, build)) =
            device::ota_images(&self.device.product).iter().find(|entry| entry.0 == version)
        {
            (version.to_string(), build.to_string(), false)
        } else {
            let firmware = ipsw::firmwares(self.platform, &self.device.product)?
                .into_iter().find(|firmware| firmware.version == version)
                .ok_or_else(|| Error::new(format!("iOS {} was not found for {}", version, self.device.product)))?;
            (firmware.version, firmware.build, firmware.signed)
        };
        self.target = Target {
            version,
            build,
            signed,
            skip_verify: self.opts.skip_verify,
            ..Target::default()
        };
        Ok(())
    }

    fn pick_local_ipsw(&mut self) -> Result<()> {
        let path = ui::read_line("Enter the path to the IPSW file: ")?;
        self.target = restore::local_target(
            self.paths, &self.device.product, std::path::Path::new(path.trim()), self.opts.skip_verify,
        )?;
        self.target.signed = self.device.latest_image().is_some_and(|(version, build)| {
            self.target.version == version && self.target.build == build
        });
        Ok(())
    }

    fn run_restore(&mut self) -> Result<bool> {
        if self.target.version.is_empty() {
            return Err(Error::new("no target version was selected"));
        }
        let dumps = restore_dumps(&self.device, &self.opts)?;
        let mut review = vec![format!("{}   iOS {} ({})", ui::tr("Target"), self.target.version, self.target.build)];
        if let Some(ipsw) = &self.target.ipsw {
            review.push(format!("{}   {}", ui::tr("Selected IPSW"), ipsw.display()));
        }
        if let Some(ecid) = self.device.ecid {
            review.push(format!("ECID   {}", ecid));
        }
        if !ui::confirm_with_details("Erase all content and settings on the device?", &review, false)? {
            return Ok(false);
        }
        if self.target.ipsw.is_none() {
            restore::download_target(self.paths, self.platform, &self.device, &mut self.target).map_err(|e| {
                Error::new(format!("could not prepare the target IPSW: {}", e.message))
            })?;
        } else if !self.opts.skip_verify {
            if let Some(path) = &self.target.ipsw {
                ipsw::verify(self.paths, self.platform, &self.device.product, &self.target.build, path)?;
            }
        }
        for kind in dumps {
            actions::dump(self.paths, self.platform, self.tools, &self.device, kind)?;
        }
        if self.target.drav6 {
            self.restore_drav6()?;
        } else if self.target.tethered && self.device.usbliter8() {
            self.restore_a12a13()?;
        } else if self.target.tethered {
            self.restore_tethered()?;
        } else if self.is_apple_tv()
            && custom::jailbreak_applies(&self.device.product, &self.target.version, false, self.opts.jailbreak)
            && crate::atv::can_jailbreak_image(&self.device.product, &self.target.version)
        {
            self.restore_atv_jailbreak()?;
        } else if self.target.signed {
            restore::restore_target(self.paths, self.platform, self.tools, &self.device, &self.target)?;
        } else if self.device.proc() == 7 && self.target.version == "10.3.3" {
            custom::prepare_1033(self.paths, self.platform, self.tools, &self.device, &self.target)?;
            restore::enter_pwned(self.paths, self.platform, self.tools, &self.device)?;
            restore::prepare_pwned_recovery(self.paths, self.platform, self.tools, &self.device)?;
            let apnonce = shsh::nonce(self.tools).unwrap_or_default();
            let blob = if apnonce.is_empty() {
                shsh::save(self.paths, self.platform, self.tools, &self.device, &self.target.version, &self.target.build)?
            } else {
                shsh::save_apnonce(self.paths, self.platform, self.tools, &self.device, &self.target.version, &self.target.build, &apnonce)?
            };
            self.target.shsh = Some(blob);
            let mut extra: Vec<String> = vec!["--skip-ibec".into()];
            if self.opts.skip_blob {
                extra.push("--skip-blob".into());
            }
            if self.opts.use_pwndfu {
                extra.push("--use-pwndfu".into());
            }
            restore::restore_futurerestore(self.paths, self.platform, self.tools, &self.device, &self.target, &extra)?;
        } else if self.device.proc() > PROC_32BIT {
            let path = ui::read_line("Enter a saved SHSH path (press Enter to look it up): ")?;
            let blob = if path.trim().is_empty() {
                shsh::save(self.paths, self.platform, self.tools, &self.device, &self.target.version, &self.target.build)?
            } else {
                let path = std::path::absolute(path.trim())
                    .map_err(|e| Error::io(std::path::Path::new(path.trim()), "resolve the SHSH path", e))?;
                shsh::verify_ticket(&path)?;
                path
            };
            self.target.shsh = Some(blob);
            let mut extra: Vec<String> = Vec::new();
            if self.opts.skip_blob {
                extra.push("--skip-blob".into());
            }
            if self.opts.use_pwndfu {
                extra.push("--use-pwndfu".into());
            }
            restore::restore_futurerestore(self.paths, self.platform, self.tools, &self.device, &self.target, &extra)?;
        } else {
            let blob = shsh::save(self.paths, self.platform, self.tools, &self.device, &self.target.version, &self.target.build)?;
            self.target.shsh = Some(blob);
            // a5 and a6 restore a stock image with a saved blob through futurerestore
            let jailbreak =
                custom::jailbreak_applies(&self.device.product, &self.target.version, self.target.powder, self.opts.jailbreak);
            let changes = jailbreak || self.opts.hacktivate || self.opts.activation_records
                || self.opts.disable_bbupdate || self.opts.gasgauge_patch;
            if matches!(self.device.proc(), 5 | 6) && !changes {
                restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu)?;
                let extra = vec!["--use-pwndfu".to_string(), "--no-ibss".to_string()];
                restore::restore_futurerestore(self.paths, self.platform, self.tools, &self.device, &self.target, &extra)?;
                ui::pause()?;
                return Ok(true);
            }
            let custom = custom::build_for_device(
                self.paths, self.platform, self.tools, &self.device, &mut self.target, &self.opts,
            )?;
            if self.target.ipsw.as_ref() == Some(&custom) {
                return Err(Error::new("this restore requires a custom IPSW, but no image changes were requested"));
            }
            restore::restore_target(self.paths, self.platform, self.tools, &self.device, &self.target)?;
        }
        ui::pause()?;
        Ok(true)
    }

    fn is_apple_tv(&self) -> bool {
        self.device.product.starts_with("AppleTV2,") || self.device.product.starts_with("AppleTV3,")
    }

    // the jailbroken image restores with a saved blob from pwned dfu
    fn restore_atv_jailbreak(&mut self) -> Result<()> {
        let blob = shsh::save(self.paths, self.platform, self.tools, &self.device, &self.target.version, &self.target.build)?;
        self.target.shsh = Some(blob);
        custom::build_for_device(self.paths, self.platform, self.tools, &self.device, &mut self.target, &self.opts)?;
        restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu)?;
        restore::restore_target(self.paths, self.platform, self.tools, &self.device, &self.target)
    }

    fn drav6_menu(&mut self) -> Result<()> {
        let product = self.device.product.clone();
        let (base_version, base_build) = device::drav6_base(&product)
            .ok_or_else(|| Error::new("DRA v6 is not available for this device"))?;
        let choice = self.select("DRA v6 (any iOS)", &["Enter iOS Version", "Select Local IPSW", "Go Back"])?;
        match choice {
            0 => {
                let version = ui::read_line("Enter the iOS version (eg. 10.3.3): ")?;
                self.pick_version(version.trim())?;
            }
            1 => self.pick_local_ipsw()?,
            _ => return Ok(()),
        }
        if !device::drav6_supports(&product, &self.target.version) {
            return Err(Error::new(format!("DRA v6 does not restore {product} to iOS {}", self.target.version)));
        }
        if matches!(product.as_str(), "iPad2,2" | "iPad2,3") {
            ui::warn("This option is experimental and may have very low success rates booting.");
        }
        let prompt = format!("Enter the path to the iOS {base_version} base IPSW (press Enter to download it): ");
        let path = ui::read_line(&prompt)?;
        let base = if path.trim().is_empty() {
            restore::download_only(self.paths, self.platform, &self.device, base_version, base_build)?
        } else {
            let base = restore::local_target(self.paths, &product, std::path::Path::new(path.trim()), self.opts.skip_verify)?;
            if base.build != base_build {
                return Err(Error::new(format!(
                    "the base IPSW is iOS {} ({}), this device needs {base_version} ({base_build})",
                    base.version, base.build
                )));
            }
            let base = base.ipsw.ok_or_else(|| Error::new("no base IPSW was selected"))?;
            if !self.opts.skip_verify {
                ipsw::verify(self.paths, self.platform, &product, base_build, &base)?;
            }
            base
        };
        // a stock restore of the latest system is not a dra v6 restore
        self.target.signed = false;
        self.target.powder = true;
        self.target.drav6 = true;
        self.target.base_version = base_version.to_string();
        self.target.base_build = base_build.to_string();
        self.target.base_ipsw = Some(base);
        if self.run_restore()? {
            self.refresh()?;
        }
        Ok(())
    }

    // the base system stays signed, its blob is what the restore is authorized with
    fn restore_drav6(&mut self) -> Result<()> {
        let blob = shsh::save(
            self.paths, self.platform, self.tools, &self.device, &self.target.base_version, &self.target.base_build,
        )?;
        self.target.shsh = Some(blob);
        custom::build_for_device(self.paths, self.platform, self.tools, &self.device, &mut self.target, &self.opts)?;
        self.enter_drav6_dfu()?;
        restore::restore_target(self.paths, self.platform, self.tools, &self.device, &self.target)
    }

    fn enter_drav6_dfu(&mut self) -> Result<()> {
        if self.device.proc() == 5 {
            restore::enter_pwned(self.paths, self.platform, self.tools, &self.device)?;
        } else {
            restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu)?;
        }
        self.refresh()?;
        Ok(())
    }

    // the base is the newest signed release, its boot chain stays in the image
    fn pick_a12a13_base(&mut self) -> Result<()> {
        if !crate::a12a13::supports(&self.device.product, &self.target.version) {
            return Err(Error::new(format!(
                "a tethered restore of {} to iOS {} is not supported",
                self.device.product, self.target.version
            )));
        }
        let product = self.device.product.clone();
        let latest = ipsw::firmwares(self.platform, &product)?
            .into_iter()
            .filter(|firmware| firmware.signed)
            .max_by_key(|firmware| {
                firmware.version.split('.').map(|part| part.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>()
            })
            .ok_or_else(|| Error::new("no signed version was found for this device"))?;
        let prompt = format!("Enter the path to the iOS {} base IPSW (press Enter to download it): ", latest.version);
        let path = ui::read_line(&prompt)?;
        let base = if path.trim().is_empty() {
            restore::download_only(self.paths, self.platform, &self.device, &latest.version, &latest.build)?
        } else {
            let base = restore::local_target(self.paths, &product, std::path::Path::new(path.trim()), self.opts.skip_verify)?;
            if base.build != latest.build {
                return Err(Error::new(format!(
                    "the base IPSW is build {}, the signed one is {} ({})",
                    base.build, latest.version, latest.build
                )));
            }
            base.ipsw.ok_or_else(|| Error::new("no base IPSW was selected"))?
        };
        self.target.signed = false;
        self.target.base_version = latest.version;
        self.target.base_build = latest.build;
        self.target.base_ipsw = Some(base);
        Ok(())
    }

    fn restore_a12a13(&mut self) -> Result<()> {
        restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu)?;
        let source = self.target.ipsw.clone().ok_or_else(|| Error::new("no target IPSW was selected"))?;
        let base = self.target.base_ipsw.clone().ok_or_else(|| Error::new("no base IPSW was selected"))?;
        let custom = crate::a12a13::prepare(
            self.paths, self.platform, self.tools, &self.device,
            &crate::a12a13::Sources { target: &source, base: &base, version: &self.target.version, build: &self.target.build },
        )?;
        let boot = crate::a12a13::boot_folder(self.paths, &self.device.product, &self.target.version, &self.target.build);
        if !self.opts.pwned_recovery {
            crate::a12a13::send(self.platform, self.tools, &boot.join("iBSS.patch"))?;
        }
        restore::wait_for_mode(self.tools, Mode::Recovery, 50)?;
        self.refresh()?;
        let mut target = self.target.clone();
        target.ipsw = Some(custom);
        target.custom = None;
        if target.major() >= 16 {
            restore::restore_target(self.paths, self.platform, self.tools, &self.device, &target)?;
        } else {
            let apnonce = shsh::device_with_apnonce(self.tools)
                .ok_or_else(|| Error::new("could not read the AP nonce of the device"))?;
            let blob = shsh::save_apnonce(
                self.paths, self.platform, self.tools, &self.device,
                &self.target.base_version, &self.target.base_build, &apnonce,
            )?;
            target.shsh = Some(blob);
            let extra = vec!["--skip-cryptex".to_string(), "--skip-ibec".to_string()];
            restore::restore_futurerestore(self.paths, self.platform, self.tools, &self.device, &target, &extra)?;
        }
        ui::print(&format!("* The device boots only through Just Boot with boot_{}_{} from now on", self.target.version, self.target.build));
        Ok(())
    }

    // a tethered restore keeps the signed boot chain in nor, every later boot needs Just Boot
    fn restore_tethered(&mut self) -> Result<()> {
        if !matches!(self.device.proc(), 4..=6) {
            return Err(Error::new("tethered restores are for A4, A5 and A6 devices"));
        }
        if matches!(self.device.proc(), 5 | 6) && self.target.major() == 10 {
            return crate::kurouta::run(
                self.paths, self.platform, self.tools, &self.device, &self.target, None, self.opts.ra1n_timeout.as_deref(),
            );
        }
        let (version, build) = self
            .device
            .latest_image()
            .ok_or_else(|| Error::new("no signed version is known for this device"))?;
        let blob = shsh::save(self.paths, self.platform, self.tools, &self.device, version, build)?;
        self.target.shsh = Some(blob);
        let prepared = custom::build_for_device(
            self.paths, self.platform, self.tools, &self.device, &mut self.target, &self.opts,
        )?;
        let mut source = self.target.clone();
        source.ipsw = Some(prepared);
        let tethered = custom::prepare_tethered(self.paths, self.platform, self.tools, &self.device, &source)?;
        self.target.custom = Some(tethered);
        restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu)?;
        restore::restore_target(self.paths, self.platform, self.tools, &self.device, &self.target)?;
        ui::print(&format!("* The device boots only through Just Boot with build {} from now on", self.target.build));
        Ok(())
    }

    fn shsh_menu(&mut self) -> Result<()> {
        loop {
            let mut releases = Vec::new();
            if let Some(latest) = self.device.latest_image() {
                releases.push((format!("Latest iOS ({})", latest.0), latest));
                if self.device.mode == Mode::Normal && self.device.has_baseband() {
                    releases.push(("Latest iOS (Baseband Check)".to_string(), latest));
                }
            }
            for &(version, build) in device::ota_images(&self.device.product) {
                releases.push((format!("iOS {}", version), (version, build)));
            }
            if matches!(self.device.product.as_str(), "iPhone1,2" | "iPhone2,1" | "iPod2,1" | "iPod3,1") {
                releases.push(("iOS 4.1".to_string(), ("4.1", "8B117")));
            }
            let mut items: Vec<String> = releases.iter().map(|(label, _)| label.clone()).collect();
            items.push("Enter iOS Version".to_string());
            if self.device.mode != Mode::None {
                items.push("Onboard Blobs".to_string());
            }
            if self.device.is_32bit() {
                items.push("Cydia Blobs".to_string());
            }
            if !self.device.product.is_empty() {
                items.push("Convert Raw Dump".to_string());
            }
            items.push("Go Back".to_string());
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            let choice = self.select("Save SHSH Blobs", &refs)?;
            if items[choice] == "Go Back" {
                return Ok(());
            }
            if items[choice] == "Onboard Blobs" {
                match shsh::save_onboard(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_recovery) {
                    Ok(path) => ui::log(&format!("Onboard blobs saved at {}", path.display())),
                    Err(e) => ui::warn(&e.message),
                }
                ui::pause()?;
                continue;
            }
            if items[choice] == "Cydia Blobs" {
                match shsh::save_cydia(self.paths, self.platform, self.tools, &self.device) {
                    Ok(paths) => ui::log(&format!("Saved {} Cydia blob set(s)", paths.len())),
                    Err(e) => ui::warn(&e.message),
                }
                ui::pause()?;
                continue;
            }
            if items[choice] == "Convert Raw Dump" {
                let raw = ui::read_line("Enter the raw dump path: ")?;
                let version = ui::read_line("Enter the iOS version recorded in the dump: ")?;
                let build = ui::read_line("Enter the build recorded in the dump: ")?;
                match shsh::convert_raw(
                    self.paths, self.platform, self.tools, &self.device,
                    std::path::Path::new(raw.trim()), version.trim(), build.trim(),
                ) {
                    Ok(path) => ui::log(&format!("Converted blob saved at {}", path.display())),
                    Err(error) => ui::warn(&error.message),
                }
                ui::pause()?;
                continue;
            }
            let result = if let Some((label, (version, build))) = releases.get(choice) {
                if label.ends_with("(Baseband Check)") {
                    shsh::save_baseband(self.paths, self.platform, self.tools, &self.device, version, build)
                } else {
                    shsh::save(self.paths, self.platform, self.tools, &self.device, version, build)
                }
            } else {
                let version = ui::read_line("Enter the iOS version: ")?;
                ipsw::find_firmware(self.platform, &self.device.product, version.trim())
                    .and_then(|(version, build)| shsh::save(
                        self.paths, self.platform, self.tools, &self.device, &version, &build,
                    ))
            };
            match result {
                Ok(path) => ui::log(&format!("Blobs saved at {}", path.display())),
                Err(e) => ui::warn(&e.message),
            }
            ui::pause()?;
        }
    }

    fn app_menu(&mut self) -> Result<()> {
        loop {
            let items = [
                "Install IPA (ideviceinstaller)",
                "List User Apps",
                "List System Apps",
                "List All Apps",
                "Dump App as IPA",
                "Go Back",
            ];
            let choice = self.select("App Management", &items)?;
            let result = match items[choice] {
                "Install IPA (ideviceinstaller)" => {
                    let path = actions::choose_ipa();
                    path.and_then(|path| actions::install_ipa(self.tools, &path))
                }
                "List User Apps" => actions::list_apps(self.tools, "--user"),
                "List System Apps" => actions::list_apps(self.tools, "--system"),
                "List All Apps" => actions::list_apps(self.tools, "--all"),
                "Dump App as IPA" => actions::dump_app(self.paths, self.tools, &self.device).map(|_| ()),
                "Go Back" => return Ok(()),
                _ => Ok(()),
            };
            if let Err(e) = result {
                ui::warn(&e.message);
            }
            ui::pause()?;
        }
    }

    fn sideload_menu(&mut self) -> Result<()> {
        loop {
            let items = ["Install IPA using Plumesign", "Manage Plumesign Accounts", "Go Back"];
            let result = match self.select("Sideload IPA", &items)? {
                0 => actions::choose_ipa()
                    .and_then(|ipa| crate::plumesign::sideload(self.paths, self.platform, self.tools, &self.device, &ipa)),
                1 => {
                    self.plumesign_accounts()?;
                    continue;
                }
                _ => return Ok(()),
            };
            if let Err(error) = result {
                ui::report(&error);
            }
            ui::pause()?;
        }
    }

    fn plumesign_accounts(&self) -> Result<()> {
        loop {
            let items = ["Add Account", "Select Account", "Remove Account", "Go Back"];
            let choice = self.select("Manage Plumesign Accounts", &items)?;
            if choice > 2 {
                return Ok(());
            }
            let result = match choice {
                0 => crate::plumesign::login(self.paths, self.platform),
                _ => self.pick_account(choice == 2),
            };
            if let Err(error) = result {
                ui::report(&error);
            }
            ui::pause()?;
        }
    }

    fn pick_account(&self, remove: bool) -> Result<()> {
        let accounts = crate::plumesign::accounts(self.paths, self.platform)?;
        if accounts.is_empty() {
            return Err(Error::new("there are no saved accounts, add one first"));
        }
        let mut items: Vec<&str> = accounts.iter().map(|account| account.email.as_str()).collect();
        items.push("Go Back");
        let details: Vec<String> = accounts.iter().filter(|a| a.selected).map(|a| a.email.clone()).collect();
        let choice = ui::select_menu("Select Account", &details, &items)?;
        let Some(account) = accounts.get(choice) else {
            return Ok(());
        };
        crate::plumesign::switch(self.paths, self.platform, &account.email)?;
        if remove {
            crate::plumesign::logout(self.paths, self.platform)?;
        }
        Ok(())
    }

    fn data_menu(&mut self) -> Result<()> {
        loop {
            let mut items = vec!["Backup", "Restore", "Erase All Content and Settings", "Connect to SSH"];
            if matches!(self.device.mode, Mode::Normal | Mode::None) {
                items.extend(["Mount Device", "Mount Device (Raw File System)"]);
            }
            if self.device.mode == Mode::Normal && self.device.version_major() <= 10 {
                items.push("Cydia App Install");
            }
            if self.device.mode == Mode::Normal && self.device.version_major() >= 4 {
                items.push("Backup Encryption");
            }
            items.push("Go Back");
            if self.tools.usbmuxd_port.is_some() && self.device.mode == Mode::None {
                items.retain(|item| matches!(*item, "Connect to SSH" | "Mount Device" | "Mount Device (Raw File System)" | "Go Back"));
            }
            let choice = self.select("Data Management", &items)?;
            let result = match items[choice] {
                "Backup" => actions::backup(self.paths, self.tools, &self.device).map(|p| {
                    ui::log(&format!("Backup saved at {}", p.display()));
                }),
                "Restore" => actions::restore_backup(self.paths, self.tools),
                "Erase All Content and Settings" => actions::erase(self.tools),
                "Connect to SSH" => actions::ssh(self.paths, self.tools, &self.device),
                "Mount Device" => actions::mount_device(self.paths, self.tools, &self.device, false),
                "Mount Device (Raw File System)" => actions::mount_device(self.paths, self.tools, &self.device, true),
                "Cydia App Install" => crate::tweaks::cydia_install(self.paths, self.tools, &self.device),
                "Backup Encryption" => {
                    self.backup_encryption_menu()?;
                    continue;
                }
                "Go Back" => return Ok(()),
                _ => Ok(()),
            };
            if let Err(e) = result {
                ui::warn(&e.message);
            }
            ui::pause()?;
        }
    }

    fn backup_encryption_menu(&self) -> Result<()> {
        loop {
            let args: &[&str] = match self.select("Backup Encryption", &["Encryption On", "Encryption Off", "Change Password", "Go Back"])? {
                0 => &["-i", "encryption", "on"],
                1 => &["-i", "encryption", "off"],
                2 => &["-i", "changepw"],
                _ => return Ok(()),
            };
            if let Err(error) = self.tools.run("idevicebackup2", args) {
                ui::warn(&error.message);
            }
            ui::pause()?;
        }
    }

    fn useful_menu(&mut self) -> Result<()> {
        loop {
            let mut items: Vec<&str> = Vec::new();
            let device = &self.device;
            let normal = device.mode == Mode::Normal;
            let apple_tv = device.product.starts_with("AppleTV2,") || device.product.starts_with("AppleTV3,");
            if device.proc() != 1 && device.is_32bit() {
                if normal && device.version_major() >= 4 && device.product != "iPod2,1" {
                    items.push("Enter kDFU Mode");
                }
                items.push("Enter pwnDFU Mode");
                items.push("Clear NVRAM");
            } else if device.proc() > PROC_32BIT && (device.is_checkm8() || device.usbliter8()) {
                items.push("Enter pwnDFU Mode");
            }
            if device.proc() <= device::PROC_CHECKM8 || apple_tv {
                items.extend(["SSH Ramdisk", "Update DateTime", "Get iOS Version"]);
            }
            if crate::tweaks::has_removable_exploit(device) {
                items.extend(["Disable Exploit", "Enable Exploit"]);
            }
            if crate::tweaks::can_alloc8(device) {
                items.push("Install alloc8 Exploit");
            }
            if crate::tweaks::can_hacktivate(device) {
                items.extend(["Hacktivate Device", "Revert Hacktivation"]);
            }
            if normal {
                items.extend(["Run uicache", "Console"]);
            }
            if !device.name.starts_with("iPod nano") {
                items.push("DFU Mode Helper");
            }
            if self.platform.host == crate::platform::Host::Linux {
                items.push("Install udev Rules");
            }
            items.push("Go Back");
            let choice = self.select("Useful Utilities", &items)?;
            let result = match items[choice] {
                "Enter kDFU Mode" => restore::enter_kdfu(self.paths, self.platform, self.tools, &self.device),
                "Enter pwnDFU Mode" => restore::pwn_dfu(self.paths, self.platform, self.tools, &self.device, self.opts.pwned_dfu),
                "SSH Ramdisk" => self.ssh_ramdisk(),
                "Clear NVRAM" => actions::clear_nvram(self.paths, self.tools, &self.device),
                "DFU Mode Helper" => actions::dfu_helper(self.tools, &self.device),
                "Update DateTime" => self.on_ramdisk(|_, remote| crate::tweaks::update_datetime(remote)),
                "Get iOS Version" => self.on_ramdisk(|session, remote| {
                    let (version, build) = crate::tweaks::installed_version(remote, &session.device)?;
                    ui::log(&format!("Installed: iOS {version} ({build})"));
                    Ok(())
                }),
                "Disable Exploit" => self.on_ramdisk(|session, remote| {
                    crate::tweaks::set_exploit(session.paths, remote, &session.device, false)
                }),
                "Enable Exploit" => self.on_ramdisk(|session, remote| {
                    crate::tweaks::set_exploit(session.paths, remote, &session.device, true)
                }),
                "Install alloc8 Exploit" => crate::tweaks::alloc8(self.paths, self.platform, self.tools, &self.device),
                "Hacktivate Device" => crate::tweaks::hacktivate(self.paths, self.tools, &self.device),
                "Revert Hacktivation" => crate::tweaks::revert_hacktivate(self.paths, self.platform, self.tools, &self.device),
                "Run uicache" => actions::uicache(self.paths, self.tools, &self.device),
                "Console" => actions::console(self.tools),
                "Install udev Rules" => crate::usbmuxd::install_udev_rules(self.paths),
                "Go Back" => return Ok(()),
                _ => Ok(()),
            };
            if let Err(e) = result {
                ui::report(&e);
            }
            ui::pause()?;
            self.refresh()?;
        }
    }

    fn ssh_ramdisk(&mut self) -> Result<()> {
        let build = if self.opts.build_id.is_some() {
            self.opts.build_id.clone()
        } else {
            ui::read_line("Enter the ramdisk build ID (or press Enter for the default): ")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        self.enter_pwned()?;
        if self.device.proc() <= PROC_32BIT {
            let ramdisk = crate::ramdisk32::Ramdisk32::new(self.paths, self.platform, self.tools, &self.device, build);
            let dir = ramdisk.prepare()?;
            ramdisk.boot(&dir)?;
        } else {
            let ramdisk = crate::ramdisk::Ramdisk::new(self.paths, self.platform, self.tools, &self.device, build);
            let dir = ramdisk.prepare()?;
            ramdisk.boot(&dir)?;
        }
        ui::log("The device should now boot the SSH ramdisk");
        ui::print("* Host: 127.0.0.1, user root, password alpine, port 6414");
        Ok(())
    }

    fn on_ramdisk(&mut self, action: impl FnOnce(&mut Self, &crate::tweaks::Remote<'a>) -> Result<()>) -> Result<()> {
        self.ssh_ramdisk()?;
        let remote = crate::tweaks::Remote::open(self.paths, self.tools, "alpine".to_string())?;
        action(self, &remote)
    }

    fn misc_menu(&mut self) -> Result<()> {
        loop {
            let device = &self.device;
            let mut items: Vec<&str> = Vec::new();
            if device.mode == Mode::Normal {
                if device.serial.is_empty() {
                    items.push("Pair Device");
                } else {
                    items.push("Export Device Info");
                    if device.version_major() >= 5 {
                        items.push("Export Battery Info");
                    }
                    // ios below 4.2 ignores the diagnostics restart and shutdown requests
                    if (device.version_major(), device.version_minor()) >= (4, 2) {
                        items.extend(["Shutdown Device", "Restart Device"]);
                    }
                    items.extend(["Enter Recovery Mode", "Attempt Activation"]);
                    if !device.unactivated {
                        items.push("Deactivate Device");
                    }
                }
                items.push("Dump Activation Records");
            }
            if device.proc() > 1 && device.is_32bit() && device.has_baseband() {
                items.push("Dump Baseband");
            }
            if device.mode == Mode::Recovery {
                items.push("Exit Recovery Mode");
            }
            items.extend(["IPSW Downloader", "(Re-)Install Dependencies", "Go Back"]);
            if self.tools.usbmuxd_port.is_some() {
                items.retain(|item| matches!(*item, "Export Device Info" | "Export Battery Info" | "Pair Device" | "IPSW Downloader" | "Go Back"));
            }
            let choice = self.select("Misc Utilities", &items)?;
            let result = match items[choice] {
                "Export Device Info" => actions::export_info(self.paths, self.tools, &self.device).map(|_| ()),
                "Export Battery Info" => actions::export_battery(self.paths, self.tools, &self.device).map(|_| ()),
                "Pair Device" => restore::pair(self.tools),
                "Attempt Activation" => actions::activate(self.tools),
                "Deactivate Device" => actions::deactivate(self.tools),
                "Dump Activation Records" => {
                    actions::dump(self.paths, self.platform, self.tools, &self.device, "activation").map(|_| ())
                }
                "Dump Baseband" => actions::dump(self.paths, self.platform, self.tools, &self.device, "baseband").map(|_| ()),
                "Enter Recovery Mode" => actions::enter_recovery(self.tools, &self.device),
                "Exit Recovery Mode" => actions::exit_recovery(self.tools),
                "Shutdown Device" => actions::shutdown(self.tools),
                "Restart Device" => actions::restart(self.tools),
                "IPSW Downloader" => actions::ipsw_downloader(self.paths, self.platform, &self.device).map(|_| ()),
                "(Re-)Install Dependencies" => self.platform.install_dependencies(self.paths),
                "Go Back" => return Ok(()),
                _ => Ok(()),
            };
            if let Err(e) = result {
                ui::report(&e);
            }
            ui::pause()?;
            self.refresh()?;
        }
    }

    fn jailbreak(&mut self) -> Result<()> {
        if !self.device.is_32bit() {
            return Err(Error::new("jailbreaking through the ramdisk is only available for 32-bit devices")
                .hint("* 64-bit devices can boot the SSH ramdisk from Useful Utilities"));
        }
        ui::print("* This boots the 32-bit SSH ramdisk and prepares the untether payloads.");
        ui::print("* The original kit extracts them over SSH after the ramdisk boots.");
        if !ui::confirm("Do you want to continue?", false)? {
            return Ok(());
        }
        let build = self.opts.build_id.clone();
        if self.device.mode != Mode::Dfu {
            restore::enter_pwned(self.paths, self.platform, self.tools, &self.device)?;
            self.refresh()?;
        }
        crate::ramdisk32::jailbreak(self.paths, self.platform, self.tools, &self.device, build, &self.opts)?;
        ui::pause()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_only_requests_archives_used_by_the_device() {
        let mut device = Device { product: "iPhone3,1".into(), mode: Mode::Recovery, ..Device::default() };
        let mut opts = Options { disable_bbupdate: true, ..Options::default() };
        assert!(restore_dumps(&device, &opts).unwrap().is_empty());
        assert!(opts.disable_bbupdate);
        opts.activation_records = true;
        assert!(restore_dumps(&device, &opts).is_err());
        opts.activation_records = false;
        device.product = "iPhone5,2".into();
        device.mode = Mode::Dfu;
        assert!(restore_dumps(&device, &opts).is_err());
        device.mode = Mode::Normal;
        assert_eq!(restore_dumps(&device, &opts).unwrap(), ["baseband"]);
        opts.activation_records = true;
        assert_eq!(restore_dumps(&device, &opts).unwrap(), ["baseband", "activation"]);
        opts.dead_bb = true;
        assert_eq!(restore_dumps(&device, &opts).unwrap(), ["activation"]);
        opts.activation_records = false;
        assert!(restore_dumps(&device, &opts).unwrap().is_empty());
    }
}
