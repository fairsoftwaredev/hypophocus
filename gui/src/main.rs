//! `hypophocus-app`: the HypoPhocus window. Experiments in the sidebar;
//! the photos with every seedling's midline and cut points; dragging a
//! cut point corrects it [cut_corrections.json]; "Run analysis" runs the
//! analysis on the experiment.

// No console window behind the app on Windows [release builds].
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use hypophocus_app::{app, experiments, platform};

fn main() -> eframe::Result<()> {
    let base = experiments::base_dir();
    let _ = std::fs::create_dir_all(&base);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HypoPhocus")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(platform::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "HypoPhocus",
        options,
        Box::new(move |_cc| Ok(Box::new(app::App::new(base)))),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn icons_load() {
        for png in [
            &include_bytes!("../assets/icon-mac-256.png")[..],
            &include_bytes!("../assets/icon-256.png")[..],
        ] {
            let icon = eframe::icon_data::from_png_bytes(png).unwrap();
            assert_eq!((icon.width, icon.height), (256, 256));
        }
        assert_eq!(super::platform::icon().width, 256);
    }
}
