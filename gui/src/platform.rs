//! Key names as the user's keyboard shows them. Use these in every text
//! that names a modifier key, never "Ctrl" or "Alt" written out.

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
