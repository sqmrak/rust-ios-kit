use crate::icons;
use crate::motion::{self, Spring};
use crate::shapes::{self, Kind};
use crate::theme::{icon_font, mix, text_font, Palette};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui};

pub fn glyph(ui: &Ui, center: egui::Pos2, icon: char, size: f32, color: Color32) {
    ui.painter().text(center, Align2::CENTER_CENTER, icon, icon_font(size), color);
}

// round at rest, squarer while hovered or pressed
pub fn icon_button(ui: &mut Ui, p: &Palette, icon: char, label: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hot = response.hovered() || response.has_focus();
    let t = motion::animate_bool(ui.ctx(), response.id.with("hot"), hot, Spring::SNAPPY);
    let down = motion::animate_bool(ui.ctx(), response.id.with("down"), response.is_pointer_button_down_on(), Spring::BOUNCY);
    let radius = (22.0 - 8.0 * t - 4.0 * down).clamp(8.0, 22.0);
    let fill = if selected { p.secondary_container } else { mix(p.surface, p.container_highest, t) };
    ui.painter().rect_filled(rect.shrink(2.0 * down), CornerRadius::same(radius as u8), fill);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, CornerRadius::same(radius as u8), Stroke::new(2.0, p.primary), StrokeKind::Outside);
    }
    glyph(ui, rect.center(), icon, 22.0, if selected { p.on_secondary_container } else { p.on_surface_variant });
    response.on_hover_text(label)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Emphasis {
    Filled,
    Tonal,
    Danger,
}

pub fn button(ui: &mut Ui, p: &Palette, text: &str, emphasis: Emphasis) -> Response {
    let (fill, ink) = match emphasis {
        Emphasis::Filled => (p.primary, p.on_primary),
        Emphasis::Tonal => (p.secondary_container, p.on_secondary_container),
        Emphasis::Danger => (p.error_container, p.on_error_container),
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), text_font(15.0), ink);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 48.0, 44.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    let hot = response.hovered() || response.has_focus();
    let t = motion::animate_bool(ui.ctx(), response.id.with("hot"), hot, Spring::SNAPPY);
    let down = motion::animate_bool(ui.ctx(), response.id.with("down"), response.is_pointer_button_down_on(), Spring::BOUNCY);
    let radius = (22.0 - 6.0 * t - 6.0 * down).clamp(10.0, 22.0) as u8;
    let body = rect.expand2(vec2(3.0 * down, -2.0 * down));
    ui.painter().rect_filled(body, CornerRadius::same(radius), mix(fill, ink, 0.08 * t));
    if response.has_focus() {
        ui.painter().rect_stroke(body.expand(3.0), CornerRadius::same(radius + 3), Stroke::new(2.0, p.primary), StrokeKind::Outside);
    }
    ui.painter().galley(body.center() - galley.size() / 2.0, galley, ink);
    response
}

pub fn chip(ui: &mut Ui, fill: Color32, ink: Color32, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), text_font(13.0), ink);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 22.0, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
}

// 0 to 1 with an overshoot, each index starts a little after the one before
pub fn entrance(ui: &Ui, id: Id, index: usize) -> f32 {
    if ui.ctx().global_style().animation_time == 0.0 {
        return 1.0;
    }
    let now = ui.input(|input| input.time);
    let born = ui.ctx().data_mut(|data| *data.get_temp_mut_or_insert_with(id.with("born"), || now));
    let started = now - born >= index as f64 * 0.035;
    if !started {
        ui.ctx().request_repaint();
    }
    motion::animate_from(ui.ctx(), id.with("in"), 0.0, if started { 1.0 } else { 0.0 }, Spring::BOUNCY)
}

const BADGES: [Kind; 6] = [Kind::Cookie9, Kind::Clover4, Kind::Cookie6, Kind::Cookie12, Kind::Clover8, Kind::Cookie4];

pub struct Card<'a> {
    pub label: &'a str,
    pub icon: char,
    pub index: usize,
    pub selected: bool,
}

// one menu entry: a shape badge and its name, the badge turns into another shape under the pointer
pub fn option_card(ui: &mut Ui, p: &Palette, width: f32, id: Id, card: Card<'_>) -> Response {
    let (slot, _) = ui.allocate_exact_size(vec2(width, 92.0), Sense::hover());
    let response = ui.interact(slot, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, card.label));
    let entered = entrance(ui, id, card.index);
    let hot = response.hovered() || response.has_focus() || card.selected;
    let t = motion::animate_bool(ui.ctx(), id.with("hot"), hot, Spring::SNAPPY);
    let down = motion::animate_bool(ui.ctx(), id.with("down"), response.is_pointer_button_down_on(), Spring::BOUNCY);
    let scale = (0.86 + 0.14 * entered) * (1.0 - 0.03 * down);
    let rect = Rect::from_center_size(slot.center() + vec2(0.0, 18.0 * (1.0 - entered)), slot.size() * scale);
    let alpha = entered.clamp(0.0, 1.0);
    let radius = (20.0 + 14.0 * t).clamp(12.0, 34.0) as u8;
    let base = mix(p.container, p.secondary_container, t);
    ui.painter().rect_filled(rect, CornerRadius::same(radius), base.gamma_multiply(alpha));
    if response.has_focus() || card.selected {
        ui.painter().rect_stroke(rect, CornerRadius::same(radius), Stroke::new(2.0, p.primary), StrokeKind::Inside);
    }
    let badge = pos2(rect.left() + 46.0, rect.center().y);
    let kind = BADGES[card.index % BADGES.len()];
    let fill = mix(p.primary_container, p.primary, t);
    shapes::paint(ui.painter(), badge, 56.0 * scale, kind, Kind::Cookie12, t.clamp(0.0, 1.0), t * 0.6, fill.gamma_multiply(alpha));
    glyph(ui, badge, card.icon, 24.0, mix(p.on_primary_container, p.on_primary, t).gamma_multiply(alpha));
    let ink = mix(p.on_surface, p.on_secondary_container, t).gamma_multiply(alpha);
    let left = rect.left() + 86.0;
    let galley = ui.painter().layout(card.label.to_string(), text_font(16.0), ink, (rect.right() - left - 14.0).max(40.0));
    ui.painter().galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, ink);
    response
}

// a full width row with a material switch
pub fn switch_row(ui: &mut Ui, p: &Palette, width: f32, id: Id, label: &str, on: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 60.0), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let hot = motion::animate_bool(ui.ctx(), id.with("hot"), response.hovered() || response.has_focus(), Spring::SNAPPY);
    ui.painter().rect_filled(rect, CornerRadius::same(20), mix(p.container, p.container_highest, hot));
    ui.painter().text(rect.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, label, text_font(16.0), p.on_surface);
    let t = motion::animate_bool(ui.ctx(), id.with("switch"), on, Spring::BOUNCY);
    let state = t.clamp(0.0, 1.0);
    let held = motion::animate_bool(ui.ctx(), id.with("held"), response.is_pointer_button_down_on(), Spring::SNAPPY);
    let track = Rect::from_center_size(rect.right_center() - vec2(46.0, 0.0), vec2(52.0, 32.0));
    ui.painter().rect_filled(track, CornerRadius::same(16), mix(p.container_highest, p.primary, state));
    ui.painter().rect_stroke(track, CornerRadius::same(16), Stroke::new(2.0 * (1.0 - state), p.outline), StrokeKind::Inside);
    let size = 16.0 + 8.0 * state + 4.0 * held;
    let center = pos2(track.left() + 16.0 + t.clamp(-0.1, 1.12) * 20.0, track.center().y);
    ui.painter().circle_filled(center, size / 2.0, mix(p.outline, p.on_primary, state));
    if state > 0.3 {
        glyph(ui, center, icons::CHECK, 16.0, p.primary.gamma_multiply(state));
    }
    response
}

// the shape morphs from a circle to a cookie and back while it turns
pub fn loader(ui: &mut Ui, p: &Palette, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let moving = ui.ctx().global_style().animation_time > 0.0;
    let time = if moving { ui.input(|input| input.time) as f32 } else { 0.0 };
    let phase = (time * 0.7).fract();
    const CYCLE: [Kind; 4] = [Kind::Cookie9, Kind::Clover4, Kind::SoftBurst, Kind::Cookie4];
    let step = (time * 0.7) as usize;
    let eased = phase * phase * (3.0 - 2.0 * phase);
    shapes::paint(ui.painter(), rect.center(), size * 0.92, CYCLE[step % 4], CYCLE[(step + 1) % 4], eased, time * 1.8, p.primary);
    if moving {
        ui.ctx().request_repaint();
    }
}

pub fn progress(ui: &mut Ui, p: &Palette, width: f32, value: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 10.0), Sense::hover());
    let value = motion::animate(ui.ctx(), ui.scope_id().with("progress"), value, Spring::SMOOTH).clamp(0.0, 1.0);
    ui.painter().rect_filled(rect, CornerRadius::same(5), p.secondary_container);
    if value > 0.0 {
        let done = Rect::from_min_size(rect.min, vec2((rect.width() * value).max(10.0), rect.height()));
        ui.painter().rect_filled(done, CornerRadius::same(5), p.primary);
    }
    ui.painter().circle_filled(rect.right_center() - vec2(5.0, 0.0), 2.5, p.primary);
}

// the seconds of a button step: a draining ring around a shape that hops on every tick
pub fn countdown(ui: &mut Ui, p: &Palette, left: u32, total: u32, since_tick: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(200.0, 200.0), Sense::hover());
    let center = rect.center();
    let moving = ui.ctx().global_style().animation_time > 0.0;
    let part = if total == 0 { 0.0 } else { (left as f32 - if moving { since_tick.min(1.0) } else { 0.0 }) / total as f32 };
    let pop = if moving { (1.0 - since_tick * 4.0).max(0.0) } else { 0.0 };
    shapes::paint(ui.painter(), center, 140.0 + 14.0 * pop, Kind::Cookie12, Kind::Cookie9, pop, left as f32 * 0.35, p.tertiary_container);
    let points: Vec<egui::Pos2> = (0..=96)
        .map(|i| {
            let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * part.clamp(0.0, 1.0) * i as f32 / 96.0;
            center + vec2(angle.cos(), angle.sin()) * 92.0
        })
        .collect();
    ui.painter().add(egui::Shape::line(points, Stroke::new(10.0, p.tertiary)));
    ui.painter().text(center, Align2::CENTER_CENTER, left, text_font(64.0 + 10.0 * pop), p.on_tertiary_container);
    if moving {
        ui.ctx().request_repaint();
    }
}
