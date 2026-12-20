//! `hypophocus-app`: the HypoPhocus window. Experiments in the sidebar;
//! the photos with every seedling's midline and cut points; dragging a
//! cut point corrects it [cut_corrections.json]; "Run analysis" runs the
//! analysis on the experiment.

use hypophocus_app::{app, experiments};

fn main() -> eframe::Result<()> {
    let base = experiments::base_dir();
    let _ = std::fs::create_dir_all(&base);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HypoPhocus")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "HypoPhocus",
        options,
        Box::new(move |_cc| Ok(Box::new(app::App::new(base)))),
    )
}
