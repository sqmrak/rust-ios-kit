use crate::shapes::{self, Kind};
use crate::theme::{text_font, Palette};
use crate::{icons, widgets};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Pos2, Rect, Sense, Ui};
use rik::ui::{tr, Language};

pub fn picker(ui: &mut Ui, p: &Palette, current: &mut Language) {
    let button = widgets::icon_button(ui, p, icons::LANGUAGE, &tr("Language"), false);
    let frame = egui::Frame::popup(ui.style()).fill(p.container_high).corner_radius(22).inner_margin(8);
    egui::Popup::menu(&button).align(egui::RectAlign::BOTTOM_END).frame(frame).width(212.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for language in Language::ALL {
            let name = match language {
                Language::English => "English",
                Language::Russian => "Русский",
                Language::Chinese => "简体中文",
            };
            let selected = language == *current;
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
            if selected || response.hovered() || response.has_focus() {
                let fill = if selected { p.secondary_container } else { p.container_highest };
                ui.painter().rect_filled(rect, CornerRadius::same(18), fill);
            }
            let at = |x| pos2(rect.left() + x, rect.center().y);
            flag(ui, at(28.0), language);
            let ink = if selected { p.on_secondary_container } else { p.on_surface };
            ui.painter().text(at(58.0), Align2::LEFT_CENTER, name, text_font(17.0), ink);
            if selected {
                widgets::glyph(ui, rect.right_center() - vec2(24.0, 0.0), icons::CHECK, 22.0, ink);
            }
            if response.clicked() {
                *current = language;
                ui.close();
            }
        }
    });
}

fn flag(ui: &Ui, center: Pos2, language: Language) {
    let size = 36.0;
    let painter = ui.painter();
    let fill = |kind, color, clip| {
        shapes::paint(&painter.with_clip_rect(clip), center, size, kind, kind, 0.0, 0.0, color);
    };
    let stripe = |y, height| Rect::from_center_size(center + vec2(0.0, y), vec2(40.0, height));
    match language {
        Language::Russian => {
            fill(Kind::Cookie12, Color32::WHITE, stripe(0.0, 40.0));
            fill(Kind::Cookie12, Color32::from_rgb(0, 57, 166), stripe(0.0, 12.0));
            fill(Kind::Cookie12, Color32::from_rgb(213, 43, 30), stripe(13.0, 14.0));
        }
        Language::English => {
            fill(Kind::Clover8, Color32::from_rgb(1, 33, 105), stripe(0.0, 40.0));
            let red = Color32::from_rgb(200, 16, 46);
            for (color, width) in [(Color32::WHITE, 6.0), (red, 2.0)] {
                for x in [-10.5, 10.5] {
                    let d = vec2(x, 10.5);
                    painter.line_segment([center - d, center + d], (width, color));
                }
            }
            for (color, width) in [(Color32::WHITE, 10.0), (red, 6.0)] {
                fill(Kind::Clover8, color, stripe(0.0, width));
                fill(Kind::Clover8, color, Rect::from_center_size(center, vec2(width, 40.0)));
            }
        }
        Language::Chinese => {
            fill(Kind::Cookie12, Color32::from_rgb(222, 41, 16), stripe(0.0, 40.0));
            let gold = Color32::from_rgb(255, 222, 0);
            let star = center - vec2(8.0, 6.0);
            let point = |i: usize| star + egui::Vec2::angled((i as f32 * 0.4 - 0.5) * std::f32::consts::PI) * 5.0;
            for i in 0..5 {
                painter.add(egui::Shape::convex_polygon(vec![star, point(i), point(i + 2)], gold, egui::Stroke::NONE));
            }
            for (x, y) in [(-2.0, -13.0), (2.0, -9.0), (2.0, -4.0), (-2.0, 0.0)] {
                painter.circle_filled(center + vec2(x, y), 1.3, gold);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_chinese_from_the_toolbar() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let p = Palette::new(false);
        let mut current = Language::English;
        let mut frame = |pos, pressed: Option<bool>| {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 320.0))),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                });
            }
            let mut output = ctx.run_ui(input, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| picker(ui, &p, &mut current));
            });
            output.textures_delta.clear();
        };
        for pos in [pos2(378.0, 22.0), pos2(300.0, 190.0)] {
            frame(pos, None);
            frame(pos, Some(true));
            frame(pos, Some(false));
        }
        assert_eq!(current, Language::Chinese);
        assert!(!egui::Popup::is_any_open(&ctx));
    }
}
