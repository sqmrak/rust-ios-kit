// img3 containers are handled by reimagine, boot loaders are patched by kairos
use crate::error::{Error, Result};
use crate::fs;
use crate::keys::Key;
use crate::shell::CommandSpec;
use crate::tools::Toolbox;
use std::io::Read;
use std::path::Path;

fn command(tools: &Toolbox, name: &str, work: &Path) -> Result<CommandSpec> {
    Ok(tools.command(name)?.cwd(work))
}

// a4 images are encrypted with the gid key that reimagine holds for the iphone 4, ipad 1 and
// ipod touch 4, everything else takes the key of the firmware
fn gid_key(product: &str) -> bool {
    product.starts_with("iPhone3,") || matches!(product, "iPad1,1" | "iPod4,1")
}

fn is_img3(path: &Path) -> Result<bool> {
    let mut magic = [0u8; 4];
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, "open the image", e))?;
    Ok(file.read_exact(&mut magic).is_ok() && &magic == b"3gmI")
}

fn key_args(product: &str, key: Option<&Key>) -> Vec<String> {
    let Some(key) = key else { return Vec::new() };
    if key.iv.is_empty() || key.key.is_empty() {
        return Vec::new();
    }
    if gid_key(product) {
        return vec!["--8930-gid".into()];
    }
    vec!["-iv".into(), key.iv.clone(), "-k".into(), key.key.clone()]
}

pub fn decrypt_args(tools: &Toolbox, product: &str, source: &Path, key: Option<&Key>, work: &Path) -> Result<Vec<String>> {
    if is_img3(&work.join(source))? {
        // an image without a kbag is not encrypted, whatever the key page says
        let kbags = command(tools, "reimagine", work)?.arg(source).arg("-b").run_capture_allow_fail()?;
        if !kbags.status.success() {
            return Ok(Vec::new());
        }
        if gid_key(product) {
            return Ok(vec!["--8930-gid".into()]);
        }
    }
    Ok(key_args(product, key))
}

// how much of the container is taken off
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unpack {
    // the image stays an img3 with a decrypted payload
    Decrypt,
    // the bare payload
    Payload,
    // the bare payload of a compressed kernelcache
    Kernel,
}

#[allow(clippy::too_many_arguments)]
pub fn unpack(
    tools: &Toolbox,
    product: &str,
    source: &Path,
    dest: &Path,
    key: Option<&Key>,
    kind: Unpack,
    work: &Path,
) -> Result<()> {
    let args = decrypt_args(tools, product, source, key, work)?;
    let mut run = command(tools, "reimagine", work)?.arg(source).arg(dest).args(&args);
    if kind == Unpack::Kernel {
        run = run.arg("-x");
    }
    if kind != Unpack::Decrypt {
        run = run.arg("-r");
    }
    run.run_streamed()?;
    written(&work.join(dest))
}

// puts a payload back into the container of the template
pub fn pack(tools: &Toolbox, source: &Path, dest: &Path, template: &Path, work: &Path) -> Result<()> {
    command(tools, "reimagine", work)?.arg(source).arg(dest).arg("-t").arg(template).run_streamed()?;
    written(&work.join(dest))
}

// the template alone leaves a kernel uncompressed
pub fn pack_kernel(tools: &Toolbox, source: &Path, dest: &Path, template: &Path, work: &Path) -> Result<()> {
    let raw = dest.with_extension("uncompressed");
    pack(tools, source, &raw, template, work)?;
    command(tools, "reimagine", work)?.arg(&raw).arg(dest).arg("-c").run_streamed()?;
    fs::remove_file(&work.join(&raw))?;
    written(&work.join(dest))
}

pub fn kairos(tools: &Toolbox, source: &Path, dest: &Path, args: &[&str], work: &Path) -> Result<()> {
    fs::remove_file(&work.join(dest))?;
    command(tools, "kairos", work)?.arg(source).arg(dest).args(args).run_streamed()?;
    written(&work.join(dest)).map_err(|_| Error::new(format!("kairos did not patch {}", fs::file_name(source))))
}

fn written(path: &Path) -> Result<()> {
    if fs::size(path) == 0 {
        return Err(Error::new(format!("{} was not created", fs::file_name(path))));
    }
    Ok(())
}

// iphone 4 and ipod touch 4 on ios 4 and the ipad 2 on 4.3 and 5.0 came out before the later
// nand chips, their loaders have to be told about them
pub fn nand_chips(product: &str, target: &str) -> bool {
    let four = target.starts_with("4.");
    ((product.starts_with("iPhone3,") || product == "iPod4,1") && four)
        || (matches!(product, "iPad2,1" | "iPad2,2" | "iPad2,3") && (target.starts_with("4.3") || target.starts_with("5.0")))
}

// single chip ppn nand of later hardware, unknown to ios 5
pub fn ppn_pools(product: &str, target: &str) -> bool {
    target.starts_with("5.")
        && (product == "iPhone4,1"
            || product.starts_with("iPad2,")
            || matches!(product, "iPad3,1" | "iPad3,2" | "iPad3,3"))
}

pub fn ppn_reformat(product: &str, target: &str) -> bool {
    (product.starts_with("iPhone3,") || product == "iPod4,1") && target.starts_with("4.")
}

// kairos on a loader, the later nand chips are dropped when the image has no room for them
pub fn patch_loader(
    tools: &Toolbox,
    source: &Path,
    dest: &Path,
    args: &[&str],
    chips: bool,
    work: &Path,
) -> Result<()> {
    if chips {
        let mut with_chips = args.to_vec();
        with_chips.push("--nand-chips");
        match kairos(tools, source, dest, &with_chips, work) {
            Ok(()) => return Ok(()),
            Err(error) => crate::ui::warn(&format!("No room for later NAND chips, restoring later hardware may fail: {}", error.message)),
        }
    }
    kairos(tools, source, dest, args, work)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_nand_follows_the_original_list() {
        assert!(nand_chips("iPhone3,1", "4.3.3") && nand_chips("iPod4,1", "4.1"));
        assert!(nand_chips("iPad2,1", "5.0.1") && !nand_chips("iPad2,4", "5.0"));
        assert!(!nand_chips("iPhone4,1", "5.0") && !nand_chips("iPhone3,1", "5.1.1"));
        assert!(ppn_pools("iPhone4,1", "5.1.1") && ppn_pools("iPad2,4", "5.0"));
        assert!(!ppn_pools("iPhone4,1", "6.0") && !ppn_pools("iPad3,4", "5.1"));
        assert!(ppn_reformat("iPod4,1", "4.3") && !ppn_reformat("iPad2,1", "4.3"));
    }

    #[test]
    fn a4_images_take_the_gid_key_and_the_rest_their_own() {
        let key = Key { image: "iBSS".into(), filename: "x".into(), iv: "aa".into(), key: "bb".into() };
        assert_eq!(key_args("iPhone3,1", Some(&key)), ["--8930-gid"]);
        assert_eq!(key_args("iPhone4,1", Some(&key)), ["-iv", "aa", "-k", "bb"]);
        assert!(key_args("iPhone4,1", None).is_empty());
    }
}
