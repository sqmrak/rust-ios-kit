// dra v6: the target system restored over a signed base, built by powdersn0w from both IPSWs,
// as ipsw_prepare_powder and ipsw_prepare_ios4powder of the original script do it
use crate::bundle::Role;
use crate::custom::{self, Image, Request};
use crate::error::{Error, Result};
use crate::fs;
use crate::ipsw;
use crate::keys::{self, Keys};
use crate::payloads;
use crate::plist::{self, Value};
use crate::shell::CommandSpec;
use std::path::{Path, PathBuf};

const BOOTARGS: &str = "pio-error=0 debug=0x2014e serial=3";
const VERBOSE_BOOTARGS: &str = "pio-error=0 -v";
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
    // ios 4 boots through an apticket image made from the base blob
    let apticket = if ios4 { Some(absolute(request.target.shsh.as_deref(), "base SHSH")?) } else { None };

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
    if let Some(apticket) = &apticket {
        args.extend(["-apticket".into(), apticket.display().to_string()]);
    }
    if request.memory {
        args.push("-memory".into());
    }
    let update_baseband = !ios4 && request.device.has_baseband() && !request.disable_bbupdate;
    if update_baseband {
        args.push("-bbupdate".into());
    }
    args.extend(["-S".into(), "500".into()]);

    let mut bootargs = String::from(if request.verbose { VERBOSE_BOOTARGS } else { BOOTARGS });
    if ios4 {
        if let Some(extra) = request.bootargs.as_deref() {
            bootargs.push(' ');
            bootargs.push_str(extra);
        }
        let mut flags = vec!["--rsa", "--boot-partition", "--boot-ramdisk", "--logo4"];
        if !matches!(version.as_str(), "4.3.4" | "4.3.5") {
            flags.push("--433");
        }
        flags.extend(["-b", &bootargs]);
        patch_iboot(request, &target_keys, &target, "iBoot", &flags, &work)?;
        // the ramdisk installs this iboot from bin.tar
        fs::copy(&work.join("src/bin4.tar"), &work.join("src/bin.tar"))?;
        CommandSpec::new("tar").args(["-rf", "src/bin.tar", "iBoot"]).cwd(&work).run_streamed()?;
        fs::copy(&work.join("src").join(reboot4(&product)), &work.join("partition"))?;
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
        let names = payloads::powder(&product, &version, &target_build, request.stashing);
        for file in custom::jailbreak_payloads(request, &names, &work)? {
            args.push(file.display().to_string());
        }
    }
    // ios 5 looks for the personalized baseband here, the restore writes it to the ios 6 path
    if product == "iPhone4,1" && request.target.major() == 5 && !request.disable_bbupdate {
        fs::write(&work.join("trek-personalized.tar"), &trek_link_tar())?;
        args.push("trek-personalized.tar".into());
    }

    let command = request.tools.command("powdersn0w")?.args(&args);
    crate::ui::log(&format!("Preparing custom IPSW: {}", command.display()));
    command.cwd(&work).run_streamed()?;
    if !work.join("temp.ipsw").is_file() {
        return Err(Error::new("the custom IPSW was not created").hint("* Try again with the memory option disabled"));
    }

    if ios4 {
        restore_battery_images(&target, &base, &work)?;
        patch_boot_chain(request, &target_keys, &target, &work)?;
        patch_apple_logo(request, &target_keys, &work)?;
        fs::copy(&work.join("iBoot"), &work.join(all_flash(request)).join(format!("iBoot2.{}ap.RELEASE.img3", request.device.model)))?;
        custom::add_to_image(&work, &["Firmware"])?;
    } else {
        if request.target.major() <= 6 {
            let file = patch_iboot(request, &target_keys, &work.join("temp.ipsw"), "iBoot2", &["--logo"], &work)?;
            custom::add_to_image(&work, &[&file])?;
        }
        if product == "iPhone4,1" && version.starts_with("5.1") {
            patch_nand_kernel(request, &target_keys, &work)?;
        }
        restore_battery_images(&target, &base, &work)?;
        let latest = request.device.latest_image().map(|(version, _)| version).unwrap_or("");
        if update_baseband && version != latest {
            custom::replace_baseband(request, &work)?;
        }
    }

    let output = request.paths.root.join(format!("{product}_{version}_{target_build}_custom_drav6.ipsw"));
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

// the ipad 2 and ipod touch 4 binary also sets boot-ramdisk
fn reboot4(product: &str) -> &'static str {
    if product.starts_with("iPad2,") || product == "iPod4,1" {
        "reboot4"
    } else {
        "reboot4_nbr"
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

// writes work/iBoot and returns the member name of the re-encrypted image below work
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
    custom::decrypt(request, work, "iBoot.orig", "iBoot.dec", key, &[])?;
    request
        .tools
        .command("iBoot32Patcher")?
        .args(["iBoot.dec", "iBoot.pwned"])
        .args(flags)
        .cwd(work)
        .run_streamed()?;
    if fs::size(&work.join("iBoot.pwned")) == 0 {
        return Err(Error::new("patching iBoot failed"));
    }
    if request.device.product == "iPhone4,1" && request.target.version.starts_with("5.1") {
        nand_patch(request, work, "iBoot.pwned");
    }
    request.tools.command("xpwntool")?.args(["iBoot.pwned", "iBoot", "-t", "iBoot.orig"]).cwd(work).run_streamed()?;
    retag(&work.join("iBoot"), b"bo")?;
    fs::create_dir(&work.join(all_flash(request)))?;
    let mut command = request.tools.command("xpwntool")?.args(["iBoot.pwned", &member, "-t", "iBoot"]);
    if !key.iv.is_empty() {
        command = command.args(["-iv", &key.iv, "-k", &key.key]);
    }
    command.cwd(work).run_streamed()?;
    Ok(member)
}

// only the later 4s revisions need it, the others restore without
fn nand_patch(request: &Request<'_>, work: &Path, file: &str) -> bool {
    let patched = format!("{file}.nand");
    let result = request
        .tools
        .command("ios5nandpatcher")
        .and_then(|command| command.args([file, &patched]).cwd(work).run_streamed())
        .and_then(|()| fs::copy(&work.join(&patched), &work.join(file)));
    if let Err(error) = &result {
        crate::ui::warn(&format!("Failed to patch {file} for later iPhone 4S NAND: {}", error.message));
    }
    result.is_ok()
}

fn patch_nand_kernel(request: &Request<'_>, keys: &Keys, work: &Path) -> Result<()> {
    const MEMBER: &str = "kernelcache.release.n94";
    let key = keys.require("Kernelcache")?;
    ipsw::extract_member(&work.join("temp.ipsw"), MEMBER, &work.join("kernelcache.orig"))?;
    custom::decrypt(request, work, "kernelcache.orig", "kernelcache.dec", key, &[])?;
    if !nand_patch(request, work, "kernelcache.dec") {
        return Ok(());
    }
    let mut command = request.tools.command("xpwntool")?.args(["kernelcache.dec", MEMBER, "-t", "kernelcache.orig"]);
    if !key.iv.is_empty() {
        command = command.args(["-iv", &key.iv, "-k", &key.key]);
    }
    command.cwd(work).run_streamed()?;
    custom::add_to_image(work, &[MEMBER])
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

// ios 4 restores through a stock ramdisk, its loaders have to accept the patched images
fn patch_boot_chain(request: &Request<'_>, keys: &Keys, target: &Path, work: &Path) -> Result<()> {
    fs::create_dir(&work.join("Firmware/dfu"))?;
    for component in ["iBSS", "iBEC"] {
        let member = format!("Firmware/dfu/{component}.{}ap.RELEASE.dfu", request.device.model);
        let original = format!("{component}.orig");
        let decrypted = format!("{component}.dec");
        let patched = format!("{component}.patched");
        ipsw::extract_member(target, &member, &work.join(&original))?;
        custom::decrypt(request, work, &original, &decrypted, keys.require(component)?, &[])?;
        request
            .tools
            .command("iBoot32Patcher")?
            .args([decrypted.as_str(), patched.as_str(), "--rsa", "--debug", "-b", "rd=md0 -v amfi=0xff cs_enforcement_disable=1 pio-error=0"])
            .cwd(work)
            .run_streamed()?;
        request.tools.command("xpwntool")?.args([patched.as_str(), member.as_str(), "-t", original.as_str()]).cwd(work).run_streamed()?;
    }
    Ok(())
}

fn patch_apple_logo(request: &Request<'_>, keys: &Keys, work: &Path) -> Result<()> {
    let key = keys.require("AppleLogo")?;
    let member = format!("{}/{}", all_flash(request), key.filename);
    ipsw::extract_member(&work.join("temp.ipsw"), &member, &work.join(&member))?;
    retag(&work.join(&member), b"4g")
}

// a ustar archive with one symlink, written by hand so hosts without symlinks can build it too
fn trek_link_tar() -> Vec<u8> {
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
    fn ios_4_takes_the_reboot_binary_of_the_device() {
        assert_eq!(reboot4("iPad2,3"), "reboot4");
        assert_eq!(reboot4("iPod4,1"), "reboot4");
        assert_eq!(reboot4("iPhone4,1"), "reboot4_nbr");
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
