// walks the real menus through a scripted frontend, the same way the window drives them
use rik::device::Device;
use rik::error::{Error, Result};
use rik::frontend::{self, Frontend, Level};
use rik::shell::CommandSpec;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Script {
    answers: Mutex<VecDeque<&'static str>>,
    menus: Mutex<Vec<(String, Vec<String>)>>,
    commands: Mutex<Vec<CommandSpec>>,
    errors: Mutex<Vec<String>>,
}

impl Script {
    fn next(&self) -> Result<&'static str> {
        self.answers.lock().unwrap().pop_front().ok_or_else(|| Error::new("Quit"))
    }
}

impl Frontend for Script {
    fn line(&self, level: Level, text: &str) {
        if level == Level::Error {
            self.errors.lock().unwrap().push(text.to_string());
        }
    }

    fn menu(&self, title: &str, _status: &[String], options: &[&str]) -> Result<usize> {
        self.menus.lock().unwrap().push((title.to_string(), options.iter().map(|o| o.to_string()).collect()));
        let wanted = self.next()?;
        options
            .iter()
            .position(|option| *option == wanted)
            .ok_or_else(|| Error::new(format!("{title} has no entry {wanted}: {options:?}")))
    }

    fn confirm(&self, _prompt: &str, _details: &[String], _default: bool) -> Result<bool> {
        Ok(self.next()? == "yes")
    }

    fn ask(&self, _prompt: &str, _secret: bool) -> Result<String> {
        match self.next()? {
            "cancel" => Err(Error::new("Action canceled")),
            answer => Ok(answer.to_string()),
        }
    }

    fn pause(&self) -> Result<()> {
        Ok(())
    }

    fn device(&self, _device: &Device) {}
    fn countdown(&self, _text: &str, _left: u32, _total: u32) {}

    fn run(&self, command: &CommandSpec) -> Result<i32> {
        self.commands.lock().unwrap().push(command.clone());
        Ok(0)
    }

    fn cancelled(&self) -> bool {
        false
    }

    fn quitting(&self) -> bool {
        self.answers.lock().unwrap().is_empty()
    }
}

// one test, the frontend can be installed only once in a process
#[test]
fn menus_without_a_device() {
    let dir = std::env::temp_dir().join(format!("rik-menus-{}", std::process::id()));
    std::env::set_var("RIK_ROOT", env!("CARGO_MANIFEST_DIR"));
    std::env::set_var("RIK_SAVED", dir.join("saved"));

    let script = Arc::new(Script::default());
    script.answers.lock().unwrap().extend([
        "Save SHSH Blobs",
        // a canceled question must come back to the menus, not end the program
        "Enter iOS Version",
        "cancel",
        "Misc Utilities",
        "Go Back",
        "Data Management",
        "Go Back",
        "Exit",
    ]);
    assert!(frontend::install(script.clone()));

    let args = ["--no-device", "--device=iPhone5,2", "--ecid=1234"].map(String::from).to_vec();
    rik::app::run(rik::options::parse(args).unwrap()).unwrap();

    let menus = script.menus.lock().unwrap();
    let titles: Vec<&str> = menus.iter().map(|(title, _)| title.as_str()).collect();
    assert_eq!(titles, ["Main Menu", "Save SHSH Blobs", "Main Menu", "Misc Utilities", "Main Menu", "Data Management", "Main Menu"]);
    let main = &menus[0].1;
    assert!(main.iter().any(|item| item == "Save SHSH Blobs"));
    // nothing that needs a connected device is offered
    for hidden in ["Restore/Downgrade", "Jailbreak Device", "Sideload IPA", "Useful Utilities", "Pair Device"] {
        assert!(!main.iter().any(|item| item == hidden), "{hidden} is offered without a device");
    }
    assert!(menus[1].1.iter().any(|item| item == "Latest iOS (10.3.4)"));
    assert_eq!(*script.errors.lock().unwrap(), ["Action canceled"]);
    assert!(script.answers.lock().unwrap().is_empty());
    assert!(script.commands.lock().unwrap().is_empty());
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp{}", std::process::id()));
    assert!(!scratch.exists(), "the scratch folder stays behind");
    assert!(dir.join("saved/iPhone5,2").is_dir());
    drop(menus);

    #[cfg(unix)]
    {
        use std::{env, fs, os::unix::fs::PermissionsExt};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let sshfs = dir.join("sshfs");
        fs::write(&sshfs, b"#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&sshfs, fs::Permissions::from_mode(0o755)).unwrap();
        env::set_var("RIK_ROOT", &dir);
        env::set_var("RIK_RESOURCES", root.join("resources"));
        env::set_var("RIK_BIN", root.join("bin"));
        let path = env::var_os("PATH").unwrap();
        env::set_var("PATH", env::join_paths(std::iter::once(dir.clone()).chain(env::split_paths(&path))).unwrap());
        script.answers.lock().unwrap().extend([
            "Data Management", "Mount Device", "2001:db8::1", "Go Back", "Exit",
        ]);
        rik::app::run(rik::options::parse(vec!["--no-device".into()]).unwrap()).unwrap();
        let commands = script.commands.lock().unwrap();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].program, sshfs);
        assert_eq!(commands[0].args, ["-f", "-p", "22", "root@[2001:db8::1]:/var/mobile/Media",
            dir.canonicalize().unwrap().join("mount").to_str().unwrap()]);
        drop(commands);

        let platform = rik::platform::Platform::detect().unwrap();
        let bin = dir.join("bin");
        env::set_var("RIK_BIN", &bin);
        let helpers = match platform.host {
            rik::platform::Host::Linux => bin.join("linux").join(&platform.arch),
            _ => bin.join("macos"),
        };
        fs::create_dir_all(&helpers).unwrap();
        // an msys2 aria2c on PATH may need an OpenSSL provider outside the zip
        let mut windows = platform.clone();
        windows.host = rik::platform::Host::Windows;
        let paths = rik::config::Paths::discover().unwrap();
        let bundled = windows.tool_dir(&paths).unwrap().join("aria2c.exe");
        fs::create_dir_all(bundled.parent().unwrap()).unwrap();
        fs::copy(&sshfs, &bundled).unwrap();
        fs::copy(&sshfs, dir.join("aria2c")).unwrap();
        let dest = dir.join("test download.ipsw");
        assert!(rik::ipsw::download(&paths, &windows, "http://127.0.0.1/test", &dest).is_err());
        assert_eq!(script.commands.lock().unwrap().pop().unwrap().program, bundled);

        // stop before the erase prompt when a required archive cannot be read
        paths.ensure_layout().unwrap();
        let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
        let device = Device {
            product: "iPhone3,1".into(),
            mode: rik::device::Mode::Recovery,
            ..Device::default()
        };
        let options = rik::options::parse(vec!["--lang=en".into(), "--ipsw-actrec=1".into()]).unwrap();
        script.answers.lock().unwrap().extend(["Restore/Downgrade", "Latest iOS (7.1.2)", "Exit"]);
        rik::ui::set_language(options.language);
        rik::menu::run(&paths, &platform, &tools, device, &options).unwrap();
        let errors = script.errors.lock().unwrap();
        let last = errors.last().unwrap();
        assert!(last.contains("Activation Records Option") && last.contains("OpenSSH"));
        assert!(!last.contains("Disable Baseband Update"));
        drop(errors);

        // a cancelled folder prompt leaves the switch off, a small partition size is kept out
        script.menus.lock().unwrap().clear();
        script.answers.lock().unwrap().extend([
            "Restore/Downgrade", "Restore Options", "System Partition Size", "600",
            "System Partition Size", "10", "[ ] Additional DEB Packages", "", "Go Back", "Go Back", "Exit",
        ]);
        let options = rik::options::parse(vec!["--lang=en".into()]).unwrap();
        let device = Device { product: "iPhone3,1".into(), mode: rik::device::Mode::Recovery, ..Device::default() };
        rik::menu::run(&paths, &platform, &tools, device, &options).unwrap();
        assert!(script.answers.lock().unwrap().is_empty());
        let menus = script.menus.lock().unwrap();
        let last = menus.iter().rev().find(|menu| menu.0 == "Restore Options").unwrap();
        assert!(last.1.iter().any(|item| item == "[ ] Additional DEB Packages"));
        drop(menus);

        let info = helpers.join("ideviceinfo");
        fs::write(&info, r#"#!/usr/bin/env bash
set -euo pipefail
[[ $USBMUXD_SOCKET_ADDRESS == 127.0.0.1:19999 ]]
printf '%s\n' 'ProductType: iPhone5,2' 'ProductVersion: 10.3.4' 'HardwareModel: N42AP' \
    'BuildVersion: 14G61' 'UniqueDeviceID: test-id' 'UniqueChipID: 1234' 'SerialNumber: test'
"#).unwrap();
        fs::write(helpers.join("idevicepair"), "#!/bin/sh\nexit 1\n").unwrap();
        script.menus.lock().unwrap().clear();
        script.answers.lock().unwrap().extend(["Pair Device", "Misc Utilities", "Go Back", "Exit"]);
        let opts = rik::options::parse(vec!["--usbmuxd-port=19999".into()]).unwrap();
        rik::app::run(opts.clone()).unwrap();
        let commands = script.commands.lock().unwrap();
        let pair = commands.last().unwrap();
        assert_eq!(pair.program, helpers.join("idevicepair"));
        assert!(pair.env.iter().any(|(k, v)| k == "USBMUXD_SOCKET_ADDRESS" && v == "127.0.0.1:19999"));
        drop(commands);
        let menus = script.menus.lock().unwrap();
        assert!(menus[0].1.iter().any(|item| item == "Data Management"));
        assert!(!menus[0].1.iter().any(|item| item == "Restore/Downgrade"));
        assert!(!menus[1].1.iter().any(|item| item == "Enter Recovery Mode"));
        drop(menus);

        fs::write(info, "#!/bin/sh\nexit 1\n").unwrap();
        fs::write(helpers.join("idevice_id"), "#!/bin/sh\nexit 0\n").unwrap();
        let marker = dir.join("queried-recovery");
        fs::write(helpers.join("irecovery"), "#!/usr/bin/env bash\nset -euo pipefail\ntouch \"$RIK_ROOT/queried-recovery\"\n").unwrap();
        script.answers.lock().unwrap().push_back("Exit");
        rik::app::run(opts).unwrap();
        assert!(!marker.exists());
        assert_eq!(script.errors.lock().unwrap().last().unwrap(), "no device on usbmuxd port 19999");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
