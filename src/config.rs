use crate::error::{Error, Result};
use std::env;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub resources: PathBuf,
    pub saved: PathBuf,
    pub tmp: PathBuf,
}

impl Paths {
    pub fn discover() -> Result<Self> {
        let assets = match env::var_os("RIK_ROOT") {
            Some(value) => PathBuf::from(value),
            None => detect_assets()?,
        };
        #[cfg(not(windows))]
        let resolved = assets.canonicalize();
        // older windows helpers cannot open paths with the verbatim prefix
        #[cfg(windows)]
        let resolved = std::path::absolute(&assets);
        let assets = resolved
            .map_err(|e| Error::io(&assets, "resolve the project root", e))?;
        // a read-only install and a macOS app bundle need a separate writable root
        let root = if env::var_os("RIK_ROOT").is_some() || is_workspace(&assets) {
            assets.clone()
        } else {
            let data = user_data_dir()?;
            crate::fs::create_dir(&data)?;
            data
        };
        let bin = env_path("RIK_BIN", assets.join("bin"));
        #[cfg(windows)]
        let bin = std::path::absolute(&bin).map_err(|e| Error::io(&bin, "resolve the tools directory", e))?;
        let resources = env_path("RIK_RESOURCES", assets.join("resources"));
        let saved = env_path("RIK_SAVED", root.join("saved"));
        let tmp = env_path("RIK_TMP", root.join(format!("tmp{}", std::process::id())));
        if !resources.is_dir() {
            return Err(Error::new(format!(
                "the resources folder cannot be found at {}",
                resources.display()
            ))
            .hint("* Set RIK_RESOURCES to the folder that holds resources/ and try again"));
        }
        Ok(Self { root, bin, resources, saved, tmp })
    }

    pub fn ensure_layout(&self) -> Result<()> {
        for dir in [&self.saved, &self.saved.join("baseband"), &self.saved.join("shsh"), &self.tmp] {
            crate::fs::create_dir(dir)?;
        }
        Ok(())
    }

    pub fn resource(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.resources.join(rel)
    }
}

fn env_path(name: &str, default: PathBuf) -> PathBuf {
    env::var_os(name).map(PathBuf::from).unwrap_or(default)
}

fn detect_assets() -> Result<PathBuf> {
    let cwd = env::current_dir().map_err(|e| Error::new(format!("cannot read the current directory: {}", e)))?;
    // any project may have a resources folder, the ssh config marks ours
    let ours = |dir: &Path| dir.join("resources/ssh_config").is_file();
    if ours(&cwd) {
        return Ok(cwd);
    }
    let exe = env::current_exe().map_err(|e| Error::new(format!("cannot locate the executable: {}", e)))?;
    #[cfg(not(windows))]
    let exe = exe.canonicalize().unwrap_or(exe);
    if let Some(dir) = exe.parent() {
        // next to the binary in the archives, Contents/Resources in a macOS app, share/ in a prefix
        for candidate in [dir.to_path_buf(), dir.join("../Resources"), dir.join("../share/rust-ios-kit")] {
            if ours(&candidate) {
                return Ok(candidate);
            }
        }
    }
    Err(Error::new("the resources folder cannot be found")
        .hint("* Run rik from the project folder, or set RIK_ROOT to the folder that holds resources/"))
}

fn is_workspace(dir: &Path) -> bool {
    if dir.components().any(|part| part.as_os_str().to_string_lossy().ends_with(".app")) {
        return false;
    }
    let probe = dir.join(format!(".write-probe-{}", std::process::id()));
    let writable = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
    if writable {
        let _ = std::fs::remove_file(&probe);
    }
    writable
}

fn user_data_dir() -> Result<PathBuf> {
    let var = |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    base.map(|base| base.join("rust-ios-kit"))
        .ok_or_else(|| Error::new("no user data folder is known, set RIK_ROOT"))
}
