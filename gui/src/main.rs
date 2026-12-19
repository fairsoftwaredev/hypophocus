//! `hq-gui`: a window for hq. Experiments in the sidebar; the photos with
//! every seedling's midline and cut points; dragging a cut point corrects
//! it [cut_corrections.json]; "Run analysis" runs hq on the experiment.

use hq_gui::{app, experiments};

fn main() -> eframe::Result<()> {
    let base = experiments::base_dir();
    let _ = std::fs::create_dir_all(&base);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HypoQuantyl")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "HypoQuantyl",
        options,
        Box::new(move |_cc| Ok(Box::new(app::App::new(base)))),
    )
}
