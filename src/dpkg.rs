// the dpkg database and the extra packages a jailbroken image starts with
use crate::error::{Error, Result};
use crate::fs;
use crate::shell::CommandSpec;
use std::path::Path;

const STATUS: &str = "private/var/lib/dpkg/status";
const AUTOINSTALL: &str = "private/var/root/Media/Cydia/AutoInstall";

#[derive(Debug, Clone, Copy, Default)]
pub struct Managers {
    pub cydia: bool,
    pub melder: bool,
    // ios 9 and 8.3 keep the entry of patcyh, older jailbreaks drop it
    pub remove_patcyh: bool,
}

// drops the entries of the package managers from the status file of the bootstrap and adds the
// ones that are really installed
pub fn filter_status(status: &str, managers: Managers) -> String {
    let mut out = String::new();
    for paragraph in status.split("\n\n").map(|text| text.trim_matches('\n')) {
        let package = paragraph.lines().find_map(|line| line.strip_prefix("Package:")).map(str::trim);
        let removed = matches!(package, Some("cydia-lproj" | "cydia" | "com.koutsie.melder"))
            || (managers.remove_patcyh && package == Some("com.saurik.patcyh"));
        if paragraph.is_empty() || removed {
            continue;
        }
        out.push_str(paragraph);
        out.push_str("\n\n");
    }
    out
}

// writes status.tar to dest. resources is the jailbreak folder, bootstrap the archive with the
// status file the image starts from
pub fn status_tar(resources: &Path, bootstrap: &Path, dest: &Path, managers: Managers) -> Result<()> {
    fs::ensure_file(bootstrap)?;
    // gnu tar and bsdtar both find the compression by themselves
    let bytes = CommandSpec::new("tar").arg("-xOf").arg(bootstrap).arg(format!("./{STATUS}")).run_capture()?;
    let original = String::from_utf8(bytes).map_err(|_| Error::new("the dpkg status of the bootstrap is not text"))?;
    if original.trim().is_empty() {
        return Err(Error::new("the bootstrap has no dpkg status"));
    }
    let mut status = filter_status(&original, managers);
    for (wanted, name) in [(managers.cydia, "cydia.status"), (managers.melder, "melder.status")] {
        if wanted {
            status.push_str(fs::read_string(&resources.join(name))?.trim_end());
            status.push_str("\n\n");
        }
    }
    write_tar(dest, &[(STATUS, status.into_bytes())])
}

pub fn deb_files(folder: &Path) -> Result<Vec<std::path::PathBuf>> {
    let found: Vec<_> = fs::list_dir(folder)?
        .into_iter()
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "deb"))
        .collect();
    if found.is_empty() {
        return Err(Error::new(format!("there is no .deb file in {}", folder.display())));
    }
    Ok(found)
}

// cydia installs everything from this folder on its first start
pub fn debs_tar(folder: &Path, dest: &Path) -> Result<()> {
    let mut entries = Vec::new();
    for deb in deb_files(folder)? {
        entries.push((format!("{AUTOINSTALL}/{}", fs::file_name(&deb)), fs::read(&deb)?));
    }
    let entries: Vec<(&str, Vec<u8>)> = entries.iter().map(|(name, data)| (name.as_str(), data.clone())).collect();
    write_tar(dest, &entries)
}

// a plain ustar archive owned by root, host tar programs disagree on how to set the owner
fn write_tar(dest: &Path, files: &[(&str, Vec<u8>)]) -> Result<()> {
    let mut out = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    for (name, data) in files {
        for (at, _) in name.match_indices('/') {
            let folder = name[..=at].to_string();
            if !folders.contains(&folder) {
                header(&mut out, &folder, 0, b'5', 0o755)?;
                folders.push(folder);
            }
        }
        header(&mut out, name, data.len() as u64, b'0', 0o644)?;
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    fs::write(dest, &out)
}

fn header(out: &mut Vec<u8>, name: &str, size: u64, kind: u8, mode: u32) -> Result<()> {
    let name = format!("./{name}");
    if name.len() > 100 || size >= 1 << 33 {
        return Err(Error::new(format!("{name} does not fit into the archive")));
    }
    let mut block = [0u8; 512];
    block[..name.len()].copy_from_slice(name.as_bytes());
    let mut field = |at: usize, text: String| block[at..at + text.len()].copy_from_slice(text.as_bytes());
    field(100, format!("{mode:07o}"));
    field(108, "0000000".into());
    field(116, "0000000".into());
    field(124, format!("{size:011o}"));
    field(136, "00000000000".into());
    field(148, "        ".into());
    field(257, "ustar".into());
    field(263, "00".into());
    block[156] = kind;
    let sum: u32 = block.iter().map(|&byte| u32::from(byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    out.extend_from_slice(&block);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Package: cydia\nVersion: 1\n\nPackage: bash\nVersion: 2\n\nPackage: com.saurik.patcyh\n\nPackage: cydia-lproj\n";

    #[test]
    fn managers_leave_the_status_of_the_bootstrap() {
        let kept = filter_status(SAMPLE, Managers::default());
        assert_eq!(kept, "Package: bash\nVersion: 2\n\nPackage: com.saurik.patcyh\n\n");
        let without = filter_status(SAMPLE, Managers { remove_patcyh: true, ..Managers::default() });
        assert_eq!(without, "Package: bash\nVersion: 2\n\n");
    }

    #[test]
    fn the_archive_is_read_by_the_host_tar() {
        let dir = std::env::temp_dir().join(format!("rik-dpkg-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let tar = dir.join("a.tar");
        write_tar(&tar, &[(STATUS, b"Package: bash\n".to_vec())]).unwrap();
        let text = CommandSpec::new("tar").arg("-xOf").arg(&tar).arg(format!("./{STATUS}")).run_capture().unwrap();
        assert_eq!(text, b"Package: bash\n");
        fs::remove_dir(&dir).unwrap();
    }
}
