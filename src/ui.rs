use crate::error::{Error, Result};
use crate::frontend::{self, Level};
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

thread_local! {
    static PALETTE: std::cell::Cell<crate::tui::Palette> = const {
        std::cell::Cell::new(crate::tui::Palette::DEFAULT)
    };
}

pub fn configure_palette(value: &str) -> Result<()> {
    let palette = crate::tui::Palette::parse(value).map_err(Error::new)?;
    set_palette(palette);
    Ok(())
}

pub(crate) fn set_palette(palette: crate::tui::Palette) {
    PALETTE.set(palette);
}

static DEBUG: AtomicBool = AtomicBool::new(false);
static COLOR: AtomicBool = AtomicBool::new(true);

static LANGUAGE: AtomicU8 = AtomicU8::new(0);
static TUI: AtomicBool = AtomicBool::new(false);
static ANIMATE: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Russian,
    Chinese,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Russian, Self::Chinese];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
            Self::Chinese => "zh",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lang| lang.code().eq_ignore_ascii_case(code))
    }

    pub fn from_locale(locale: &str) -> Self {
        let code = locale.split(['_', '-', '.', '@']).next().unwrap_or("");
        Self::from_code(code).unwrap_or(Self::English)
    }

    pub fn system() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
            .map_or(Self::English, |locale| Self::from_locale(&locale))
    }
}

pub fn configure(language: Language, old_menu: bool, no_animation: bool) {
    set_language(language);
    TUI.store(!old_menu && io::stdin().is_terminal() && io::stdout().is_terminal()
        && std::env::var_os("TERM").as_deref() != Some(std::ffi::OsStr::new("dumb")), Ordering::Relaxed);
    ANIMATE.store(!no_animation, Ordering::Relaxed);
}

pub fn set_language(language: Language) {
    LANGUAGE.store(language as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    Language::ALL[LANGUAGE.load(Ordering::Relaxed) as usize]
}

pub(crate) fn cycle_language() {
    set_language(Language::ALL[(language() as usize + 1) % Language::ALL.len()]);
}

pub fn tr(text: &str) -> std::borrow::Cow<'_, str> {
    let translate = match language() {
        Language::English => return text.into(),
        Language::Russian => crate::ui_ru::translate,
        Language::Chinese => crate::ui_zh::translate,
    };
    if let Some(version) = text.strip_prefix("Latest iOS (").and_then(|tail| tail.strip_suffix(')')) {
        if version != "Baseband Check" {
            return format!("{} ({})", translate("Latest iOS"), version).into();
        }
    }
    for prefix in ["[x] ", "[ ] "] {
        if let Some(name) = text.strip_prefix(prefix) {
            return format!("{prefix}{}", translate(name)).into();
        }
    }
    translate(text).into()
}

const RED: &str = "\x1b[91m";
const GREEN: &str = "\x1b[92m";
const BLUE: &str = "\x1b[94m";
const YELLOW: &str = "\x1b[38;5;208m";
const BOLD: &str = "\x1b[1m";
const RESET: &str = "\x1b[0m";

pub fn init(no_color: bool, debug: bool) {
    DEBUG.store(debug, Ordering::Relaxed);
    let color = !no_color && io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    COLOR.store(color, Ordering::Relaxed);
}

pub fn debug() -> bool {
    DEBUG.load(Ordering::Relaxed)
}

fn paint(code: &str, text: &str) -> String {
    if COLOR.load(Ordering::Relaxed) {
        format!("{}{}{}", code, text, RESET)
    } else {
        text.to_string()
    }
}

pub fn trace(text: &str) {
    if debug() {
        if let Some(front) = frontend::get() {
            return front.line(Level::Trace, text);
        }
        eprintln!("{}", paint(BLUE, &format!("[Debug] {}", text)));
    }
}

pub fn clear() {
    if frontend::get().is_none() && io::stdout().is_terminal() && !debug() {
        print!("\x1b[2J\x1b[H");
        let _ = io::stdout().flush();
    }
}

pub fn print(text: &str) {
    if let Some(front) = frontend::get() {
        return front.line(Level::Plain, &tr(text));
    }
    println!("{}", paint(BOLD, &tr(text)));
}

pub fn log(text: &str) {
    if let Some(front) = frontend::get() {
        return front.line(Level::Log, &tr(text));
    }
    println!("{}", paint(GREEN, &format!("[{}] {}", tr("Log"), tr(text))));
}

pub fn warn(text: &str) {
    if let Some(front) = frontend::get() {
        return front.line(Level::Warn, &tr(text));
    }
    println!("{}", paint(YELLOW, &format!("[{}] {}", tr("WARNING"), tr(text))));
}

// the terminal shows the seconds on one line, the window draws them
pub fn countdown(text: &str, left: u32, total: u32) {
    if let Some(front) = frontend::get() {
        return front.countdown(text, left, total);
    }
    if left == 1 {
        println!("1");
    } else {
        print!("{left} ");
        let _ = io::stdout().flush();
    }
}

pub fn input(text: &str) {
    if let Some(front) = frontend::get() {
        return front.line(Level::Plain, &tr(text));
    }
    println!("{}", paint(YELLOW, &tr(text)));
}

pub fn error_text(text: &str) -> String {
    paint(RED, &format!("[{}] {}", tr("Error"), tr(text)))
}

pub fn report(error: &Error) {
    if let Some(front) = frontend::get() {
        front.line(Level::Error, &tr(&error.message));
        for hint in &error.hints {
            front.line(Level::Plain, &tr(hint));
        }
        return;
    }
    eprintln!("{}", error_text(&error.message));
    for hint in &error.hints {
        eprintln!("{}", tr(hint));
    }
}

pub fn line() {
    if frontend::get().is_none() {
        println!();
    }
}

pub fn read_line(prompt: &str) -> Result<String> {
    if let Some(front) = frontend::get() {
        return front.ask(prompt, false);
    }
    print!("{}", tr(prompt));
    io::stdout().flush().map_err(|e| Error::new(format!("cannot write the prompt: {}", e)))?;
    let mut line = String::new();
    let read = io::stdin()
        .read_line(&mut line)
        .map_err(|e| Error::new(format!("cannot read the answer: {}", e)))?;
    if read == 0 {
        return Err(Error::new("no answer was read (stdin is closed)"));
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

pub fn pause() -> Result<()> {
    if let Some(front) = frontend::get() {
        return front.pause();
    }
    input("Press Enter/Return to continue (or press Ctrl+C to cancel)");
    read_line("")?;
    Ok(())
}

pub fn select(options: &[&str]) -> Result<usize> {
    select_menu("Select an option", &[], options)
}

pub fn select_menu(title: &str, status: &[String], options: &[&str]) -> Result<usize> {
    if options.is_empty() {
        return Err(Error::new("the menu has no options"));
    }
    if let Some(front) = frontend::get() {
        return front.menu(title, status, options);
    }
    if TUI.load(Ordering::Relaxed) {
        match crate::tui::select(title, status, options, COLOR.load(Ordering::Relaxed).then(|| PALETTE.get()), ANIMATE.load(Ordering::Relaxed)) {
            Ok(choice) => return Ok(choice),
            Err(error) if error.kind() == io::ErrorKind::Interrupted =>
                return Err(Error::new(tr("Action canceled").into_owned())),
            Err(error) => {
                TUI.store(false, Ordering::Relaxed);
                trace(&format!("TUI: {}", error));
            }
        }
    }
    if !status.is_empty() {
        clear();
    }
    for line in status {
        print(line);
    }
    print(&format!(" > {}", tr(title)));
    for (i, option) in options.iter().enumerate() {
        println!("  {}) {}", i + 1, tr(option));
    }
    loop {
        input("Select your option:");
        let answer = read_line("> ")?;
        match answer.trim().parse::<usize>() {
            Ok(n) if n >= 1 && n <= options.len() => return Ok(n - 1),
            _ => warn("Invalid option. Enter the number shown in the list."),
        }
    }
}

pub fn confirm_with_details(prompt: &str, details: &[String], default: bool) -> Result<bool> {
    if let Some(front) = frontend::get() {
        return front.confirm(prompt, details, default);
    }
    if TUI.load(Ordering::Relaxed) {
        let options = if default { ["Yes", "No"] } else { ["No", "Yes"] };
        return select_menu(prompt, details, &options).map(|choice| options[choice] == "Yes");
    }
    for detail in details {
        print(detail);
    }
    confirm(prompt, default)
}

pub fn confirm(prompt: &str, default: bool) -> Result<bool> {
    if let Some(front) = frontend::get() {
        return front.confirm(prompt, &[], default);
    }
    let hint = match (language(), default) {
        (Language::Russian, true) => "Д/н",
        (Language::Russian, false) => "д/Н",
        (Language::Chinese, true) => "是/否，默认是",
        (Language::Chinese, false) => "是/否，默认否",
        (_, true) => "Y/n",
        (_, false) => "y/N",
    };
    loop {
        let answer = read_line(&format!("{} ({}) ", paint(YELLOW, &tr(prompt)), hint))?;
        let answer = answer.trim().to_lowercase();
        if answer.is_empty() {
            return Ok(default);
        }
        match answer.as_str() {
            "y" | "yes" | "д" | "да" | "是" => return Ok(true),
            "n" | "no" | "н" | "нет" | "否" => return Ok(false),
            _ => warn("Enter y or n."),
        }
    }
}

pub fn select_yesno(default: bool) -> Result<bool> {
    confirm("Select Y to continue, N to cancel", default)
}

pub fn exit_message(version: &str, platform: &str) {
    line();
    print("* Save the terminal output now if needed.");
    print(&format!("* rust-ios-kit {}", version));
    if !platform.is_empty() {
        print(&format!("* Platform: {}", platform));
    }
}

pub fn read_password(prompt: &str) -> Result<String> {
    if let Some(front) = frontend::get() {
        return front.ask(prompt, true);
    }
    if !io::stdin().is_terminal() {
        return read_line(prompt);
    }
    read_console_password(prompt)
}

#[cfg(not(windows))]
fn read_console_password(prompt: &str) -> Result<String> {
    let stty = |mode: &str| match std::process::Command::new("stty").arg(mode).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(Error::new(format!("cannot change console echo: stty {status}"))),
        Err(error) => Err(Error::new(format!("cannot change console echo: {error}"))),
    };
    // asking with the echo on would put the password on screen, so a failure stops here
    stty("-echo")?;
    let result = read_line(prompt);
    let restored = stty("echo");
    println!();
    restored.and(result)
}

#[cfg(windows)]
fn read_console_password(prompt: &str) -> Result<String> {
    use std::ffi::c_void;
    use std::io::Error as IoError;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: *mut c_void, mode: u32) -> i32;
    }

    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    let stdin = io::stdin();
    let handle = stdin.as_raw_handle();
    let mut mode = 0;
    // stdin owns the console handle throughout the read
    if unsafe { GetConsoleMode(handle, &mut mode) } == 0
        || unsafe { SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT) } == 0
    {
        return Err(Error::new(format!("cannot turn off console echo: {}", IoError::last_os_error())));
    }
    let result = read_line(prompt);
    if unsafe { SetConsoleMode(handle, mode) } == 0 {
        return Err(Error::new(format!("cannot restore console echo: {}", IoError::last_os_error())));
    }
    println!();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_can_be_turned_off() {
        init(true, false);
        assert_eq!(paint(RED, "x"), "x");
    }
}
