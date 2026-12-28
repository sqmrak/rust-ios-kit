// material 3 color roles from one seed, applied to egui
use crate::icons;
use crate::material::{self, Rgb, Scheme};
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use eframe::egui::epaint::text::{FontTweak, HintingTarget, SmoothHinting};
use std::sync::Arc;

pub const SEED: Rgb = [0xd0, 0x4a, 0x7c];
const RUBIK: &[u8] = include_bytes!("../assets/Rubik-Regular.ttf");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub tertiary: Color32,
    pub tertiary_container: Color32,
    pub on_tertiary_container: Color32,
    pub error: Color32,
    pub error_container: Color32,
    pub on_error_container: Color32,
    pub surface: Color32,
    pub container_low: Color32,
    pub container: Color32,
    pub container_high: Color32,
    pub container_highest: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,
}

fn color(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        let s: Scheme = material::scheme(SEED, dark);
        Self {
            dark,
            primary: color(s.primary),
            on_primary: color(s.on_primary),
            primary_container: color(s.primary_container),
            on_primary_container: color(s.on_primary_container),
            secondary_container: color(s.secondary_container),
            on_secondary_container: color(s.on_secondary_container),
            tertiary: color(s.tertiary),
            tertiary_container: color(s.tertiary_container),
            on_tertiary_container: color(s.on_tertiary_container),
            error: color(s.error),
            error_container: color(s.error_container),
            on_error_container: color(s.on_error_container),
            surface: color(s.surface),
            container_low: color(s.surface_container_low),
            container: color(s.surface_container),
            container_high: color(s.surface_container_high),
            container_highest: color(s.surface_container_highest),
            on_surface: color(s.on_surface),
            on_surface_variant: color(s.on_surface_variant),
            outline: color(s.outline),
            outline_variant: color(s.outline_variant),
        }
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

pub fn text_font(size: f32) -> FontId {
    let family = if size >= 16.0 { FontFamily::Name("medium".into()) } else { FontFamily::Proportional };
    FontId::new(size, family)
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(icons::FAMILY.into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // snap vertical stems to the pixel grid on low density displays
    let tweak = FontTweak {
        hinting_target: HintingTarget::Smooth(SmoothHinting { preserve_linear_metrics: false, ..Default::default() }),
        ..Default::default()
    };
    let medium = include_bytes!("../assets/Rubik-Medium.ttf");
    fonts.font_data.insert("rubik".into(), Arc::new(FontData::from_static(RUBIK).tweak(tweak.clone())));
    fonts.font_data.insert("medium".into(), Arc::new(FontData::from_static(medium).tweak(tweak.clone())));
    fonts.font_data.insert(icons::FAMILY.into(), Arc::new(FontData::from_static(icons::FONT)));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "rubik".into());
    fonts.families.insert(FontFamily::Name(icons::FAMILY.into()), vec![icons::FAMILY.into()]);
    let chinese = include_bytes!("../assets/NotoSansSC-UI.otf");
    fonts.font_data.insert("zh".into(), Arc::new(FontData::from_static(chinese).tweak(tweak)));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push("zh".into());
    }
    let mut titles = fonts.families[&FontFamily::Proportional].clone();
    titles[0] = "medium".into();
    fonts.families.insert(FontFamily::Name("medium".into()), titles);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, p: &Palette, motion: bool) {
    ctx.set_theme(if p.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.all_styles_mut(|style| {
        let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = p.surface;
        v.window_fill = p.container_high;
        v.extreme_bg_color = p.container_lowest_for_fields();
        v.override_text_color = Some(p.on_surface);
        v.selection.bg_fill = p.primary_container;
        v.selection.stroke = Stroke::new(1.0, p.on_primary_container);
        v.hyperlink_color = p.primary;
        for widget in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            widget.corner_radius = CornerRadius::same(12);
            widget.fg_stroke.color = p.on_surface;
            widget.bg_stroke = Stroke::new(1.0, p.outline_variant);
        }
        v.widgets.inactive.weak_bg_fill = p.container_high;
        v.widgets.hovered.weak_bg_fill = p.container_highest;
        v.widgets.active.weak_bg_fill = p.secondary_container;
        style.visuals = v;
        style.animation_time = if motion { 0.12 } else { 0.0 };
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(16.0, 8.0);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.interaction.selectable_labels = false;
        style.text_styles.insert(TextStyle::Body, text_font(15.0));
        style.text_styles.insert(TextStyle::Button, text_font(15.0));
        style.text_styles.insert(TextStyle::Small, text_font(13.0));
        style.text_styles.insert(TextStyle::Heading, text_font(26.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::new(14.0, FontFamily::Monospace));
    });
}

impl Palette {
    fn container_lowest_for_fields(&self) -> Color32 {
        mix(self.surface, self.container_low, if self.dark { 1.0 } else { 0.4 })
    }
}
