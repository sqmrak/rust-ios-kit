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
        Err(Error::new(format!("a menu walk must not run {}", command.display())))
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
    rik::app::run(rik::cli::parse(args).unwrap()).unwrap();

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
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp{}", std::process::id()));
    assert!(!scratch.exists(), "the scratch folder stays behind");
    assert!(dir.join("saved/iPhone5,2").is_dir());
    std::fs::remove_dir_all(dir).unwrap();
}
