use std::process::Command;

#[test]
fn parses_a_real_build_manifest() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources/manifest/BuildManifest_iPad2,1_6.1.3.plist");
    let bytes = std::fs::read(&path).unwrap();
    let value = rik::plist::parse(&bytes).unwrap();
    assert_eq!(value.get("ProductVersion").and_then(|v| v.as_str()), Some("6.1.3"));
    assert!(value.get("BuildIdentities").and_then(|v| v.as_array()).is_some());
}

#[test]
fn hashes_an_ipsw_with_a_special_character_in_its_name() {
    let dir = std::env::temp_dir().join(format!("rik-sha1-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let name = if cfg!(windows) { "firmware copy.ipsw" } else { "firmware\ncopy.ipsw" };
    let path = dir.join(name);
    std::fs::write(&path, b"abc").unwrap();
    let digest = rik::fs::sha1(&path);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(digest.unwrap(), "a9993e364706816aba3e25717850c26c9cd0d89d");
}

#[cfg(windows)]
#[test]
fn reads_a_windows_ipsw_archive() {
    let dir = std::env::temp_dir().join(format!("rik archive test {}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("BuildManifest.plist"), b"manifest").unwrap();
    let status = Command::new("tar.exe")
        .current_dir(&dir)
        .args(["-acf", "fixture.zip", "BuildManifest.plist"])
        .status()
        .unwrap();
    assert!(status.success());
    let archive = dir.join("fixture.ipsw");
    std::fs::rename(dir.join("fixture.zip"), &archive).unwrap();

    let member = "BuildManifest.plist";
    assert!(rik::ipsw::archive_has(&archive, member));
    assert!(!rik::ipsw::archive_has(&archive, "Missing.plist"));
    let extracted = dir.join("one").join(member);
    rik::ipsw::extract_member(&archive, member, &extracted).unwrap();
    assert_eq!(std::fs::read(extracted).unwrap(), b"manifest");
    let all = dir.join("all");
    rik::ipsw::extract_all(&archive, &all).unwrap();
    assert_eq!(std::fs::read(all.join(member)).unwrap(), b"manifest");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[cfg(unix)]
fn local_ipsw_metadata_comes_from_its_manifest() {
    use std::{fs, path::PathBuf};

    let dir = std::env::temp_dir().join(format!("rik-local-ipsw-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
    fs::copy(
        resources.join("manifest/BuildManifest_iPad2,1_6.1.3.plist"),
        dir.join("BuildManifest.plist"),
    ).unwrap();
    let ipsw = dir.join("selected firmware.ipsw");
    assert!(Command::new("zip").current_dir(&dir)
        .arg("-q").arg(&ipsw).arg("BuildManifest.plist")
        .status().unwrap().success());
    let paths = rik::config::Paths {
        root: dir.clone(),
        bin: dir.join("bin"),
        resources,
        saved: dir.join("saved"),
        tmp: dir.join("tmp"),
    };
    let target = rik::restore::local_target(&paths, "iPad2,1", &ipsw, false);
    let incompatible = rik::restore::local_target(&paths, "iPhone8,1", &ipsw, false);
    let target = target.unwrap();
    fs::write(dir.join("Restore.plist"), br#"<?xml version="1.0"?><plist><dict>
        <key>ProductType</key><string>iPhone1,1</string>
        <key>ProductVersion</key><string>3.1.3</string>
        <key>ProductBuildVersion</key><string>7E18</string>
        </dict></plist>"#).unwrap();
    let older_ipsw = dir.join("legacy.ipsw");
    assert!(Command::new("zip").current_dir(&dir)
        .arg("-q").arg(&older_ipsw).arg("Restore.plist")
        .status().unwrap().success());
    let older = rik::restore::local_target(&paths, "iPhone1,1", &older_ipsw, false).unwrap();
    assert_eq!(older.build, "7E18");

    let platform = rik::platform::Platform::detect().unwrap();
    let tool_dir = match platform.host {
        rik::platform::Host::Linux => paths.bin.join("linux").join(&platform.arch),
        rik::platform::Host::MacOs => paths.bin.join("macos"),
        _ => unreachable!(),
    };
    fs::create_dir_all(&tool_dir).unwrap();
    fs::write(tool_dir.join("idevicerestore"),
        b"#!/bin/sh\nfor arg do last=$arg; done\nprintf '%s' \"$last\" > selected-ipsw\n",
    ).unwrap();
    fs::write(dir.join("iPad2,1_older.ipsw"), b"unrelated").unwrap();
    let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
    let device = rik::device::Device {
        product: "iPad2,1".into(),
        mode: rik::device::Mode::Recovery,
        ..rik::device::Device::default()
    };
    rik::restore::restore_target(&paths, &platform, &tools, &device, &target).unwrap();
    let passed_to_restore = fs::read_to_string(paths.tmp.join("selected-ipsw")).unwrap();
    fs::remove_dir_all(&dir).unwrap();

    assert_eq!(std::path::Path::new(&passed_to_restore), ipsw);
    assert_eq!(target.ipsw.as_deref(), Some(ipsw.as_path()));
    assert_eq!(target.version, "6.1.3");
    assert_eq!(target.build, "10B329");
    assert!(incompatible.unwrap_err().message.contains("does not list"));
}

#[test]
#[cfg(unix)]
fn converts_a_legacy_shsh_dump_without_overwriting_an_existing_blob() {
    use std::{fs, path::PathBuf};

    let dir = std::env::temp_dir().join(format!("rik-convert-shsh-{}", std::process::id()));
    let paths = rik::config::Paths {
        root: dir.clone(),
        bin: dir.join("bin"),
        resources: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"),
        saved: dir.join("saved"),
        tmp: dir.join("tmp"),
    };
    paths.ensure_layout().unwrap();
    let platform = rik::platform::Platform::detect().unwrap();
    let tools_dir = match platform.host {
        rik::platform::Host::Linux => paths.bin.join("linux").join(&platform.arch),
        rik::platform::Host::MacOs => paths.bin.join("macos"),
        _ => unreachable!(),
    };
    fs::create_dir_all(&tools_dir).unwrap();
    fs::write(tools_dir.join("ticket"), b"#!/bin/sh\ntest -s \"$3\" && cp \"$1\" \"$2\"\n").unwrap();
    fs::write(tools_dir.join("validate"), b"#!/bin/sh\ntest -s \"$1\" && test -s \"$2\"\n").unwrap();
    let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
    let device = rik::device::Device {
        product: "iPad2,1".into(),
        ecid: Some(123),
        ..rik::device::Device::default()
    };
    let raw = dir.join("raw dump");
    let bytes = b"<plist version=\"1.0\"><dict><key>APTicket</key><data>AQ==</data></dict></plist>";
    fs::write(&raw, bytes).unwrap();
    let convert = || rik::shsh::convert_raw(&paths, &platform, &tools, &device, &raw, "6.1.3", "10B329");
    let saved = convert().unwrap();
    let repeated = convert();
    let blob = fs::read(&saved).unwrap();
    let input = fs::read(&raw).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(saved, paths.saved.join("shsh/123-iPad2,1-6.1.3-10B329.shsh"));
    assert!(repeated.is_err());
    assert_eq!(blob, bytes);
    assert_eq!(input, bytes);
}

#[cfg(unix)]
#[test]
fn detects_product_after_partial_simple_query() {
    use rik::device::{Detect, Entry, Mode};

    let mut paths = rik::config::Paths::discover().unwrap();
    let dir = std::env::temp_dir().join(format!("rik-detect-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    paths.bin = dir.clone();
    paths.saved = dir.join("saved");
    paths.tmp = dir.join("tmp");
    paths.ensure_layout().unwrap();
    let platform = rik::platform::Platform::detect().unwrap();
    std::fs::create_dir_all(dir.join("linux").join(&platform.arch)).unwrap();
    std::fs::create_dir(dir.join("macos")).unwrap();
    let info = platform.tool_dir(&paths).unwrap().join("ideviceinfo");
    for (full, version) in [
        ("echo 'ProductType: iPhone8,1'; echo 'ProductVersion: 12.0'", "12.0"),
        ("exit 1", "Unknown"),
    ] {
        let script = format!(r#"#!/usr/bin/env bash
set -euo pipefail
if [[ $* == -s ]]; then
    echo 'HardwareModel: N71AP'
    echo 'UniqueChipID: 123'
    echo 'UniqueDeviceID: test-id'
else
    [[ $* == '-u test-id' ]]
    {full}
fi
"#);
        std::fs::write(&info, script).unwrap();
        let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
        let detect = Detect { paths: &paths, platform: &platform, tools: &tools, entry: Entry::default() };
        let device = detect.run().unwrap();
        assert_eq!(device.mode, Mode::Normal);
        assert_eq!(device.product, "iPhone8,1");
        assert_eq!(device.model, "n71");
        assert_eq!(device.ecid, Some(123));
        assert_eq!(device.version, version);
    }
    std::fs::remove_dir_all(dir).unwrap();
}


#[test]
fn window_language_and_removed_terminal_flags() {
    use rik::ui::Language;
    assert_eq!(Language::from_locale("zh_CN.UTF-8"), Language::Chinese);
    for (code, language) in [("zh", Language::Chinese), ("ru", Language::Russian)] {
        let options = rik::options::parse(vec![format!("--lang={code}")]).unwrap();
        assert_eq!(options.language, language);
    }
    for flag in ["--old-menu", "--no-color", "--tui-colors=accent=#000000", "--enable-sudoloop"] {
        assert!(rik::options::parse(vec![flag.to_string()]).is_err());
    }
}

#[test]
fn windows_ssh_rejects_busy_ports_and_keeps_passwords_out_of_arguments() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut paths = rik::config::Paths::discover().unwrap();
    let dir = std::env::temp_dir().join(format!("rik-forward-{}", std::process::id()));
    paths.bin = dir.clone();
    paths.tmp = dir.join("tmp");
    std::fs::create_dir_all(&paths.tmp).unwrap();
    let mut platform = rik::platform::Platform::detect().unwrap();
    platform.host = rik::platform::Host::Windows;
    let bin = platform.tool_dir(&paths).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    for file in ["sshpass.exe", "ssh.exe"] {
        std::fs::write(bin.join(file), []).unwrap();
    }
    let tools = rik::tools::Toolbox::new(&paths, &platform).unwrap();
    let result = rik::ssh::forward(&tools, &paths, port, 22);
    assert!(result.err().is_some_and(|e| e.message.contains(&port.to_string())));

    let cmd = rik::ssh::ssh_command(&tools, port, "root", "test password", "pwd").unwrap();
    assert_eq!(cmd.program, bin.join("sshpass.exe"));
    assert_eq!(cmd.args[0], "-e");
    assert!(!cmd.display().contains("test password"));
    assert!(cmd.env.iter().any(|(key, value)| key == "SSHPASS" && value == "test password"));
    let key = rik::ssh::ssh_command(&tools, port, "root", "", "pwd").unwrap();
    assert_eq!(key.program, bin.join("ssh.exe"));
    assert!(key.env.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}
