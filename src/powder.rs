// dra v6: the target system restored over a signed base, built by powdersn0w from both IPSWs,
// as ipsw_prepare_powder and ipsw_prepare_ios4powder of the original script do it
use crate::bundle::Role;
use crate::custom::{self, Image, Request};
use crate::error::{Error, Result};
use crate::fs;
use crate::img3::{self, Unpack};
use crate::ipsw;
use crate::keys::{self, Keys};
use crate::payloads;
use crate::plist::{self, Value};
use crate::shell::CommandSpec;
use std::path::{Path, PathBuf};

const BOOTARGS: &str = "pio-error=0";
const VERBOSE_BOOTARGS: &str = "pio-error=0 -v";
const CSBYPASS: &str = "amfi=0xff cs_enforcement_disable=1";
const LOGO_RETAG: [&str; 6] = ["--retag", "logo", "logb", "--retag", "recm", "recb"];
const BATTERY_IMAGES: [&str; 7] = [
    "BatteryCharging0",
    "BatteryCharging1",
    "BatteryFull",
    "BatteryLow0",
    "BatteryLow1",
    "BatteryCharging",
    "BatteryPlugin",
];

pub fn prepare(request: &mut Request<'_>) -> Result<PathBuf> {
    let product = request.device.product.clone();
    let version = request.target.version.clone();
    if !request.target.drav6 {
        return Err(Error::new("powdersn0w restores with saved base blobs are not ported yet"));
    }
    if !crate::device::drav6_supports(&product, &version) {
        return Err(Error::new(format!("DRA v6 does not restore {product} to iOS {version}")));
    }
    let target = absolute(request.target.ipsw.as_deref(), "target")?;
    let base = absolute(request.target.base_ipsw.as_deref(), "base")?;
    let ios4 = request.target.major() == 4;
    // the restore of ios 4 writes an apticket image made from the base blob, fail before building
    if ios4 {
        absolute(request.target.shsh.as_deref(), "base SHSH")?;
    }

    let work = request.paths.tmp.join("powder");
    fs::remove_dir(&work)?;
    fs::create_dir(&work)?;
    let target_keys = keys::fetch(request.paths, request.platform, &product, &request.target.build)?;
    let base_keys = keys::fetch(request.paths, request.platform, &product, &request.target.base_build)?;

    let base_version = request.target.base_version.clone();
    let base_build = request.target.base_build.clone();
    let target_build = request.target.build.clone();
    custom::write_bundle(
        request,
        &Image { role: Role::Base, ipsw: &base, keys: &base_keys, version: &base_version, build: &base_build, powdersn0w: true },
        &work,
        &work.join("base"),
    )?;
    let bundle_dir = custom::write_bundle(
        request,
        &Image { role: Role::Target, ipsw: &target, keys: &target_keys, version: &version, build: &target_build, powdersn0w: true },
        &work,
        &work.join("target"),
    )?;
    copy_tree(&request.paths.resource("firmware/src"), &work.join("src"))?;

    let mut args: Vec<String> = vec![
        target.display().to_string(),
        "temp.ipsw".into(),
        "-base".into(),
        base.display().to_string(),
    ];
    if request.memory {
        args.push("-memory".into());
    }
    let update_baseband = !ios4 && request.device.has_baseband() && !request.disable_bbupdate;
    if update_baseband {
        args.push("-bbupdate".into());
    }
    args.extend(["-S".into(), request.system_partition.to_string()]);

    let mut bootargs = String::from(if request.verbose { VERBOSE_BOOTARGS } else { BOOTARGS });
    for extra in request.bootargs.as_deref().into_iter().chain([CSBYPASS]) {
        bootargs.push(' ');
        bootargs.push_str(extra);
    }
    if ios4 {
        let mut flags = vec!["--boot-partition", "--boot-ramdisk"];
        flags.extend(LOGO_RETAG);
        if !matches!(version.as_str(), "4.3.4" | "4.3.5") {
            flags.push("--433");
        }
        flags.extend(["--debug", "-b", &bootargs]);
        patch_iboot(request, &target_keys, &target, "iBoot", &flags, &work)?;
        // the ramdisk installs this iboot from bin.tar
        fs::copy(&work.join("src/bin4.tar"), &work.join("src/bin.tar"))?;
        CommandSpec::new("tar").args(["-rf", "src/bin.tar", "iBoot"]).cwd(&work).run_streamed()?;
        fs::copy(&work.join("src").join(reboot4(&product, &base_version)), &work.join("partition"))?;
    } else {
        let script = fs::read_string(&work.join("src/partition"))?;
        fs::write_string(&work.join("partition"), &partition_script(&script, &product))?;
    }

    if request.activation_records {
        args.push(custom::saved_tar(request, "activation")?);
    }
    if !ios4 && request.disable_bbupdate && !request.dead_bb && request.device.has_baseband() {
        args.push(custom::saved_tar(request, "baseband")?);
    }
    if crate::device::build_is_beta(&target_build) {
        args.push(custom::beta_system_version(request, &work)?);
    }
    if request.hacktivate {
        if let Some(extra) = custom::hacktivate(request, &bundle_dir)? {
            args.push(extra);
        }
    }
    if request.jailbreak {
        let names = payloads::powder(&product, &version, &target_build, custom::choices(request));
        for file in custom::jailbreak_payloads(request, &names, &work)? {
            args.push(file.display().to_string());
        }
    }
    if let Some(extra) = custom::trek_link(request, &work)? {
        args.push(extra);
    }

    let command = request.tools.command("powdersn0w")?.args(&args);
    crate::ui::log(&format!("Preparing custom IPSW: {}", command.display()));
    command.cwd(&work).run_streamed()?;
    if !work.join("temp.ipsw").is_file() {
        return Err(Error::new("the custom IPSW was not created").hint("* Try again with the memory option disabled"));
    }

    if ios4 {
        restore_battery_images(&target, &base, &work)?;
        custom::patch_boot_chain(request, &target, &target_keys, &work)?;
        fs::copy(&work.join("iBoot"), &work.join(all_flash(request)).join(format!("iBoot2.{}ap.RELEASE.img3", request.device.model)))?;
        custom::add_to_image(&work, &["Firmware"])?;
    } else {
        // powdersn0w already added debug and boot-args to the jailbroken 6, 8 and 9
        let major = request.target.major();
        let mut flags: Vec<&str> = Vec::new();
        if !matches!(major, 7..=9) {
            flags.extend(LOGO_RETAG);
        }
        if !(request.jailbreak && matches!(major, 6 | 8 | 9)) {
            flags.extend(["--debug", "-b", &bootargs]);
        }
        if !flags.is_empty() {
            let file = patch_iboot(request, &target_keys, &work.join("temp.ipsw"), "iBoot2", &flags, &work)?;
            custom::add_to_image(&work, &[&file])?;
        }
        custom::later_nand(request, &target_keys, &work)?;
        restore_battery_images(&target, &base, &work)?;
        let latest = request.device.latest_image().map(|(version, _)| version).unwrap_or("");
        if update_baseband && version != latest {
            custom::replace_baseband(request, &work)?;
        }
    }

    let output = request.paths.root.join(format!("{product}_{version}_{target_build}_custom_drav6.ipsw"));
    crate::marker::write(&custom::marker(request), &work.join("temp.ipsw"), &work)?;
    fs::copy(&work.join("temp.ipsw"), &output)?;
    request.target.custom = Some(output.clone());
    crate::ui::log(&format!("Custom IPSW saved at {}", output.display()));
    Ok(output)
}

fn absolute(path: Option<&Path>, what: &str) -> Result<PathBuf> {
    let path = path.ok_or_else(|| Error::new(format!("the {what} file was not selected")))?;
    fs::ensure_file(path)?;
    std::path::absolute(path).map_err(|e| Error::io(path, "resolve the file", e))
}

fn all_flash(request: &Request<'_>) -> String {
    format!("Firmware/all_flash/all_flash.{}ap.production", request.device.model)
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir(to)?;
    for entry in fs::list_dir(from)? {
        let dest = to.join(fs::file_name(&entry));
        if entry.is_dir() {
            copy_tree(&entry, &dest)?;
        } else {
            fs::copy(&entry, &dest)?;
        }
    }
    Ok(())
}

// the base of the 4s only starts the exploit through boot-partition, a boot ramdisk breaks it
fn partition_script(script: &str, product: &str) -> String {
    if product != "iPhone4,1" {
        return script.to_string();
    }
    script
        .split_inclusive('\n')
        .filter(|line| !line.starts_with("nvram boot-ramdisk"))
        .collect()
}

// reboot4_nbr leaves boot-ramdisk unset, an ios 5 base and the gsm iphone 4 need that
fn reboot4(product: &str, base_version: &str) -> &'static str {
    if base_version.starts_with("5.") || product == "iPhone3,1" {
        "reboot4_nbr"
    } else {
        "reboot4"
    }
}

// the tag of an image decides which loader accepts it, it is stored twice in an img3 header
fn retag(path: &Path, tag: &[u8; 2]) -> Result<()> {
    let mut bytes = fs::read(path)?;
    if bytes.len() < 0x22 {
        return Err(Error::new(format!("{} is too short for an img3 image", path.display())));
    }
    for offset in [0x10, 0x20] {
        bytes[offset..offset + 2].copy_from_slice(tag);
    }
    fs::write(path, &bytes)
}

// writes work/iBoot and returns the member name of the patched image below work
fn patch_iboot(
    request: &Request<'_>,
    keys: &Keys,
    source: &Path,
    name: &str,
    flags: &[&str],
    work: &Path,
) -> Result<String> {
    let key = keys.require("iBoot")?;
    let member = format!("{}/{}", all_flash(request), key.filename.replacen("iBoot", name, 1));
    ipsw::extract_member(source, &member, &work.join("iBoot.orig"))?;
    custom::unpack(request, work, "iBoot.orig", "iBoot.dec", Some(key), Unpack::Payload)?;
    // powdersn0w has already removed the signature checks of the image it installed
    let mut args: Vec<&str> = Vec::new();
    if !matches!(flags.first(), Some(&"--retag" | &"--debug")) {
        args.push("--rsa");
    }
    args.extend(flags);
    let (product, version) = (request.device.product.as_str(), request.target.version.as_str());
    let chips = img3::nand_chips(product, version);
    img3::patch_loader(request.tools, Path::new("iBoot.dec"), Path::new("iBoot.pwned"), &args, chips, work)?;
    if img3::ppn_pools(product, version) {
        match img3::kairos(request.tools, Path::new("iBoot.pwned"), Path::new("iBoot.nand"), &["--ppn-pools"], work) {
            Ok(()) => fs::copy(&work.join("iBoot.nand"), &work.join("iBoot.pwned"))?,
            Err(error) => crate::ui::warn(&format!("Failed to patch iBoot for later PPN NAND: {}", error.message)),
        }
    }
    custom::pack(request, work, "iBoot.pwned", "iBoot", "iBoot.orig")?;
    // the second stage accepts this tag
    retag(&work.join("iBoot"), b"bo")?;
    fs::create_dir(&work.join(all_flash(request)))?;
    custom::pack(request, work, "iBoot.pwned", &member, "iBoot")?;
    Ok(member)
}

fn manifest_images(ipsw_file: &Path, scratch: &Path) -> Result<Vec<Option<String>>> {
    ipsw::extract_member(ipsw_file, "BuildManifest.plist", scratch)?;
    let manifest = plist::parse(&fs::read(scratch)?)?;
    Ok(BATTERY_IMAGES
        .iter()
        .map(|component| {
            manifest
                .path(&format!("BuildIdentities.0.Manifest.{component}.Info.Path"))
                .and_then(Value::as_str)
                .and_then(|path| path.rsplit('/').next())
                .filter(|name| !name.is_empty() && !name.starts_with('.') && !name.contains('\\'))
                .map(str::to_string)
        })
        .collect())
}

// the charger screens are drawn by the base boot loader, so they have to be the base images
fn restore_battery_images(target: &Path, base: &Path, work: &Path) -> Result<()> {
    crate::ui::log("Restoring base iOS battery images");
    let base_names = manifest_images(base, &work.join("bm_base.plist"))?;
    let target_names = manifest_images(target, &work.join("bm_target.plist"))?;
    // the device model is in the folder name, take it from the image that is already built
    let model_folder = bundle_folder(work)?;
    let list = format!("{model_folder}/manifest");
    ipsw::extract_member(&work.join("temp.ipsw"), &list, &work.join(&list))?;
    let mut lines = fs::read_string(&work.join(&list))?;
    let mut members = vec![list.clone()];
    for (base_name, target_name) in base_names.into_iter().zip(target_names) {
        let Some(base_name) = base_name else { continue };
        let source = format!("{model_folder}/{base_name}");
        if !ipsw::archive_has(base, &source) {
            crate::ui::warn(&format!("The base IPSW has no {base_name}, keeping the target image"));
            continue;
        }
        let target_name = target_name.unwrap_or_else(|| {
            if !lines.is_empty() && !lines.ends_with('\n') {
                lines.push('\n');
            }
            lines.push_str(&base_name);
            lines.push('\n');
            base_name.clone()
        });
        let member = format!("{model_folder}/{target_name}");
        ipsw::extract_member(base, &source, &work.join(&member))?;
        members.push(member);
    }
    fs::write_string(&work.join(&list), &lines)?;
    custom::add_to_image(work, &members.iter().map(String::as_str).collect::<Vec<_>>())
}

// the all_flash folder, as write_bundle saw it in the target bundle
fn bundle_folder(work: &Path) -> Result<String> {
    let restore = plist::parse(&fs::read(&work.join("target/Restore.plist"))?)?;
    let board = restore
        .path("DeviceMap.0.BoardConfig")
        .and_then(Value::as_str)
        .filter(|board| !board.is_empty() && board.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or_else(|| Error::new("Restore.plist has no board name"))?;
    Ok(format!("Firmware/all_flash/all_flash.{board}.production"))
}

// a ustar archive with one symlink, written by hand so hosts without symlinks can build it too
pub(crate) fn trek_link_tar() -> Vec<u8> {
    let entries = [
        ("usr/", b'5', ""),
        ("usr/standalone/", b'5', ""),
        ("usr/standalone/firmware/", b'5', ""),
        (
            "usr/standalone/firmware/Trek-personalized.zip",
            b'2',
            "../../local/standalone/firmware/Baseband/Trek/Trek-personalized.zip",
        ),
    ];
    let mut tar = Vec::new();
    for (name, kind, link) in entries {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..107].copy_from_slice(b"0000755");
        header[108..115].copy_from_slice(b"0000000");
        header[116..123].copy_from_slice(b"0000000");
        header[124..135].copy_from_slice(b"00000000000");
        header[136..147].copy_from_slice(b"00000000000");
        header[148..156].fill(b' ');
        header[156] = kind;
        header[157..157 + link.len()].copy_from_slice(link.as_bytes());
        header[257..265].copy_from_slice(b"ustar\x0000");
        let sum: u32 = header.iter().map(|&byte| u32::from(byte)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        tar.extend_from_slice(&header);
    }
    tar.resize(tar.len() + 1024, 0);
    tar
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/firmware/src").join(name);
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn only_the_4s_loses_the_boot_ramdisk() {
        let script = shipped("partition");
        let changed = partition_script(&script, "iPhone4,1");
        assert!(!changed.contains("nvram boot-ramdisk"));
        assert_eq!(changed.lines().count() + 1, script.lines().count());
        assert!(changed.contains("nvram boot-partition=2"));
        assert_eq!(partition_script(&script, "iPad2,1"), script);
        assert_eq!(partition_script(&script, "iPod4,1"), script);
    }

    #[test]
    fn ios_4_takes_the_reboot_binary_of_the_base() {
        assert_eq!(reboot4("iPad2,3", "9.3.6"), "reboot4");
        assert_eq!(reboot4("iPod4,1", "6.1.6"), "reboot4");
        assert_eq!(reboot4("iPhone3,1", "7.1.2"), "reboot4_nbr");
        assert_eq!(reboot4("iPad2,1", "5.1.1"), "reboot4_nbr");
    }

    #[test]
    fn the_tag_is_written_twice_and_short_files_are_refused() {
        let path = std::env::temp_dir().join(format!("rik-retag-{}", std::process::id()));
        std::fs::write(&path, [0u8; 64]).unwrap();
        retag(&path, b"bo").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!((&bytes[0x10..0x12], &bytes[0x20..0x22]), (&b"bo"[..], &b"bo"[..]));
        std::fs::write(&path, [0u8; 8]).unwrap();
        assert!(retag(&path, b"bo").is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_baseband_link_is_a_tar_the_system_reads() {
        let path = std::env::temp_dir().join(format!("rik-trek-{}.tar", std::process::id()));
        std::fs::write(&path, trek_link_tar()).unwrap();
        let out = std::process::Command::new("tar").arg("-tvf").arg(&path).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(text.contains("usr/standalone/firmware/Trek-personalized.zip -> ../../local/"), "{text}");
        std::fs::remove_file(path).unwrap();
    }
}
