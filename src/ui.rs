use crate::error::{Error, Result};
use crate::frontend::{self, Level};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static DEBUG: AtomicBool = AtomicBool::new(false);

static LANGUAGE: AtomicU8 = AtomicU8::new(0);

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

pub fn set_language(language: Language) {
    LANGUAGE.store(language as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    Language::ALL[LANGUAGE.load(Ordering::Relaxed) as usize]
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

pub fn init(debug: bool) {
    DEBUG.store(debug, Ordering::Relaxed);
}

pub fn debug() -> bool {
    DEBUG.load(Ordering::Relaxed)
}

fn window() -> Result<&'static dyn frontend::Frontend> {
    frontend::get().map(|front| front.as_ref()).ok_or_else(|| Error::new("no window is attached"))
}

fn line(level: Level, text: &str) {
    if let Some(front) = frontend::get() {
        front.line(level, &tr(text));
    } else {
        eprintln!("{text}");
    }
}

pub fn trace(text: &str) {
    if debug() {
        line(Level::Trace, text);
    }
}

pub fn print(text: &str) {
    line(Level::Plain, text);
}

pub fn log(text: &str) {
    line(Level::Log, text);
}

pub fn warn(text: &str) {
    line(Level::Warn, text);
}

pub fn countdown(text: &str, left: u32, total: u32) {
    if let Some(front) = frontend::get() {
        front.countdown(text, left, total);
    } else {
        eprintln!("{text} {left}");
    }
}

pub fn report(error: &Error) {
    line(Level::Error, &error.message);
    for hint in &error.hints {
        print(hint);
    }
}

pub fn read_line(prompt: &str) -> Result<String> {
    window()?.ask(prompt, false)
}

pub fn read_password(prompt: &str) -> Result<String> {
    window()?.ask(prompt, true)
}

pub fn pause() -> Result<()> {
    window()?.pause()
}

pub fn select(options: &[&str]) -> Result<usize> {
    select_menu("Select an option", &[], options)
}

pub fn select_menu(title: &str, status: &[String], options: &[&str]) -> Result<usize> {
    if options.is_empty() {
        return Err(Error::new("the menu has no options"));
    }
    window()?.menu(title, status, options)
}

pub fn confirm_with_details(prompt: &str, details: &[String], default: bool) -> Result<bool> {
    window()?.confirm(prompt, details, default)
}

pub fn confirm(prompt: &str, default: bool) -> Result<bool> {
    confirm_with_details(prompt, &[], default)
}

pub fn select_yesno(default: bool) -> Result<bool> {
    confirm("Select Y to continue, N to cancel", default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_fail_without_a_window() {
        assert!(select(&["Exit"]).is_err());
        assert!(confirm("Continue?", true).is_err());
        assert!(read_line("Name").is_err());
        assert!(read_password("Password").is_err());
    }
}
