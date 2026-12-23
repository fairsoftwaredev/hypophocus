//! What differs between computers: how much memory they have, and key
//! names as the user's keyboard shows them. Use these in every text that
//! names a modifier key, never "Ctrl" or "Alt" written out.

/// How much memory [RAM] this computer has [GB, as sold: Linux and Windows
/// report a little less]. None: it does not say.
pub fn ram() -> Option<f64> {
    let mut s = sysinfo::System::new().ok()?;
    s.refresh_memory();
    let gb = (s.total_memory() as f64 / (1u64 << 30) as f64).round();
    (gb >= 1.0).then_some(gb)
}

/// The command key: Cmd on a Mac, Ctrl on Windows and Linux. egui's zoom
/// [Cmd/Ctrl + scroll] and shortcuts use this key.
pub const COMMAND: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

/// Option on a Mac, Alt on Windows and Linux. Not used yet: name it with
/// this when a feature starts using it.
#[allow(dead_code)]
pub const ALT: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};

/// The key that deletes, as printed on it: "delete" on a Mac [where it
/// sends Backspace], Delete elsewhere.
pub const DELETE: &str = if cfg!(target_os = "macos") {
    "delete"
} else {
    "Delete"
};

/// The window and Dock/taskbar icon [gui/assets/icon.svg]. The Mac one
/// keeps the margin every Mac icon has; elsewhere the picture fills more.
pub fn icon() -> egui::IconData {
    let png: &[u8] = if cfg!(target_os = "macos") {
        include_bytes!("../assets/icon-mac-256.png")
    } else {
        include_bytes!("../assets/icon-256.png")
    };
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
}
