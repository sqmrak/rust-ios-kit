// google material icons (outlined), apache 2.0, see assets/LICENSE-material-icons
pub const FAMILY: &str = "material-icons";
pub const FONT: &[u8] = include_bytes!("../assets/MaterialIconsOutlined-Regular.otf");

pub const LANGUAGE: char = '\u{e894}';
pub const BACK: char = '\u{e5c4}';
pub const NEXT: char = '\u{e5c8}';
pub const CHECK: char = '\u{e5ca}';
pub const CLOSE: char = '\u{e5cd}';
pub const TERMINAL: char = '\u{eb8e}';
pub const PALETTE: char = '\u{e40a}';
pub const MOTION: char = '\u{ea0b}';
pub const COPY: char = '\u{e14d}';
pub const PHONE: char = '\u{e32c}';
pub const TABLET: char = '\u{e32f}';
pub const TV: char = '\u{e333}';
pub const USB: char = '\u{e1e0}';

// the icon of a menu entry, chosen by the english name the library passes
pub fn for_option(label: &str) -> char {
    let has = |words: &[&str]| words.iter().any(|word| label.contains(word));
    let code = if has(&["Restore/Downgrade", "Latest iOS", "Tethered", "Restore"]) {
        0xe8ba // settings backup restore
    } else if has(&["TrollStore", "Jailbreak", "pwnDFU", "kDFU"]) {
        0xe898 // lock open
    } else if has(&["SHSH", "Blobs", "Raw Dump"]) {
        0xe161 // save
    } else if has(&["IPA", "Sideload", "App"]) {
        0xe5c3 // apps
    } else if has(&["Backup", "Data"]) {
        0xe2c3 // cloud upload
    } else if has(&["Downloader"]) || label.starts_with("iOS ") {
        0xe2c4 // file download
    } else if has(&["SSH", "Console", "Ramdisk", "uicache"]) {
        0xeb8e // terminal
    } else if has(&["Erase", "Deactivate", "NVRAM"]) {
        0xe872 // delete
    } else if has(&["Recovery", "DFU", "Restart", "Just Boot", "Try Again"]) {
        0xe5d5 // refresh
    } else if has(&["Shutdown", "Exit"]) {
        0xe8ac // power
    } else if has(&["Pair", "Mount"]) {
        0xe1e0 // usb
    } else if has(&["Activat"]) {
        0xe8e8 // verified user
    } else if has(&["Info", "Export"]) {
        0xe88e // info
    } else if has(&["Misc", "Dependencies", "udev"]) {
        0xe8b8 // settings
    } else if has(&["Useful"]) {
        0xe869 // build
    } else if has(&["Enter iOS", "DateTime"]) {
        0xe3c9 // edit
    } else if has(&["IPSW", "Select Local"]) {
        0xe2c8 // folder open
    } else {
        0xe5cc // chevron right
    };
    char::from_u32(code).expect("material codepoints are valid scalar values")
}
