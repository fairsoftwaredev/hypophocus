//! Light or dark: the choice [saved in the app's own folder], and the
//! app's colours for texts in each. The photo is always shown on dark.

use egui::{Color32, Stroke, ThemePreference, Ui, Visuals};

/// The choices, as shown and as saved.
pub const CHOICES: [(ThemePreference, &str, &str); 3] = [
    (ThemePreference::System, "Like the system", "system"),
    (ThemePreference::Light, "Light", "light"),
    (ThemePreference::Dark, "Dark", "dark"),
];

fn pick(ui: &Ui, dark: [u8; 3], light: [u8; 3]) -> Color32 {
    let [r, g, b] = if ui.visuals().dark_mode { dark } else { light };
    Color32::from_rgb(r, g, b)
}

/// Dark, whatever the choice: for what is drawn on or around the photo.
pub fn always_dark(ui: &mut Ui) {
    *ui.visuals_mut() = Visuals::dark();
}

/// Buttons and fields that stand out on the settings screen in light too:
/// egui's are as grey as what is around them.
pub fn clear_widgets(ui: &mut Ui) {
    if !ui.visuals().dark_mode {
        let w = &mut ui.visuals_mut().widgets.inactive;
        w.bg_fill = Color32::WHITE;
        w.weak_bg_fill = Color32::WHITE;
        w.bg_stroke = Stroke::new(1.0, Color32::from_gray(170));
    }
}

/// Behind the settings screen, and its top bar.
pub fn page(ui: &Ui) -> Color32 {
    pick(ui, [20; 3], [250; 3])
}
pub fn bar(ui: &Ui) -> Color32 {
    pick(ui, [35; 3], [232; 3])
}

/// Names and titles.
pub fn strong(ui: &Ui) -> Color32 {
    pick(ui, [255; 3], [0; 3])
}

/// Descriptions and notes.
pub fn dim(ui: &Ui) -> Color32 {
    pick(ui, [160; 3], [85; 3])
}

/// Hints about the analysis [changes not used yet, the tip].
pub fn hint(ui: &Ui) -> Color32 {
    pick(ui, [0, 200, 240], [0, 105, 140])
}

/// Settings not at their default: text and bar, and behind them [the
/// purple of the app icon].
pub fn own(ui: &Ui) -> Color32 {
    pick(ui, [140, 134, 230], [88, 80, 175])
}
pub fn own_fill(ui: &Ui) -> Color32 {
    pick(ui, [40, 38, 66], [231, 229, 249])
}

pub fn error(ui: &Ui) -> Color32 {
    pick(ui, [230, 80, 60], [190, 35, 20])
}

pub fn warn(ui: &Ui) -> Color32 {
    pick(ui, [230, 160, 60], [145, 85, 0])
}

/// "Really ...?"
pub fn ask(ui: &Ui) -> Color32 {
    pick(ui, [230, 120, 60], [175, 70, 10])
}
