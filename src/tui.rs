use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{
        Attribute, Color, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor,
    },
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, Stdout, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Once,
};
use std::time::{Duration, Instant};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::ui::{self, tr};

const TRANSITION: Duration = Duration::from_millis(180);
const FRAME: Duration = Duration::from_millis(20);

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PANIC_HOOK: Once = Once::new();

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    background: [u8; 3],
    accent: [u8; 3],
    text: [u8; 3],
    selection_text: [u8; 3],
    explicit_roles: [bool; 4],
}

const ACCENT: usize = 2;
const SELECTION_TEXT: usize = 3;
const DEFAULT_ACCENT: [u8; 3] = [95, 229, 205];
const BANNER: [&str; 5] = [
    r"   ___           __      __                              __ ___ __",
    r"  / _ \__ _____ / /_____/ /  ___ ___ ____ _______ ______/ //_(_) /_",
    r" / , _/ // (_-</ __/___/ /__/ -_) _ `/ _ `/ __/ // /___/ ,< / / __/",
    r"/_/|_|\_,_/___/\__/   /____/\__/\_, /\_,_/\__/\_, /   /_/|_/_/\__/",
    r"                               /___/         /___/",
];

const fn tint([r, g, b]: [u8; 3], base: u8, weight: u16) -> [u8; 3] {
    [
        base + (r as u16 * weight / 100) as u8,
        base + (g as u16 * weight / 100) as u8,
        base + (b as u16 * weight / 100) as u8,
    ]
}

fn contrasting_text(rgb: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if luminance > 0.179 {
        [0; 3]
    } else {
        [255; 3]
    }
}

const COLOR_ROLES: [(&str, &str); 4] = [
    ("background", "Background"),
    ("text", "Text"),
    ("accent", "Accent"),
    ("selection-text", "Selected text"),
];

fn rgb_from_hex(hex: &str) -> Option<[u8; 3]> {
    let hex = hex.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(std::array::from_fn(|i| {
        u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()
    }))
}

impl Palette {
    pub(crate) const DEFAULT: Self = Self {
        background: tint(DEFAULT_ACCENT, 14, 8),
        accent: DEFAULT_ACCENT,
        text: tint(DEFAULT_ACCENT, 151, 26),
        selection_text: [0; 3],
        explicit_roles: [false; 4],
    };

    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        let mut palette = Self::DEFAULT;
        let mut legacy_accent = None;
        for entry in value.split(',') {
            let (role, hex) = entry
                .trim()
                .split_once('=')
                .ok_or_else(|| format!("expected role=#RRGGBB, got {:?}", entry))?;
            let role = role.trim();
            let rgb = rgb_from_hex(hex)
                .ok_or_else(|| format!("invalid RGB color for {}: {:?}", role, hex))?;
            if role == "selection" {
                legacy_accent = Some(rgb);
                continue;
            }
            let index = COLOR_ROLES
                .iter()
                .position(|(key, _)| *key == role)
                .ok_or_else(|| format!("unknown TUI color role {:?}", role))?;
            palette.set_channel(index, rgb);
        }
        // older configurations can supply the accent under the selection key
        if let Some(rgb) = legacy_accent.filter(|_| !palette.explicit_roles[ACCENT]) {
            palette.set_channel(ACCENT, rgb);
        }
        Ok(palette)
    }

    fn channel(&mut self, index: usize) -> &mut [u8; 3] {
        [
            &mut self.background,
            &mut self.text,
            &mut self.accent,
            &mut self.selection_text,
        ][index]
    }

    fn set_channel(&mut self, index: usize, rgb: [u8; 3]) {
        *self.channel(index) = rgb;
        self.explicit_roles[index] = true;
        self.refresh_automatic();
    }

    fn reset_channel(&mut self, index: usize) {
        self.explicit_roles[index] = false;
        if index == ACCENT {
            self.accent = DEFAULT_ACCENT;
        }
        self.refresh_automatic();
    }

    fn refresh_automatic(&mut self) {
        // dark surfaces and lighter text share the hue while keeping contrast
        let colors = [
            tint(self.accent, 14, 8),
            tint(self.accent, 151, 26),
            self.accent,
            contrasting_text(self.accent),
        ];
        for (index, rgb) in colors.into_iter().enumerate() {
            if !self.explicit_roles[index] {
                *self.channel(index) = rgb;
            }
        }
    }

    fn highlight(self, elapsed: Duration) -> [u8; 3] {
        let weight = 88 + 12 * elapsed.min(TRANSITION).as_millis() / TRANSITION.as_millis();
        std::array::from_fn(|i| {
            ((u128::from(self.background[i]) * (100 - weight)
                + u128::from(self.accent[i]) * weight)
                / 100) as u8
        })
    }
}

fn color([r, g, b]: [u8; 3]) -> Color {
    Color::Rgb { r, g, b }
}

struct Screen;

fn restore_screen() {
    if ACTIVE.swap(false, Ordering::Relaxed) {
        let _ = execute!(
            io::stdout(),
            ResetColor,
            SetAttribute(Attribute::Reset),
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

impl Screen {
    fn enter() -> io::Result<Self> {
        PANIC_HOOK.call_once(|| {
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                restore_screen();
                previous(info);
            }));
        });
        terminal::enable_raw_mode()?;
        ACTIVE.store(true, Ordering::Relaxed);
        let screen = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        restore_screen();
    }
}

pub fn select(
    title: &str,
    status: &[String],
    options: &[&str],
    mut palette: Option<Palette>,
    animate: bool,
) -> io::Result<usize> {
    let _screen = Screen::enter()?;
    let mut out = io::stdout();
    let mut selected = 0;
    let mut changed = Instant::now();
    loop {
        let elapsed = if animate {
            changed.elapsed()
        } else {
            TRANSITION
        };
        let viewport = terminal::size()?;
        draw(
            &mut out, title, status, options, selected, palette, elapsed, viewport, None,
        )?;
        let timeout = if elapsed < TRANSITION {
            FRAME
        } else {
            Duration::from_secs(60)
        };
        if !event::poll(timeout)? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        let next = match key.code {
            KeyCode::Char('c') | KeyCode::Char('с')
                if key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            KeyCode::Enter
                if key.kind == KeyEventKind::Press && viewport.0 >= 12 && viewport.1 >= 5 =>
            {
                return Ok(selected)
            }
            KeyCode::Esc => {
                if let Some(back) = options
                    .iter()
                    .position(|label| matches!(*label, "Go Back" | "Exit" | "No"))
                {
                    return Ok(back);
                }
                selected
            }
            KeyCode::Up => (selected + options.len() - 1) % options.len(),
            KeyCode::Down => (selected + 1) % options.len(),
            KeyCode::Home => 0,
            KeyCode::End => options.len() - 1,
            KeyCode::F(2) if key.kind == KeyEventKind::Press => {
                ui::cycle_language();
                selected
            }
            KeyCode::F(3) if key.kind == KeyEventKind::Press => {
                if let Some(colors) = &mut palette {
                    edit_palette(&mut out, colors)?;
                    ui::set_palette(*colors);
                }
                selected
            }
            KeyCode::Char(key @ '1'..='9') => {
                let index = key as usize - '1' as usize;
                if index < options.len() {
                    index
                } else {
                    selected
                }
            }
            _ => selected,
        };
        if next != selected {
            selected = next;
            changed = Instant::now();
        }
    }
}

fn edit_palette(out: &mut Stdout, palette: &mut Palette) -> io::Result<()> {
    let mut selected = 0;
    let mut input: Option<String> = None;
    loop {
        let options: Vec<_> = COLOR_ROLES
            .iter()
            .enumerate()
            .map(|(index, (_, label))| {
                let [r, g, b] = *palette.channel(index);
                let value = match &input {
                    Some(hex) if index == selected => format!("#{}▏", hex),
                    _ => format!("#{:02X}{:02X}{:02X}", r, g, b),
                };
                let source = if palette.explicit_roles[index] {
                    "Custom"
                } else {
                    "Auto"
                };
                format!("{}   {}   {}", tr(label), value, tr(source))
            })
            .collect();
        let options: Vec<_> = options.iter().map(String::as_str).collect();
        let legend = if input.is_some() {
            "Enter Apply   Esc Cancel"
        } else {
            "↑↓ Color   Enter Edit   Del Reset   Esc Back"
        };
        draw(
            out,
            "Colors",
            &[],
            &options,
            selected,
            Some(*palette),
            TRANSITION,
            terminal::size()?,
            Some(legend),
        )?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        if matches!(key.code, KeyCode::Char('c' | 'с'))
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        if let Some(hex) = &mut input {
            match key.code {
                KeyCode::Char(ch) if ch.is_ascii_hexdigit() && hex.len() < 6 => {
                    hex.push(ch.to_ascii_uppercase())
                }
                KeyCode::Backspace => {
                    hex.pop();
                }
                KeyCode::Enter => {
                    if let Some(rgb) = rgb_from_hex(hex) {
                        palette.set_channel(selected, rgb);
                        input = None;
                    }
                }
                KeyCode::Esc => input = None,
                _ => {}
            }
        } else {
            match key.code {
                KeyCode::Up => selected = (selected + COLOR_ROLES.len() - 1) % COLOR_ROLES.len(),
                KeyCode::Down => selected = (selected + 1) % COLOR_ROLES.len(),
                KeyCode::Enter => input = Some(String::new()),
                KeyCode::Delete => palette.reset_channel(selected),
                KeyCode::Esc | KeyCode::F(3) => return Ok(()),
                _ => {}
            }
        }
    }
}

fn draw(
    out: &mut Stdout,
    title: &str,
    status: &[String],
    options: &[&str],
    selected: usize,
    palette: Option<Palette>,
    elapsed: Duration,
    (columns, rows): (u16, u16),
    footer: Option<&str>,
) -> io::Result<()> {
    if columns < 12 || rows < 5 {
        queue!(
            out,
            MoveTo(0, 0),
            Clear(ClearType::All),
            Print(clipped(&tr("Resize terminal"), columns.into()))
        )?;
        return out.flush();
    }
    let width = columns.saturating_sub(2).min(76);
    let left = 1;
    let wide = columns >= 52 && rows >= 11;
    let gap: u16 = if wide { 1 } else { 0 };
    let top = if wide { 1 } else { 0 };
    let banner_width = BANNER.iter().map(|line| line.len()).max().unwrap_or(0) as u16;
    let show_banner = title == "Main Menu" && width >= banner_width && rows >= 16;
    let heading_row = top
        + if show_banner {
            BANNER.len() as u16 + 1
        } else {
            0
        };
    let status_count = status.len().min(usize::from(rows.saturating_sub(7)));
    let reserved = 3 + gap + status_count as u16;
    let count = usize::from(rows.saturating_sub(heading_row + reserved))
        .max(1)
        .min(options.len());
    let start = selected
        .saturating_sub(count / 2)
        .min(options.len() - count);
    if let Some(palette) = palette {
        queue!(
            out,
            SetBackgroundColor(color(palette.background)),
            SetForegroundColor(color(palette.accent))
        )?;
    }
    queue!(out, MoveTo(0, 0), Clear(ClearType::All))?;
    if show_banner {
        for (index, line) in BANNER.iter().enumerate() {
            write_row(out, left, top + index as u16, banner_width, line)?;
        }
    }
    let heading = if !show_banner && wide && tr(title).width() + 22 <= width.into() {
        format!("  rust-ios-kit    /    {}", tr(title))
    } else {
        format!("  {}", tr(title))
    };
    write_row(out, left, heading_row, width, &heading)?;
    if let Some(palette) = palette {
        queue!(out, SetForegroundColor(color(palette.text)))?;
    }
    for (index, line) in status.iter().take(status_count).enumerate() {
        write_row(
            out,
            left,
            heading_row + 1 + index as u16,
            width,
            &format!("  {}", tr(line)),
        )?;
    }

    let first_row = heading_row + 1 + status_count as u16 + gap;
    for (visible, label) in options[start..start + count].iter().enumerate() {
        let index = start + visible;
        let active = index == selected;
        if active {
            if let Some(palette) = palette {
                let highlight = palette.highlight(elapsed);
                let text = if palette.explicit_roles[SELECTION_TEXT] {
                    palette.selection_text
                } else {
                    contrasting_text(highlight)
                };
                queue!(
                    out,
                    SetForegroundColor(color(text)),
                    SetBackgroundColor(color(highlight))
                )?;
            } else {
                queue!(out, SetAttribute(Attribute::Reverse))?;
            }
        } else if let Some(palette) = palette {
            queue!(out, SetForegroundColor(color(palette.text)))?;
        }
        let marker = if active { "▸" } else { " " };
        let row = format!(" {}  {:>2}   {}", marker, index + 1, tr(label));
        write_row(out, left, first_row + visible as u16, width, &row)?;
        queue!(out, SetAttribute(Attribute::Reset))?;
        if let Some(palette) = palette {
            queue!(out, SetBackgroundColor(color(palette.background)))?;
        }
    }
    if let Some(palette) = palette {
        queue!(out, SetForegroundColor(color(palette.accent)))?;
    }
    let legend = if let Some(footer) = footer {
        tr(footer)
    } else {
        let (full, compact) = if palette.is_some() {
            (
                "↑↓ Navigate   Enter Select   Esc Back   F2 Language   F3 Colors",
                "↑↓ Enter  Esc  F2  F3 Colors",
            )
        } else {
            (
                "↑↓ Navigate   Enter Select   Esc Back   F2 Language",
                "↑↓ Enter  Esc  F2 Language",
            )
        };
        let full = tr(full);
        if full.width() <= usize::from(width) {
            full
        } else {
            tr(compact)
        }
    };
    let (x, legend) = centered(&legend, columns);
    queue!(out, MoveTo(x, rows - 1), Print(legend))?;
    queue!(out, ResetColor)?;
    out.flush()
}

fn write_row(out: &mut Stdout, x: u16, y: u16, width: u16, text: &str) -> io::Result<()> {
    let text = clipped(text, width.into());
    let padding = usize::from(width).saturating_sub(text.width());
    queue!(out, MoveTo(x, y), Print(text), Print(" ".repeat(padding)))
}

fn centered(text: &str, columns: u16) -> (u16, String) {
    let text = clipped(text, columns.saturating_sub(2).into());
    let left = (columns - text.width() as u16) / 2;
    (left, text)
}

fn clipped(text: &str, width: usize) -> String {
    let mut cells = 0;
    text.chars()
        .filter(|ch| !ch.is_control())
        .take_while(|ch| {
            cells += ch.width().unwrap_or(0);
            cells <= width
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_footer_by_terminal_cells() {
        let (left, text) = centered("↑↓ Выбор   F2 Язык", 80);
        assert_eq!(u16::from(left) * 2 + text.width() as u16, 80);
        let (left, text) = centered("语言选项", 7);
        assert_eq!(left, 1);
        assert_eq!(text, "语言");
    }

    #[test]
    fn overrides_palette_roles_and_tints_the_background() {
        let palette = Palette::parse("accent=#FAB387,selection=394766").unwrap();
        assert_eq!(palette.accent, [250, 179, 135]);
        assert_eq!(palette.background, [34, 28, 24]);
        assert_eq!(palette.text, [216, 197, 186]);
        assert_eq!(palette.selection_text, [0; 3]);
        assert_eq!(palette.highlight(TRANSITION), [250, 179, 135]);
        assert!(Palette::parse("accent=ffffff,typo=abcdef").is_err());
        assert!(Palette::parse("text=☃☃").is_err());
    }
    #[test]
    fn accent_controls_highlight_in_either_order_and_preserves_background() {
        for value in [
            "background=101820,selection=223344,accent=FAB387",
            "accent=FAB387,background=101820,selection=223344",
        ] {
            let mut palette = Palette::parse(value).unwrap();
            palette.set_channel(ACCENT, [20, 120, 200]);
            assert_eq!(palette.background, [16, 24, 32]);
            assert_eq!(palette.highlight(TRANSITION), [20, 120, 200]);
        }
        let mut palette = Palette::parse("accent=FAB387").unwrap();
        assert_eq!(palette.highlight(TRANSITION), [250, 179, 135]);
        palette.set_channel(ACCENT, Palette::DEFAULT.accent);
        assert_eq!(palette.background, Palette::DEFAULT.background);
        assert_eq!(palette.highlight(TRANSITION), DEFAULT_ACCENT);
    }
    #[test]
    fn resetting_a_custom_channel_uses_the_current_accent() {
        let mut palette = Palette::parse("accent=FAB387,selection=223344,text=abcdef").unwrap();
        palette.reset_channel(1);
        assert_eq!(palette.highlight(TRANSITION), [250, 179, 135]);
        assert_eq!(palette.text, [216, 197, 186]);
        palette.reset_channel(ACCENT);
        assert_eq!(palette.highlight(TRANSITION), DEFAULT_ACCENT);
    }
    #[test]
    fn legacy_selection_is_an_accent_alias() {
        let palette = Palette::parse("selection=394766").unwrap();
        assert_eq!(palette.accent, [57, 71, 102]);
        assert_eq!(palette.highlight(TRANSITION), palette.accent);
    }
    #[test]
    fn auto_selection_uses_the_accent_with_contrasting_text() {
        let palette = Palette::parse("accent=FAB387").unwrap();
        assert_eq!(palette.highlight(TRANSITION), palette.accent);
        assert_eq!(palette.selection_text, [0; 3]);
        assert_eq!(
            Palette::parse("accent=112233").unwrap().selection_text,
            [255; 3]
        );
    }
}
