// scripted screenshots for checking the window: RIK_GUI_SHOT=out.png and RIK_GUI_SHOT_STEPS, a comma
// separated list of pick=<menu entry>, yes, light, dark, ru, en, zh, log and size=<w>x<h>
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_millis(2500);

pub struct Shot {
    path: PathBuf,
    pub steps: Vec<String>,
    since: Instant,
    asked: bool,
    saved: Arc<AtomicBool>,
}

impl Shot {
    pub fn from_env() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("RIK_GUI_SHOT")?);
        let steps = std::env::var("RIK_GUI_SHOT_STEPS")
            .unwrap_or_default()
            .split(',')
            .filter(|step| !step.is_empty())
            .map(String::from)
            .collect();
        Some(Self { path, steps, since: Instant::now(), asked: false, saved: Arc::default() })
    }

    pub fn size(&self) -> Option<[f32; 2]> {
        let (w, h) = self.steps.iter().find_map(|step| step.strip_prefix("size="))?.split_once('x')?;
        Some([w.parse().ok()?, h.parse().ok()?])
    }

    // the next menu entry to choose, if a step still asks for one
    pub fn next_pick(&self) -> Option<&str> {
        self.steps.iter().find_map(|step| step.strip_prefix("pick="))
    }

    // "yes" answers the first question, to get past it to the screen behind
    pub fn take_yes(&mut self) -> bool {
        let found = self.steps.iter().position(|step| step == "yes");
        if let Some(at) = found {
            self.steps.remove(at);
            self.since = Instant::now();
        }
        found.is_some()
    }

    pub fn picked(&mut self) {
        if let Some(at) = self.steps.iter().position(|step| step.starts_with("pick=")) {
            self.steps.remove(at);
        }
        self.since = Instant::now();
    }

    pub fn drive(&mut self, ctx: &egui::Context, ready: bool) {
        ctx.request_repaint();
        if self.saved.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // the settle time starts when there is something to show
        if !ready {
            self.since = Instant::now();
        }
        if !ready || self.next_pick().is_some() || self.asked || self.since.elapsed() < SETTLE {
            return;
        }
        self.asked = true;
        let path = self.path.clone();
        let saved = self.saved.clone();
        let callback = egui::ScreenshotCallback::new(move |shot| {
            let pixels: Vec<u8> = shot.pixels.iter().flat_map(|c| c.to_array()).collect();
            let size = [shot.size[0] as u32, shot.size[1] as u32];
            match image::save_buffer(&path, &pixels, size[0], size[1], image::ColorType::Rgba8) {
                Ok(()) => eprintln!("rust-ios-kit-gui: wrote {}", path.display()),
                Err(error) => eprintln!("rust-ios-kit-gui: screenshot: {error}"),
            }
            saved.store(true, Ordering::SeqCst);
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
    }
}
