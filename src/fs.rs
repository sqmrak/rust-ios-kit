use crate::error::{Context, Error, Result};
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Command, Stdio};

pub fn create_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|e| Error::io(path, "create the directory", e))
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| Error::io(path, "read the file", e))
}

pub fn read_string(path: &Path) -> Result<String> {
    let bytes = read(path)?;
    String::from_utf8(bytes).map_err(|_| Error::new(format!("{}: the file is not utf-8", path.display())))
}

pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_dir(parent)?;
    }
    fs::write(path, bytes).map_err(|e| Error::io(path, "write the file", e))
}

pub fn write_string(path: &Path, text: &str) -> Result<()> {
    write(path, text.as_bytes())
}

pub fn copy(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        create_dir(parent)?;
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| Error::io(to, &format!("copy {} to it", from.display()), e))
}

pub fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(path, "remove the file", e)),
    }
}

pub fn remove_dir(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(path, "remove the directory", e)),
    }
}

pub fn is_file(path: &Path) -> bool {
    path.is_file()
}

pub fn size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

pub fn list_dir(path: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(path).map_err(|e| Error::io(path, "read the directory", e))? {
        out.push(entry.map_err(|e| Error::io(path, "read a directory entry", e))?.path());
    }
    out.sort();
    Ok(out)
}

#[cfg(not(windows))]
pub fn sha1(path: &Path) -> Result<String> {
    digest(path, 1)
}

#[cfg(not(windows))]
pub fn sha256(path: &Path) -> Result<String> {
    digest(path, 256)
}

#[cfg(not(windows))]
fn digest(path: &Path, bits: u32) -> Result<String> {
    let linux = if bits == 1 { "sha1sum" } else { "sha256sum" };
    let program = if cfg!(target_os = "macos") { "shasum" } else { linux };
    let mut cmd = Command::new(program);
    if cfg!(target_os = "macos") {
        cmd.arg("-a").arg(bits.to_string());
    }
    // stdin keeps filenames out of option parsing and checksum output
    let file = fs::File::open(path).map_err(|e| Error::io(path, "open the file for hashing", e))?;
    let out = cmd
        .stdin(Stdio::from(file))
        .output()
        .map_err(|e| Error::new(format!("cannot run {}: {}", program, e)))?;
    if !out.status.success() {
        return Err(Error::new(format!(
            "{} failed on {}: {}",
            program,
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace()
        .next()
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| Error::new(format!("{} printed no digest for {}", program, path.display())))
}

#[cfg(windows)]
pub fn sha1(path: &Path) -> Result<String> {
    digest(path, "SHA1", 40)
}

#[cfg(windows)]
pub fn sha256(path: &Path) -> Result<String> {
    digest(path, "SHA256", 64)
}

#[cfg(windows)]
fn digest(path: &Path, algorithm: &str, length: usize) -> Result<String> {
    let path = std::path::absolute(path).map_err(|e| Error::io(path, "resolve the file", e))?;
    let output = crate::shell::CommandSpec::new("certutil.exe")
        .arg("-hashfile")
        .arg(&path)
        .arg(algorithm)
        .run_capture()?;
    // certutil localizes its messages, so parse only the digest line
    String::from_utf8_lossy(&output)
        .lines()
        .find_map(|line| {
            let hash: String = line.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            (hash.len() == length && hash.bytes().all(|c| c.is_ascii_hexdigit()))
                .then(|| hash.to_ascii_lowercase())
        })
        .ok_or_else(|| Error::new(format!("certutil printed no {algorithm} digest for {}", path.display())))
}

pub fn verify_sha1(path: &Path, expected: &str) -> Result<()> {
    let got = sha1(path)?;
    if !got.eq_ignore_ascii_case(expected) {
        return Err(Error::new(format!(
            "verifying {} failed: expected sha1 {}, got {}",
            path.display(),
            expected,
            got
        ))
        .hint("* The file may be corrupted or incomplete; download it again"));
    }
    Ok(())
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub fn read_to_string_lossy(path: &Path) -> Result<String> {
    let bytes = read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn ensure_file(path: &Path) -> Result<()> {
    if path.is_file() {
        Ok(())
    } else {
        Err(Error::new(format!("required file is missing: {}", path.display())))
    }
}

pub fn temp_name(prefix: &str, suffix: &str) -> String {
    format!("{}{}{}", prefix, std::process::id(), suffix)
}

// a path under the run directory, without allowing a name from the network to escape it
pub fn safe_join(root: &Path, name: &str) -> Result<PathBuf> {
    let candidate = Path::new(name);
    // a rooted path or drive prefix can replace the base on windows
    let drive = name.as_bytes().get(1) == Some(&b':') && name.as_bytes()[0].is_ascii_alphabetic();
    if drive || name.starts_with(['/', '\\']) || name.split(['/', '\\']).any(|part| part == "..") {
        return Err(Error::new(format!("refusing unsafe path {}", name)));
    }
    Ok(root.join(candidate))
}

pub fn read_first_line(path: &Path) -> Result<String> {
    let text = read_string(path)?;
    Ok(text.lines().next().unwrap_or("").trim().to_string())
}

pub fn trim_file(path: &Path) -> Result<String> {
    read_string(path)
        .map(|s| s.trim().to_string())
        .context(|| format!("cannot read {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_known_bytes() {
        let dir = std::env::temp_dir().join(format!("rik-sha-{}", std::process::id()));
        create_dir(&dir).unwrap();
        let path = dir.join("x");
        write(&path, b"abc").unwrap();
        assert_eq!(sha1(&path).unwrap(), "a9993e364706816aba3e25717850c26c9cd0d89d");
        verify_sha1(&path, "a9993e364706816aba3e25717850c26c9cd0d89d").unwrap();
        assert!(verify_sha1(&path, "0000000000000000000000000000000000000000").is_err());
        remove_dir(&dir).unwrap();
    }

    #[test]
    fn refuses_parent_paths() {
        let root = Path::new("root");
        for name in ["../x", "/etc/passwd", r"\Windows", r"x\..\y", r"C:\tmp", "C:tmp", r"\\host\share"] {
            assert!(safe_join(root, name).is_err(), "{name}");
        }
        assert_eq!(safe_join(root, "x/y").unwrap(), root.join("x/y"));
    }
}
