use crate::motion::{self, Spring};
use crate::theme::{mix, text_font, Palette};
use crate::widgets::{self, Emphasis};
use crate::{artwork, icons};
use eframe::egui::{self, vec2, Align, CornerRadius, Layout, RichText, Ui};
use rik::device::Mode;
use rik::ui::tr;
use std::path::Path;

pub fn card(ui: &mut Ui, p: &Palette, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(p.container_low).corner_radius(CornerRadius::same(28)).inner_margin(18).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(text_font(17.0)).color(p.on_surface));
        ui.add_space(8.0);
        add(ui);
    });
}

fn row(ui: &mut Ui, p: &Palette, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).color(p.on_surface_variant));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(p.on_surface));
        });
    });
}

// the screen diagonal of a drawing, its size is in millimetres
pub fn screen_inches(product: &str) -> Option<f32> {
    artwork::chassis(product).map(|chassis| chassis.screen.length() / 25.4)
}

pub fn facts(ui: &mut Ui, p: &Palette, product: &str) {
    card(ui, p, &tr("Model"), |ui| {
        let name = rik::device_db::product_name(product).unwrap_or(product);
        row(ui, p, &tr("Name"), name);
        row(ui, p, &tr("Identifier"), product);
        if let Some(model) = rik::device_db::model_for_product(product) {
            row(ui, p, &tr("Board"), model);
        }
        let last = rik::device::latest_image(product).or_else(|| rik::device::use_image(product));
        if let Some((version, build)) = last {
            row(ui, p, &tr("Last iOS"), &format!("{version} ({build})"));
        }
        if let Some(inches) = screen_inches(product) {
            row(ui, p, &tr("Screen"), &format!("{inches:.1}\""));
        }
    });
}

// a full width entry that opens a folder
pub fn folder_row(ui: &mut Ui, p: &Palette, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let hot = response.hovered() || response.has_focus();
    let t = motion::animate_bool(ui.ctx(), response.id.with("hot"), hot, Spring::SNAPPY);
    let radius = (20.0 - 8.0 * t).clamp(10.0, 20.0) as u8;
    ui.painter().rect_filled(rect, CornerRadius::same(radius), mix(p.container_high, p.secondary_container, t));
    let at = |x: f32| egui::pos2(x, rect.center().y);
    widgets::glyph(ui, at(rect.left() + 24.0), FOLDER, 20.0, p.primary);
    ui.painter().text(at(rect.left() + 46.0), egui::Align2::LEFT_CENTER, name, text_font(15.0), p.on_surface);
    response
}

// opens a folder in the file manager of the system
pub fn open_folder(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map_err(|error| format!("{program}: {error}"))?;
    // reaped off the ui thread so the finished process does not linger
    std::thread::spawn(move || child.wait());
    Ok(())
}

// the families that differ in how dfu mode is entered, with one product of each
const FAMILIES: [(&str, &str); 3] = [
    ("Home button", "iPhone5,1"),
    ("iPhone 7", "iPhone9,1"),
    ("No Home button", "iPhone10,3"),
];

pub fn family_of(product: &str) -> usize {
    if rik::dfu::uses_volume_keys(product) {
        2
    } else if product.starts_with("iPhone9,") || product == "iPod9,1" {
        1
    } else {
        0
    }
}

pub fn dfu_guide(ui: &mut Ui, p: &Palette, selected: &mut usize) {
    card(ui, p, &tr("How to enter DFU mode"), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (index, (english, _)) in FAMILIES.iter().enumerate() {
                let emphasis = if index == *selected { Emphasis::Filled } else { Emphasis::Tonal };
                if widgets::button(ui, p, &tr(english), emphasis).clicked() {
                    *selected = index;
                }
            }
        });
        ui.add_space(8.0);
        let product = FAMILIES[(*selected).min(FAMILIES.len() - 1)].1;
        for (number, step) in rik::dfu::plan(product, Mode::Normal).iter().enumerate() {
            ui.horizontal(|ui| {
                let (badge, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
                ui.painter().circle_filled(badge.center(), 15.0, p.primary_container);
                ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, number + 1, text_font(14.0), p.on_primary_container);
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(RichText::new(tr(step.text)).color(p.on_surface)).wrap());
                    let seconds = tr("s");
                    ui.label(RichText::new(format!("{} {seconds}", step.seconds)).color(p.on_surface_variant).small());
                });
            });
        }
    });
}

const FOLDER: char = '\u{e2c8}';
pub const SAVE: char = '\u{e161}';
pub const DELETE: char = '\u{e872}';

#[derive(Default)]
pub struct LogActions {
    pub copy: bool,
    pub save: bool,
    pub clear: bool,
    pub close: bool,
}

pub fn log_header(ui: &mut Ui, p: &Palette) -> LogActions {
    let mut actions = LogActions::default();
    ui.horizontal(|ui| {
        ui.set_height(44.0);
        ui.label(RichText::new(tr("Log")).font(text_font(17.0)).color(p.on_surface));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = |ui: &mut Ui, icon, name: &str| widgets::icon_button(ui, p, icon, name, false).clicked();
            actions.close = button(ui, icons::CLOSE, &tr("Close"));
            actions.clear = button(ui, DELETE, &tr("Clear"));
            actions.save = button(ui, SAVE, &tr("Save to file"));
            actions.copy = button(ui, icons::COPY, &tr("Copy"));
        });
    });
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_shows_its_own_buttons() {
        for (index, (_, product)) in FAMILIES.iter().enumerate() {
            assert_eq!(family_of(product), index, "{product}");
            assert!(!rik::dfu::plan(product, Mode::Normal).is_empty());
        }
    }

    #[test]
    fn screens_have_the_advertised_diagonal() {
        assert!((screen_inches("iPhone3,1").unwrap() - 3.5).abs() < 0.1);
        assert!(screen_inches("AppleTV3,1").is_none());
    }
}
