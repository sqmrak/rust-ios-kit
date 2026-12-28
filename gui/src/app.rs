use crate::bridge::{self, Bridge, Countdown, Line, Request, Response};
use crate::motion::{self, Spring};
use crate::shapes::{self, Kind};
use crate::shot::Shot;
use crate::theme::{self, text_font, Palette};
use crate::widgets::{self, Card, Emphasis};
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align, Color32, CornerRadius, Id, Key, Layout, RichText, Sense, Ui};
use rik::options::Options;
use crate::artwork;
use crate::side;
use rik::device::{Device, Mode};
use rik::frontend::Level;
use rik::ui::{tr, Language};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub dark: bool,
    pub language: Language,
    pub motion: bool,
}

impl Prefs {
    // older gui.conf files stored the language as a boolean
    pub fn parse(text: &str, mut base: Prefs) -> Prefs {
        for line in text.lines() {
            match line.split_once('=') {
                Some(("dark", value)) => base.dark = value == "true",
                Some(("russian", "true")) => base.language = Language::Russian,
                Some(("russian", "false")) => base.language = Language::English,
                Some(("language", value)) => {
                    if let Some(language) = Language::from_code(value) {
                        base.language = language;
                    }
                }
                Some(("motion", value)) => base.motion = value == "true",
                _ => {}
            }
        }
        base
    }

    pub fn serialize(&self) -> String {
        format!("dark={}\nlanguage={}\nmotion={}\n", self.dark, self.language.code(), self.motion)
    }
}

// narrower windows drop the picture column and show a thumbnail in the device card
const STAGE_FROM: f32 = 900.0;
// a narrow window this tall still has room for the picture above the menu
const STAGE_TALL: f32 = 660.0;
const SHOWCASE_PERIOD: f64 = 2.8;
// from this width the model facts, folders and log get their own column
const SIDE_FROM: f32 = 1100.0;

// release the bridge lock before laying out the frame
struct View {
    serial: u64,
    request: Option<Request>,
    device: Option<Device>,
    running: Option<String>,
    countdown: Option<Countdown>,
    finished: Option<Result<(), String>>,
    last_line: String,
    seq: u64,
}

pub struct App {
    bridge: Arc<Bridge>,
    worker: Option<JoinHandle<()>>,
    opts: Options,
    prefs: Prefs,
    prefs_path: Option<PathBuf>,
    palette: Palette,
    // unset follows the window width
    side_open: Option<bool>,
    guide: usize,
    // the product the guide was last set from
    guided: String,
    paths: Option<rik::config::Paths>,
    seen: u64,
    input: String,
    selected: Option<usize>,
    // the first log line of the action that is running, shown with its result
    action_from: u64,
    confirm_close: bool,
    close_allowed: bool,
    shot: Option<Shot>,
    shown: usize,
    shown_at: f64,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut opts: Options,
        shot: Option<Shot>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        theme::install_fonts(&cc.egui_ctx);
        let bridge = Arc::new(Bridge::new(cc.egui_ctx.clone()));
        if !rik::frontend::install(bridge.clone()) {
            return Err("a frontend is already installed".into());
        }
        let dark = cc.egui_ctx.input(|input| input.raw.system_theme) != Some(egui::Theme::Light);
        let mut prefs = Prefs { dark, language: opts.language, motion: !opts.no_animation };
        // the worker reports path errors after the window opens
        let paths = rik::config::Paths::discover().ok();
        let prefs_path = paths.as_ref().map(|paths| paths.saved.join("gui.conf"));
        if let Some(Ok(text)) = prefs_path.as_ref().map(std::fs::read_to_string) {
            prefs = Prefs::parse(&text, prefs);
        }
        if opts.language_explicit {
            prefs.language = opts.language;
        }
        let mut shot_log = false;
        if let Some(shot) = &shot {
            for step in &shot.steps {
                match step.as_str() {
                    "light" => prefs.dark = false,
                    "dark" => prefs.dark = true,
                    "log" => shot_log = true,
                    code => {
                        if let Some(language) = Language::from_code(code) {
                            prefs.language = language;
                        }
                    }
                }
            }
        }
        opts.language = prefs.language;
        let palette = Palette::new(prefs.dark);
        theme::apply(&cc.egui_ctx, &palette, prefs.motion);
        let mut app = Self {
            bridge,
            worker: None,
            opts,
            prefs,
            prefs_path,
            palette,
            side_open: shot_log.then_some(true),
            guide: 0,
            guided: String::new(),
            paths,
            seen: 0,
            input: String::new(),
            selected: None,
            action_from: 0,
            confirm_close: false,
            close_allowed: false,
            shot,
            shown: 0,
            shown_at: 0.0,
        };
        app.start();
        Ok(app)
    }

    fn start(&mut self) {
        {
            let mut state = self.bridge.lock();
            state.finished = None;
            state.cancel = false;
        }
        let bridge = self.bridge.clone();
        let opts = self.opts.clone();
        self.worker = Some(std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| rik::app::run(opts))
                .unwrap_or_else(|_| Err(rik::error::Error::new("the worker stopped unexpectedly")));
            if let Err(error) = &result {
                rik::ui::report(error);
            }
            bridge.finish(result);
        }));
    }

    fn set_prefs(&mut self, ctx: &egui::Context, prefs: Prefs) {
        self.opts.language = prefs.language;
        self.prefs = prefs;
        self.palette = Palette::new(prefs.dark);
        rik::ui::set_language(prefs.language);
        theme::apply(ctx, &self.palette, prefs.motion);
        if let Some(path) = &self.prefs_path {
            if let Err(error) = rik::fs::write_string(path, &prefs.serialize()) {
                self.bridge.lock().push(Level::Warn, &error.message, false);
            }
        }
    }

    fn view(&self) -> View {
        let state = self.bridge.lock();
        View {
            serial: state.serial,
            request: state.request.clone(),
            device: state.device.clone(),
            running: state.running.clone(),
            countdown: state.countdown.clone(),
            finished: state.finished.clone(),
            last_line: state.log.back().map(|line| line.text.clone()).unwrap_or_default(),
            seq: state.seq,
        }
    }

    fn lines_after(&self, seq: u64) -> Vec<Line> {
        self.bridge.lock().log.iter().filter(|line| line.seq > seq).cloned().collect()
    }

    fn choose(&mut self, index: usize, seq: u64) {
        self.action_from = seq;
        self.selected = None;
        self.bridge.respond(Response::Choice(index));
    }

    fn top_bar(&mut self, ui: &mut Ui, view: &View) {
        let p = self.palette;
        let back = match &view.request {
            Some(Request::Menu { options, .. }) => options.iter().position(|option| option == "Go Back"),
            _ => None,
        };
        let title = match &view.request {
            Some(Request::Menu { title, .. }) if title != "Main Menu" => tr(title).into_owned(),
            _ => "rust-ios-kit".to_string(),
        };
        let spacing = ui.spacing().item_spacing.x;
        let controls = 4 + usize::from(back.is_some());
        let width = ui.available_width() - controls as f32 * (44.0 + spacing);
        let stacked = width < 160.0;
        ui.horizontal(|ui| {
            ui.set_height(48.0);
            if let Some(index) = back {
                if widgets::icon_button(ui, &p, icons::BACK, &tr("Go Back"), false).clicked() {
                    self.choose(index, view.seq);
                }
            }
            if !stacked {
                bar_title(ui, &p, &title, width);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut prefs = self.prefs;
                crate::language::picker(ui, &p, &mut prefs.language);
                if widgets::icon_button(ui, &p, icons::PALETTE, &tr("Light or dark"), false).clicked() {
                    prefs.dark = !prefs.dark;
                }
                if widgets::icon_button(ui, &p, icons::MOTION, &tr("Animations"), prefs.motion).clicked() {
                    prefs.motion = !prefs.motion;
                }
                let open = self.side_shown(ui.ctx());
                if widgets::icon_button(ui, &p, icons::TERMINAL, &tr("Log"), open).clicked() {
                    self.side_open = Some(!open);
                }
                if prefs != self.prefs {
                    self.set_prefs(ui.ctx(), prefs);
                }
            });
        });
        if stacked {
            bar_title(ui, &p, &title, ui.available_width());
        }
    }

    // advance once per frame so the picture and model details stay together
    fn advance_showcase(&mut self, ctx: &egui::Context, view: &View) {
        let connected = view.device.as_ref().is_some_and(|device| !device.product.is_empty());
        if connected || !self.prefs.motion {
            return;
        }
        let now = ctx.input(|input| input.time);
        if now - self.shown_at > SHOWCASE_PERIOD {
            self.shown = (self.shown + 1) % artwork::showcase().len();
            self.shown_at = now;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(SHOWCASE_PERIOD - (now - self.shown_at).clamp(0.0, SHOWCASE_PERIOD)));
    }

    fn side_shown(&self, ctx: &egui::Context) -> bool {
        self.side_open.unwrap_or(ctx.content_rect().width() >= SIDE_FROM)
    }

    fn model(&self, view: &View) -> String {
        let connected = view.device.as_ref().map(|device| device.product.as_str()).filter(|product| !product.is_empty());
        let models = artwork::showcase();
        connected.unwrap_or(models[self.shown % models.len()]).to_string()
    }

    fn report(&self, result: Result<(), String>) {
        if let Err(message) = result {
            self.bridge.lock().push(Level::Error, &message, false);
        }
    }

    fn folders(&self, ui: &mut Ui) {
        let p = self.palette;
        let Some(paths) = &self.paths else { return };
        side::card(ui, &p, &tr("Folders"), |ui| {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let folders = [
                    (tr("Saved files"), paths.saved.clone()),
                    (tr("SHSH blobs"), paths.saved.join("shsh")),
                    (tr("Images"), paths.root.clone()),
                ];
                for (name, dir) in folders {
                    if side::folder_row(ui, &p, &name).clicked() {
                        self.report(side::open_folder(&dir));
                    }
                }
            });
        });
    }

    fn stage(&mut self, ui: &mut Ui, view: &View) {
        let p = self.palette;
        let product = view.device.as_ref().map(|device| device.product.as_str()).filter(|product| !product.is_empty());
        let now = ui.input(|input| input.time);
        let models = artwork::showcase();
        let product = product.map_or(models[self.shown % models.len()], |product| product).to_string();
        let showing = view.device.as_ref().is_none_or(|device| device.product.is_empty());

        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, CornerRadius::same(36), p.container_low);
        let art = egui::Rect::from_min_max(area.min + vec2(18.0, 20.0), area.max - vec2(18.0, 76.0));
        let id = Id::unique(("stage", &product));
        // a new model grows in and then lights its logo
        let fresh = ui.ctx().data_mut(|data| data.get_temp::<String>(Id::unique("staged"))) != Some(product.clone());
        if fresh {
            ui.ctx().data_mut(|data| {
                data.insert_temp(Id::unique("staged"), product.clone());
                data.insert_temp(id.with("since"), now);
            });
        }
        let since = ui.ctx().data(|data| data.get_temp::<f64>(id.with("since"))).unwrap_or(now);
        let (grow, boot) = if self.prefs.motion {
            let age = (now - since) as f32;
            if age < 1.2 {
                ui.ctx().request_repaint();
            }
            // the overshoot of a bouncy spring, restarted for every model
            let grow = 1.0 - (-9.0 * age).exp() * (14.0 * age).cos();
            (grow, ((age - 0.15) / 0.55).clamp(0.0, 1.0))
        } else {
            (1.0, 1.0)
        };
        match artwork::chassis(&product) {
            Some(chassis) => {
                let art = egui::Rect::from_center_size(art.center(), art.size() * (0.82 + 0.18 * grow));
                let version = view.device.as_ref().filter(|_| !showing).map_or("", |device| device.version.as_str());
                artwork::paint(ui.painter(), art, &chassis, artwork::boot_of(&product, version), boot);
            }
            None => {
                shapes::paint(ui.painter(), art.center() - vec2(0.0, 48.0), 120.0 * grow, Kind::SoftBurst, Kind::Cookie9, 0.0, 0.0, p.tertiary_container);
                ui.painter().text(art.center() - vec2(0.0, 48.0), egui::Align2::CENTER_CENTER, ";(", text_font(38.0), p.on_tertiary_container);
                let text = tr("Sorry, there is no picture of your device ;(").into_owned();
                let mut job = egui::text::LayoutJob::simple(text, text_font(17.0), p.on_surface, art.width());
                job.halign = Align::Center;
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(pos2(art.center().x, art.center().y + 36.0), galley, p.on_surface);
            }
        }
        let name = rik::device_db::product_name(&product).map_or_else(|| product.clone(), str::to_string);
        let caption = pos2(area.center().x, area.bottom() - 50.0);
        ui.painter().text(caption, egui::Align2::CENTER_CENTER, name, text_font(18.0), p.on_surface);
        ui.painter().text(caption + vec2(0.0, 24.0), egui::Align2::CENTER_CENTER, &product, text_font(13.0), p.on_surface_variant);
        if showing {
            let row = egui::Rect::from_min_size(pos2(area.left() + 10.0, area.bottom() - 60.0), vec2(area.width() - 20.0, 44.0));
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
            let mut step = 0;
            if widgets::icon_button(&mut row, &p, icons::BACK, &tr("Previous model"), false).clicked() {
                step = models.len() - 1;
            }
            row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(ui, &p, icons::NEXT, &tr("Next model"), false).clicked() {
                    step = 1;
                }
            });
            if step != 0 {
                self.shown = (self.shown + step) % models.len();
                self.shown_at = now;
                ui.ctx().request_repaint();
            }
        }
    }

    fn device_card(&self, ui: &mut Ui, view: &View, compact: bool) {
        let p = self.palette;
        let device = view.device.as_ref();
        let connected = device.is_some_and(|device| device.mode != Mode::None);
        let compact = compact || ui.available_width() < 340.0;
        let height = if compact { 84.0 } else { 136.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let grow = motion::animate_bool(ui.ctx(), Id::unique("hero"), connected, Spring::BOUNCY);
        ui.painter().rect_filled(rect, CornerRadius::same(32), p.primary_container);
        let picture = device
            .filter(|_| {
                let window = ui.ctx().content_rect().size();
                window.x < STAGE_FROM && window.y < STAGE_TALL
            })
            .and_then(|device| artwork::chassis(&device.product));
        let badge = rect.left_center() + vec2(height * 0.55, 0.0);
        let size = height * 0.72 * (0.9 + 0.1 * grow);
        let moving = self.prefs.motion && connected && !compact;
        let angle = if moving { ui.input(|input| input.time) as f32 * 0.25 } else { 0.0 };
        if moving {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        if picture.is_none() {
            shapes::paint(ui.painter(), badge, size, Kind::Circle, Kind::Cookie9, grow.clamp(0.0, 1.0), angle, p.primary);
        }
        let icon = match device.map(|device| device.product.as_str()) {
            Some(product) if product.starts_with("iPad") => icons::TABLET,
            Some(product) if product.starts_with("AppleTV") => icons::TV,
            _ if connected => icons::PHONE,
            _ => icons::USB,
        };
        match picture {
            Some(chassis) => {
                let kind = device.map_or(artwork::Boot::Flat, |device| artwork::boot_of(&device.product, &device.version));
                artwork::paint(ui.painter(), egui::Rect::from_center_size(badge, vec2(height * 0.8, height - 8.0)), &chassis, kind, 1.0)
            }
            None => widgets::glyph(ui, badge, icon, size * 0.46, p.on_primary),
        }

        let text = egui::Rect::from_min_max(rect.min + vec2(height * 1.1, 0.0), rect.max - vec2(16.0, 0.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(text).layout(Layout::top_down(Align::Min)));
        let bare = device.is_none_or(|device| device.mode == Mode::None && device.product.is_empty());
        let name = match device {
            Some(device) if !device.name.is_empty() => device.name.clone(),
            _ => tr("No device connected").into_owned(),
        };
        let title = if compact { 20.0 } else if ui.available_width() < 420.0 { 24.0 } else { 30.0 };
        if bare {
            let font = text_font(if text.width() < 200.0 { 16.0 } else { title });
            let galley = ui.painter().layout(name, font, p.on_primary_container, text.width());
            let top = text.center().y - galley.size().y / 2.0;
            ui.painter().galley(pos2(text.left(), top), galley, p.on_primary_container);
            return;
        }
        ui.add_space(if compact { 10.0 } else { 26.0 });
        let name = RichText::new(name).font(text_font(title)).color(p.on_primary_container);
        ui.add(egui::Label::new(name).truncate());
        ui.add_space(if compact { 0.0 } else { 6.0 });
        ui.horizontal_wrapped(|ui| {
            let Some(device) = device else { return };
            if device.mode != Mode::None {
                widgets::chip(ui, p.primary, p.on_primary, &tr(device.mode.as_str()));
                if device.version != "Unknown" {
                    widgets::chip(ui, p.surface, p.on_surface, &format!("iOS {}", device.version));
                }
            }
            if !device.product.is_empty() {
                widgets::chip(ui, p.surface, p.on_surface, &device.product);
            }
            if let Some(ecid) = device.ecid {
                widgets::chip(ui, p.surface, p.on_surface, &format!("ECID {ecid}"));
            }
        });
    }

    fn menu(&mut self, ui: &mut Ui, view: &View, title: &str, status: &[String], options: &[String]) {
        let p = self.palette;
        self.device_card(ui, view, title != "Main Menu");
        ui.add_space(14.0);
        if title == "Restore Options" {
            for line in status {
                ui.label(RichText::new(tr(line)).color(p.on_surface_variant));
            }
        }
        let entries: Vec<usize> = (0..options.len()).filter(|&i| options[i] != "Go Back" && options[i] != "Exit").collect();
        let width = ui.available_width();
        let gap = 12.0;
        let switches = entries.iter().any(|&i| switch_label(&options[i]).is_some());
        let columns = if switches { 1 } else { columns_for(width) };
        let card = ((width - gap * (columns as f32 - 1.0)) / columns as f32).floor();
        self.keyboard(ui, &entries, columns, view.seq);
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for (row, chunk) in entries.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                for (column, &index) in chunk.iter().enumerate() {
                    let position = row * columns + column;
                    let id = Id::unique(("option", view.serial, index));
                    let response = if let Some((on, name)) = switch_label(&options[index]) {
                        widgets::switch_row(ui, &p, card, Id::unique(("switch", name)), &tr(name), on)
                    } else {
                        let text = tr(&options[index]);
                        widgets::option_card(ui, &p, card, id, Card {
                            label: &text,
                            icon: icons::for_option(&options[index]),
                            index: position,
                            selected: self.selected == Some(position),
                        })
                    };
                    if response.clicked() {
                        self.choose(index, view.seq);
                    }
                    if self.selected == Some(position) {
                        response.scroll_to_me(None);
                    }
                }
            });
        }
        if matches!(title, "Main Menu" | "No Device Found") {
            let connected = view.device.as_ref().map_or("", |device| device.product.as_str());
            if connected != self.guided {
                self.guide = side::family_of(connected);
                self.guided = connected.to_string();
            }
            ui.add_space(4.0);
            side::dfu_guide(ui, &p, &mut self.guide);
        }
        if let Some(back) = options.iter().position(|option| option == "Go Back") {
            if !egui::Popup::is_any_open(ui.ctx()) && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.choose(back, view.seq);
            }
        }
    }

    fn keyboard(&mut self, ui: &mut Ui, entries: &[usize], columns: usize, seq: u64) {
        if entries.is_empty() || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
        let moves = [
            (pressed(Key::ArrowRight), 1isize),
            (pressed(Key::ArrowLeft), -1),
            (pressed(Key::ArrowDown), columns as isize),
            (pressed(Key::ArrowUp), -(columns as isize)),
        ];
        for (hit, by) in moves {
            if hit {
                self.selected = Some(step_selection(self.selected, by, entries.len()));
            }
        }
        if let Some(position) = self.selected.filter(|&position| position < entries.len()) {
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Enter)) {
                self.choose(entries[position], seq);
            }
        }
    }

    fn dialog(&self, ui: &mut Ui, serial: u64, add: impl FnOnce(&mut Ui)) {
        let p = self.palette;
        let entered = widgets::entrance(ui, Id::unique(("dialog", serial)), 0);
        let width = ui.available_width().min(640.0);
        ui.add_space(24.0 + 40.0 * (1.0 - entered));
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - width).max(0.0) / 2.0);
            egui::Frame::new().fill(p.container_high).corner_radius(32).inner_margin(28).show(ui, |ui| {
                ui.set_width((width - 56.0).max(200.0));
                ui.set_opacity(entered.clamp(0.0, 1.0));
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.vertical(add);
            });
        });
    }

    fn output(&self, ui: &mut Ui, from: u64, height: f32) {
        let lines = self.lines_after(from);
        if lines.is_empty() {
            return;
        }
        egui::Frame::new().fill(self.palette.surface).corner_radius(20).inner_margin(14).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(height).stick_to_bottom(true).id_salt("output").show(ui, |ui| {
                ui.set_width(ui.available_width());
                log_lines(ui, &self.palette, &lines);
            });
        });
    }

    fn confirm(&mut self, ui: &mut Ui, view: &View, prompt: &str, details: &[String], default: bool) {
        let p = self.palette;
        let mut answer = None;
        let danger = prompt.contains("Erase");
        self.dialog(ui, view.serial, |ui| {
            ui.label(RichText::new(tr(prompt)).font(text_font(22.0)));
            for line in details {
                ui.add(egui::Label::new(RichText::new(tr(line)).color(p.on_surface_variant)).selectable(true).wrap());
            }
            actions(ui, |ui| {
                let emphasis = if danger { Emphasis::Danger } else { Emphasis::Filled };
                let yes = widgets::button(ui, &p, &tr("Yes"), emphasis);
                let no = widgets::button(ui, &p, &tr("No"), Emphasis::Tonal);
                if yes.clicked() {
                    answer = Some(true);
                }
                if no.clicked() {
                    answer = Some(false);
                }
            });
        });
        ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, Key::Escape) {
                answer = Some(false);
            }
            // enter must never confirm an erase
            if default && input.consume_key(egui::Modifiers::NONE, Key::Enter) {
                answer = Some(true);
            }
        });
        if let Some(yes) = answer {
            self.bridge.respond(Response::Yes(yes));
        }
    }

    fn ask(&mut self, ui: &mut Ui, view: &View, prompt: &str, secret: bool) {
        let p = self.palette;
        let file = prompt.contains("path");
        if file {
            let dropped = ui.input(|input| input.raw.dropped_files.first().and_then(|file| Some(file.path().to_path_buf())));
            if let Some(path) = dropped {
                self.input = path.display().to_string();
            }
        }
        let mut submit = false;
        let mut cancel = false;
        let mut input = std::mem::take(&mut self.input);
        self.dialog(ui, view.serial, |ui| {
            ui.label(RichText::new(tr(prompt).trim_end_matches([':', '：', ' '])).font(text_font(20.0)));
            let field = ui.add(
                egui::TextEdit::singleline(&mut input)
                    .password(secret)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(14, 12)),
            );
            if ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }
            submit = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if file {
                ui.label(RichText::new(tr("You can drop a file on the window")).color(p.on_surface_variant).small());
            }
            actions(ui, |ui| {
                submit |= widgets::button(ui, &p, &tr("OK"), Emphasis::Filled).clicked();
                cancel = widgets::button(ui, &p, &tr("Cancel"), Emphasis::Tonal).clicked();
                if file && widgets::button(ui, &p, &tr("Browse"), Emphasis::Tonal).clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        input = path.display().to_string();
                    }
                }
            });
        });
        cancel |= ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape));
        if submit {
            self.bridge.respond(Response::Text(input));
        } else if cancel {
            self.bridge.respond(Response::Cancel);
        } else {
            self.input = input;
        }
    }

    fn result(&mut self, ui: &mut Ui, view: &View) {
        let p = self.palette;
        let mut done = false;
        let height = (ui.available_height() - 220.0).max(120.0);
        self.dialog(ui, view.serial, |ui| {
            ui.label(RichText::new(tr("Result")).font(text_font(22.0)));
            self.output(ui, self.action_from, height);
            actions(ui, |ui| {
                done = widgets::button(ui, &p, &tr("Continue"), Emphasis::Filled).clicked();
            });
        });
        done |= ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, Key::Enter) | input.consume_key(egui::Modifiers::NONE, Key::Escape)
        });
        if done {
            self.bridge.respond(Response::Done);
        }
    }

    fn working(&mut self, ui: &mut Ui, view: &View) {
        let p = self.palette;
        let height = (ui.available_height() - 360.0).clamp(80.0, 240.0);
        let mut stop = false;
        self.dialog(ui, u64::MAX, |ui| {
            ui.vertical_centered(|ui| {
                if let Some(countdown) = &view.countdown {
                    widgets::countdown(ui, &p, countdown.left, countdown.total, countdown.at.elapsed().as_secs_f32());
                    ui.label(RichText::new(tr(&countdown.text)).font(text_font(22.0)));
                } else {
                    widgets::loader(ui, &p, 96.0);
                    let title = view.running.clone().unwrap_or_else(|| tr("Working").into_owned());
                    ui.label(RichText::new(title).font(text_font(22.0)));
                    ui.add(egui::Label::new(RichText::new(&view.last_line).color(p.on_surface_variant)).truncate());
                    if let Some(value) = bridge::percent(&view.last_line) {
                        widgets::progress(ui, &p, ui.available_width().min(420.0), value);
                    }
                }
            });
            if view.countdown.is_none() {
                self.output(ui, self.action_from, height);
            }
            ui.vertical_centered(|ui| {
                stop = widgets::button(ui, &p, &tr("Stop"), Emphasis::Tonal).clicked();
            });
        });
        if stop {
            if view.running.is_some() {
                self.confirm_close = true;
            } else {
                self.bridge.stop();
            }
        }
    }

    // an interrupted restore can leave the device unable to boot
    fn stop_warning(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let mut answer = None;
        self.dialog(ui, u64::MAX - 1, |ui| {
            ui.label(RichText::new(tr("Stop the running tool?")).font(text_font(22.0)));
            ui.label(RichText::new(tr("Stopping during a restore can leave the device unbootable until it is restored again.")).color(p.on_surface_variant));
            actions(ui, |ui| {
                if widgets::button(ui, &p, &tr("Stop"), Emphasis::Danger).clicked() {
                    answer = Some(true);
                }
                if widgets::button(ui, &p, &tr("Keep running"), Emphasis::Filled).clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(stop) = answer {
            self.confirm_close = false;
            if stop {
                self.bridge.stop();
            }
        }
    }

    fn failed(&mut self, ui: &mut Ui, message: &str) {
        let p = self.palette;
        let mut retry = false;
        let height = (ui.available_height() - 320.0).clamp(80.0, 260.0);
        self.dialog(ui, u64::MAX - 2, |ui| {
            ui.label(RichText::new(tr("Something went wrong")).font(text_font(22.0)));
            egui::Frame::new().fill(p.error_container).corner_radius(16).inner_margin(14).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(message).color(p.on_error_container)).selectable(true).wrap());
            });
            self.output(ui, 0, height);
            actions(ui, |ui| {
                retry = widgets::button(ui, &p, &tr("Try Again"), Emphasis::Filled).clicked();
            });
        });
        if retry {
            self.action_from = self.bridge.lock().seq;
            self.start();
        }
    }

    fn log_panel(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let lines = self.lines_after(0);
        let actions = side::log_header(ui, &p);
        let text = || lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n");
        if actions.copy {
            ui.ctx().copy_text(text());
        }
        if actions.save {
            if let Some(path) = rfd::FileDialog::new().set_file_name("rust-ios-kit.log").save_file() {
                self.report(std::fs::write(&path, text()).map_err(|error| format!("{}: {error}", path.display())));
            }
        }
        if actions.clear {
            self.bridge.lock().log.clear();
        }
        if actions.close {
            self.side_open = Some(false);
        }
        egui::ScrollArea::vertical().id_salt("log").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            if lines.is_empty() {
                let empty = tr("Output of the tools appears here");
                ui.label(RichText::new(empty).color(p.on_surface_variant));
            }
            log_lines(ui, &p, &lines);
        });
    }
}

fn bar_title(ui: &mut Ui, p: &Palette, title: &str, width: f32) {
    // add_sized centers short labels inside the space reserved for long translations
    ui.allocate_ui_with_layout(vec2(width, 44.0), Layout::left_to_right(Align::Center), |ui| {
        let font = text_font(26.0);
        let natural = ui.painter().layout_no_wrap(title.to_string(), font, p.on_surface).size().x;
        let size = (26.0 * width / natural.max(1.0)).floor().clamp(20.0, 26.0);
        let title = RichText::new(title).font(text_font(size)).color(p.on_surface);
        ui.add(egui::Label::new(title).truncate());
    });
}

fn actions(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), 44.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), add);
}

// "[x] name" and "[ ] name" are switches
pub fn switch_label(option: &str) -> Option<(bool, &str)> {
    if let Some(name) = option.strip_prefix("[x] ") {
        Some((true, name))
    } else {
        option.strip_prefix("[ ] ").map(|name| (false, name))
    }
}

pub fn columns_for(width: f32) -> usize {
    ((width / 260.0) as usize).clamp(1, 4)
}

pub fn step_selection(current: Option<usize>, by: isize, count: usize) -> usize {
    match current {
        None => 0,
        Some(at) => at.saturating_add_signed(by).min(count.saturating_sub(1)),
    }
}

fn log_lines(ui: &mut Ui, p: &Palette, lines: &[Line]) {
    ui.spacing_mut().item_spacing.y = 2.0;
    for line in lines {
        let color: Color32 = match line.level {
            Level::Plain => p.on_surface,
            Level::Log => p.primary,
            Level::Warn => p.tertiary,
            Level::Error => p.error,
            Level::Trace => p.on_surface_variant,
        };
        ui.add(egui::Label::new(RichText::new(&line.text).monospace().color(color)).selectable(true).wrap());
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (finished_well, running, serial, pick) = {
            let state = self.bridge.lock();
            let pick = match (&state.request, self.shot.as_ref().and_then(Shot::next_pick)) {
                (Some(Request::Menu { options, .. }), Some(wanted)) => options.iter().position(|option| option == wanted),
                _ => None,
            };
            (matches!(state.finished, Some(Ok(()))), state.running.is_some(), state.serial, pick)
        };
        if serial != self.seen {
            self.seen = serial;
            self.input.clear();
            self.selected = None;
        }
        if running && ctx.input(|input| input.viewport().close_requested()) && !self.close_allowed {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
        if finished_well && self.shot.is_none() {
            self.close_allowed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if let Some(mut shot) = self.shot.take() {
            if let Some(index) = pick {
                let seq = self.bridge.lock().seq;
                self.choose(index, seq);
                shot.picked();
            }
            let asked = matches!(self.bridge.lock().request, Some(Request::Confirm { .. }));
            if asked && shot.take_yes() {
                self.bridge.respond(Response::Yes(true));
            }
            let ready = {
                let state = self.bridge.lock();
                state.request.is_some() || state.finished.is_some() || state.countdown.is_some()
            };
            shot.drive(ctx, ready);
            self.shot = Some(shot);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let view = self.view();
        let p = self.palette;
        self.advance_showcase(ui.ctx(), &view);
        egui::Panel::top("top")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(20, 12)))
            .show(ui, |ui| self.top_bar(ui, &view));
        let width = ui.ctx().content_rect().width();
        let wide = width >= STAGE_FROM;
        let side_open = self.side_shown(ui.ctx());
        if side_open && !wide {
            egui::Panel::bottom("log_bottom")
                .resizable(true)
                .default_size(200.0)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.container_low).inner_margin(14))
                .show(ui, |ui| self.log_panel(ui));
        }
        if side_open && wide {
            let product = self.model(&view);
            egui::Panel::right("side")
                .resizable(false)
                .exact_size((width * 0.27).clamp(300.0, 400.0))
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin { left: 0, right: 20, top: 4, bottom: 16 }))
                .show(ui, |ui| {
                    // on a low window the log keeps the whole column
                    if ui.available_height() >= 560.0 {
                        side::facts(ui, &p, &product);
                        ui.add_space(12.0);
                        self.folders(ui);
                        ui.add_space(12.0);
                    }
                    egui::Frame::new().fill(p.container_low).corner_radius(28).inner_margin(18).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(ui.available_height());
                        self.log_panel(ui);
                    });
                });
        }
        if wide {
            let share = if side_open { 0.27 } else { 0.34 };
            egui::Panel::left("stage")
                .resizable(false)
                .exact_size((width * share).clamp(260.0, 460.0))
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin { left: 20, right: 0, top: 4, bottom: 16 }))
                .show(ui, |ui| self.stage(ui, &view));
        }
        let in_menu = matches!(view.request, Some(Request::Menu { .. }));
        let height = ui.ctx().content_rect().height();
        if !wide && height >= STAGE_TALL && in_menu {
            egui::Panel::top("stage_top")
                .resizable(false)
                .exact_size((height * 0.46).clamp(300.0, 460.0))
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin { left: 20, right: 20, top: 4, bottom: 10 }))
                .show(ui, |ui| self.stage(ui, &view));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.surface).inner_margin(egui::Margin { left: 20, right: 20, top: 4, bottom: 16 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.confirm_close && view.running.is_some() {
                        return self.stop_warning(ui);
                    }
                    self.confirm_close = false;
                    match (&view.request, &view.finished) {
                        (Some(Request::Menu { title, status, options }), _) => self.menu(ui, &view, title, status, options),
                        (Some(Request::Confirm { prompt, details, default }), _) => {
                            self.confirm(ui, &view, prompt, details, *default)
                        }
                        (Some(Request::Ask { prompt, secret }), _) => self.ask(ui, &view, prompt, *secret),
                        (Some(Request::Pause), _) => self.result(ui, &view),
                        (None, Some(Err(message))) => self.failed(ui, message),
                        (None, _) => self.working(ui, &view),
                    }
                });
            });
        if view.request.is_none() && view.finished.is_none() {
            // the loader keeps moving while the worker is busy without printing
            ui.ctx().request_repaint_after(Duration::from_millis(if self.prefs.motion { 16 } else { 250 }));
        }
    }
}

impl Drop for App {
    // lets the worker unwind so child processes and the scratch folder are cleaned up
    fn drop(&mut self) {
        self.bridge.quit();
        if let Some(worker) = self.worker.take() {
            let start = Instant::now();
            while !worker.is_finished() && start.elapsed() < Duration::from_secs(4) {
                std::thread::sleep(Duration::from_millis(20));
            }
            if worker.is_finished() && worker.join().is_err() {
                eprintln!("rust-ios-kit-gui: the worker stopped unexpectedly");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_titles_start_at_the_left_edge() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let p = Palette::new(false);
        for title in ["rust-ios-kit", "Дополнительные утилиты", "数据管理"] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space(48.0);
                    bar_title(ui, &p, title, 300.0);
                });
            });
            out.textures_delta.clear();
            let text = out.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == title => Some(text),
                _ => None,
            }).unwrap();
            assert!(!text.galley.elided);
            assert!((text.pos.x - 48.0).abs() < 1.0, "{title} at {:?}", text.pos);
        }
    }

    #[test]
    fn preferences_survive_a_round_trip_and_ignore_noise() {
        let base = Prefs { dark: true, language: Language::English, motion: true };
        let changed = Prefs { dark: false, language: Language::Chinese, motion: false };
        let dir = std::env::temp_dir().join(format!("rik-prefs-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("gui.conf");
        rik::fs::write_string(&path, &changed.serialize()).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(Prefs::parse(&saved, base), changed);
        assert!(rik::fs::write_string(&dir, &base.serialize()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(Prefs::parse("russian=true", base).language, Language::Russian);
        assert_eq!(Prefs::parse("russian=false", changed).language, Language::English);
        assert_eq!(Prefs::parse("language=unknown", changed), changed);
        assert_eq!(Prefs::parse("junk\nother=1\n", base), base);
    }

    #[test]
    fn switches_are_recognised_by_their_marker() {
        assert_eq!(switch_label("[x] Jailbreak"), Some((true, "Jailbreak")));
        assert_eq!(switch_label("[ ] Jailbreak"), Some((false, "Jailbreak")));
        assert_eq!(switch_label("Jailbreak Device"), None);
    }

    #[test]
    fn the_grid_and_the_selection_stay_in_range() {
        assert_eq!(columns_for(200.0), 1);
        assert_eq!(columns_for(600.0), 2);
        assert_eq!(columns_for(3000.0), 4);
        assert_eq!(step_selection(None, 1, 3), 0);
        assert_eq!(step_selection(Some(2), 1, 3), 2);
        assert_eq!(step_selection(Some(0), -2, 3), 0);
    }
}
