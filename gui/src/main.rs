#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod artwork;
mod bridge;
mod icons;
mod language;
mod material;
mod motion;
mod shapes;
mod shot;
mod side;
mod theme;
mod widgets;

use eframe::egui;

const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.as_slice(), [flag] if flag == "-V" || flag == "--version") {
        println!("rust-ios-kit-gui {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // the same flags as the terminal program, help ends the process inside the parser
    let opts = match rik::cli::parse(args) {
        Ok(opts) => opts,
        Err(error) => {
            eprintln!("rust-ios-kit-gui: {error}");
            std::process::exit(2);
        }
    };
    let shot = shot::Shot::from_env();
    let icon = image::load_from_memory(ICON).map(|image| image.into_rgba8());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("rust-ios-kit")
        .with_app_id("rust-ios-kit")
        .with_active(shot.is_none())
        .with_inner_size(shot.as_ref().and_then(shot::Shot::size).unwrap_or([1080.0, 720.0]))
        .with_min_inner_size([640.0, 500.0]);
    match icon {
        Ok(icon) => {
            let (width, height) = icon.dimensions();
            viewport = viewport.with_icon(egui::IconData { rgba: icon.into_raw(), width, height });
        }
        Err(error) => eprintln!("rust-ios-kit-gui: cannot decode the icon: {error}"),
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("rust-ios-kit", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, opts, shot)?))))
}

#[cfg(test)]
mod tests {
    use super::ICON;

    #[test]
    fn launcher_icons_match_the_window() {
        let image = image::load_from_memory(ICON).unwrap();
        assert_eq!((image.width(), image.height()), (256, 256));
        let pixels = image.to_rgba8();
        for (x, y) in [(0, 0), (0, 255), (255, 0), (255, 255)] {
            assert_eq!(pixels[(x, y)][3], 0);
        }
        assert_eq!(pixels[(128, 128)][3], 255);
        let ico = include_bytes!("../assets/icon.ico");
        let icns = include_bytes!("../assets/icon.icns");
        assert!(ico.starts_with(&[0, 0, 1, 0]));
        assert!(icns.starts_with(b"icns"));
        for bundle in [ico.as_slice(), icns.as_slice()] {
            assert!(bundle.windows(ICON.len()).any(|data| data == ICON));
        }
    }
}
