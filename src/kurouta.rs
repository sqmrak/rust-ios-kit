use crate::config::Paths;
use crate::device::{Device, Mode};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::platform::{Host, Platform};
use crate::restore::{self, Target};
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::path::PathBuf;

// each host archive has its own SHA1 for the pinned kurouta dori release
const LINUX_AMD64: (&str, &str) = (
    "https://sep.lol/files/legacypreviews/v1.0.2/37daa814d98a38640813527be6c82ec1ee0561923b543c2290a0d519e9b2e7f7b73147a26e38d7f8a849fd70e0713125/kurouta_dori_v1.0.2_75aab959_linux-amd64.tar.gz",
    "6d801a59979c64ff73015a8bfc950518dc043525",
);
const LINUX_ARM64: (&str, &str) = (
    "https://sep.lol/files/legacypreviews/v1.0.2/e04e9d27bcb8339e2e876ad92cc751b1e679b1ce91d2807b13ff1bc820d97349ee5ce5d1c58e61ec062e1a6b7bc2b726/kurouta_dori_v1.0.2_75aab959_linux-arm64.tar.gz",
    "1dea1e3e5c7ca921ea6f6380ed0261d9c36a0165",
);
const MACOS: (&str, &str) = (
    "https://sep.lol/files/legacypreviews/v1.0.2/a3ad4e6e525393239b3ac4ad58499f25a336b03b97cba6fba4f3a273c8505653548f2c7ad37fc18b1e69e0fddb5b73a3/kurouta_dori_v1.0.2_75aab959_legacymacosx.tar.gz",
    "61d3d964d194fd9a2084045c3cd95dc3e7920015",
);

pub fn prepare(paths: &Paths, platform: &Platform) -> Result<PathBuf> {
    let (url, sha1) = match platform.host {
        Host::Linux if platform.arch == "arm64" => LINUX_ARM64,
        Host::Linux => LINUX_AMD64,
        Host::MacOs => MACOS,
        Host::Windows => return Err(Error::new("kurouta dori is not available on Windows")),
    };
    let name = if platform.host == Host::Linux {
        format!("kuroutadori_{}-{}", platform.generator(), platform.arch)
    } else {
        format!("kuroutadori_{}", platform.generator())
    };
    let dir = paths.saved.join(&name);
    if dir.join("bin/litera1n").is_file() && fs::read_first_line(&dir.join("sha1check")).unwrap_or_default() == sha1 {
        return Ok(dir);
    }
    fs::remove_dir(&dir)?;
    let archive = paths.saved.join("kuroutadori.tar.gz");
    ipsw::download(paths, platform, url, &archive)?;
    fs::verify_sha1(&archive, sha1)?;
    fs::create_dir(&dir)?;
    CommandSpec::new("tar")
        .args(["-xf"])
        .arg(&archive)
        .args(["-C"])
        .arg(&dir)
        .run_streamed()?;
    fs::write_string(&dir.join("sha1check"), &format!("{}\n", sha1))?;
    if !dir.join("bin/litera1n").is_file() {
        return Err(Error::new("kurouta dori has no bin/litera1n"));
    }
    Ok(dir)
}

pub fn run(
    paths: &Paths,
    platform: &Platform,
    tools: &Toolbox,
    device: &Device,
    target: &Target,
    shsh: Option<&std::path::Path>,
    timeout: Option<&str>,
) -> Result<()> {
    if device.proc() != 5 && device.proc() != 6 {
        return Err(Error::new("kurouta dori is for a5 and a6 devices"));
    }
    let dir = prepare(paths, platform)?;
    let ipsw = target
        .ipsw
        .as_ref()
        .ok_or_else(|| Error::new("the target IPSW is missing"))?;
    if device.mode != Mode::Dfu {
        restore::enter_pwned(paths, platform, tools, device)?;
    }
    let mut litera = tools.wrap(CommandSpec::new(dir.join("bin/litera1n"))).arg("-D");
    if let Some(timeout) = timeout {
        litera = litera.env("RA1N_ABORT_TIMEOUT", timeout);
    }
    let mut pwned = false;
    for attempt in 1..=3 {
        crate::ui::log(&format!("Running litera1n, attempt {}", attempt));
        let _ = litera.clone().run_streamed();
        let text = tools.irecovery(&["-q"]).unwrap_or_default();
        let fields = crate::device::parse_fields(&text);
        if crate::device::field(&fields, "PWND") == Some("yolo") {
            pwned = true;
            break;
        }
    }
    if !pwned {
        return Err(Error::new("litera1n did not leave the device pwned")
            .hint("* Check the USB connection and try again"));
    }
    let mut args: Vec<String> = Vec::new();
    if target.tethered {
        args.push("-o".into());
    } else if let Some(shsh) = shsh {
        args.push("-w".into());
        args.push("--load-shsh".into());
        args.push(shsh.display().to_string());
    }
    args.push("-y".into());
    args.push(ipsw.display().to_string());
    let mut command = tools.wrap(CommandSpec::new(dir.join("bin/turdus_merula")));
    for arg in &args {
        command = command.arg(arg);
    }
    crate::ui::log(&format!("Running turdus_merula: {}", command.display()));
    command.run_streamed()
}
