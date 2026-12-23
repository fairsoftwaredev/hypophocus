//! The settings screen: what it saves, and getting back to the defaults.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hypophocus_app::app::App;
use hypophocus_app::experiments;
use hypophocus_app::seedlings::Picked;
use serde_json::json;
use std::path::PathBuf;

/// An experiment with two small photos: the app, and its settings file.
fn app(tag: &str) -> (Harness<'static, App>, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("hypophocus-set-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let photos = root.join("photos");
    std::fs::create_dir_all(&photos).unwrap();
    for i in 0..2 {
        image::GrayImage::from_pixel(40, 40, image::Luma([100]))
            .save(photos.join(format!("p{i}.png")))
            .unwrap();
    }
    let toml = experiments::create(&root.join("app"), "Test", &photos).unwrap();
    let mut app = App::new(root.join("app"));
    app.open(&toml);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    h.run_steps(3);
    (h, toml, root)
}

fn click(h: &mut Harness<'static, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn is_open(h: &Harness<'static, App>) -> bool {
    h.state().exp.as_ref().unwrap().settings_screen.is_some()
}

#[test]
fn changes_are_saved_and_can_be_reset() {
    let (mut h, toml, root) = app("save");
    let before = std::fs::read_to_string(&toml).unwrap();
    click(&mut h, "All settings...");
    assert!(is_open(&h));
    click(&mut h, "Stop at the root: No");
    let text = std::fs::read_to_string(&toml).unwrap();
    // Only that value changed, every comment is still there
    assert_eq!(text, before.replace("cut_root = true", "cut_root = false"));
    click(&mut h, "Reset Stop at the root");
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), before);
    // Esc: back to the photos
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!is_open(&h));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn restoring_the_defaults_keeps_what_is_the_experiments_own() {
    let (mut h, toml, root) = app("restore");
    let picked = Picked {
        exclude: vec![2],
        groups: vec![("Col-0".into(), vec![1, 3])],
        ..Default::default()
    };
    experiments::write_picked(&toml, &picked).unwrap();
    experiments::write_values(
        &toml,
        &[
            (("detection", "pix_per_mm"), json!(42.5)),
            (("data", "hours_per_frame"), json!(0.5)),
        ],
    )
    .unwrap();
    let own = std::fs::read_to_string(&toml).unwrap();
    experiments::write_values(
        &toml,
        &[
            (("detection", "min_contrast"), json!(0.3)),
            (("bending", "points"), json!(50)),
            (("bending", "positive"), json!("right")),
            (("plot", "regr_range"), json!([0.0, 1.5])),
        ],
    )
    .unwrap();
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(text.contains("points = 50 "), "a whole number: {text}");
    h.state_mut().open(&toml);
    h.run_steps(3);
    click(&mut h, "All settings...");
    click(&mut h, "Restore default settings");
    // Asked first
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), text);
    click(&mut h, "Restore");
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), own);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_value_the_analysis_would_not_take_is_not_saved() {
    let (mut h, toml, root) = app("refused");
    let before = std::fs::read_to_string(&toml).unwrap();
    let e = h.state_mut().exp.as_mut().unwrap();
    // Below ridge_low_percentile
    let r = e.save_values(&[(("detection", "ridge_percentile"), json!(50.0))]);
    assert!(r.is_err());
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), before);
    std::fs::remove_dir_all(root).unwrap();
}

/// What changed since the last run is said on the screen, with the value
/// it had.
#[test]
fn changes_since_the_last_run_are_shown() {
    let (mut h, toml, root) = app("since");
    let raw = root.join("photos/results/raw_data");
    std::fs::create_dir_all(&raw).unwrap();
    let mut last = experiments::read_config(&toml).unwrap();
    last["detection"]["min_contrast"] = json!(0.3);
    let results = json!({ "settings": last }).to_string();
    std::fs::write(raw.join("results.json"), results).unwrap();
    h.state_mut().open(&toml);
    h.run_steps(3);
    click(&mut h, "All settings...");
    h.get_by_label("1 setting changed since the last analysis: re-run it to use it.");
    h.get_by_label("Changed since the last analysis [was 0.30].");
    // Analysed, so the sidebar says so too, until it is set back
    let cuts = json!({ "hours_per_frame": 1.0, "frames": [], "seedlings": [] }).to_string();
    std::fs::write(toml.parent().unwrap().join("cuts.json"), cuts).unwrap();
    h.state_mut().open(&toml);
    let e = h.state_mut().exp.as_mut().unwrap();
    assert!(e.cuts.is_some());
    assert!(e.unanalysed);
    e.save_values(&[(("detection", "min_contrast"), json!(0.3))]).unwrap();
    assert!(!e.unanalysed);
    e.settings.pix_per_mm = 31.0;
    e.save_settings();
    assert!(e.unanalysed);
    std::fs::remove_dir_all(root).unwrap();
}

fn min_contrast(toml: &std::path::Path) -> f64 {
    let c = experiments::read_config(toml).unwrap();
    c["detection"]["min_contrast"].as_f64().unwrap()
}

#[test]
fn numbers_can_be_typed_and_dragged() {
    let (mut h, toml, root) = app("number");
    click(&mut h, "All settings...");
    let field = |h: &Harness<'static, App>| {
        h.get_by_role_and_label(Role::SpinButton, "Least contrast").rect().center()
    };
    let at = field(&h);
    // Typed: saved with Enter, rounded to what is shown
    h.get_by_role_and_label(Role::SpinButton, "Least contrast").click();
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("0.348".into()));
    h.run_steps(2);
    assert_eq!(min_contrast(&toml), 0.5, "not saved while typing");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(min_contrast(&toml), 0.35);
    // Dragged to the right: larger
    h.drag_at(at);
    h.run_steps(1);
    for i in 1..=30 {
        h.hover_at(at + egui::vec2(2.0 * i as f32, 0.0));
        h.run_steps(1);
    }
    h.drop_at(at + egui::vec2(60.0, 0.0));
    h.run_steps(3);
    let v = min_contrast(&toml);
    assert!(v > 0.4 && v < 2.0, "{v}");
    assert!(((v * 100.0).round() / 100.0 - v).abs() < 1e-12, "{v}");
    std::fs::remove_dir_all(root).unwrap();
}

/// Esc while typing a value only leaves the field.
#[test]
fn escape_leaves_the_field_first() {
    let (mut h, toml, root) = app("escape");
    click(&mut h, "All settings...");
    h.get_by_role_and_label(Role::SpinButton, "Least contrast").click();
    h.run_steps(3);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(is_open(&h));
    assert_eq!(min_contrast(&toml), 0.5);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!is_open(&h));
    std::fs::remove_dir_all(root).unwrap();
}

/// Light, dark or like the system: used at once, kept for the next start
/// and when the list of experiments changes.
#[test]
fn appearance_is_kept() {
    let (mut h, toml, root) = app("look");
    let base = root.join("app");
    let theme = |h: &Harness<'static, App>| h.ctx.theme();
    // Like the system, unless something else was chosen
    for t in [egui::Theme::Light, egui::Theme::Dark] {
        h.input_mut().system_theme = Some(t);
        h.run_steps(3);
        assert_eq!(theme(&h), t);
    }
    click(&mut h, "Appearance");
    click(&mut h, "Light");
    assert_eq!(theme(&h), egui::Theme::Light);
    assert_eq!(experiments::read_appearance(&base), egui::ThemePreference::Light);
    assert_eq!(experiments::list(&base).len(), 1);
    experiments::forget(&base, &toml).unwrap();
    assert_eq!(experiments::read_appearance(&base), egui::ThemePreference::Light);
    std::fs::remove_dir_all(root).unwrap();
}

/// The memory for the photos: 1 GB unless chosen, kept like the appearance
/// and beside it. Not in settings.toml: it belongs to the computer.
#[test]
fn photo_memory_is_kept() {
    let (mut h, toml, root) = app("memory");
    let base = root.join("app");
    let before = std::fs::read_to_string(&toml).unwrap();
    assert_eq!(experiments::read_photo_memory(&base), 1.0);
    h.state_mut().ram = Some(48.0);
    click(&mut h, "Memory");
    h.get_by_role_and_label(Role::SpinButton, "Memory [RAM] for photos")
        .click();
    h.run_steps(3);
    // Typed: saved once complete, not at the first digit
    for c in ["1", "6"] {
        h.event(egui::Event::Text(c.into()));
        h.run_steps(3);
        assert_eq!(experiments::read_photo_memory(&base), 1.0);
    }
    h.get_by_label_contains("has 48 GB of RAM: with more than 12 GB");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(experiments::read_photo_memory(&base), 16.0);
    experiments::write_appearance(&base, egui::ThemePreference::Dark).unwrap();
    assert_eq!(experiments::read_photo_memory(&base), 16.0);
    experiments::write_photo_memory(&base, 2.0).unwrap();
    assert_eq!(experiments::read_appearance(&base), egui::ThemePreference::Dark);
    assert_eq!(experiments::list(&base).len(), 1);
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), before);
    // Written by hand: a whole number is fine, nonsense is not used
    let f = base.join("experiments.toml");
    for (v, gb) in [("3", 3.0), ("-1", 1.0), ("\"lots\"", 1.0)] {
        std::fs::write(&f, format!("photo_memory_gb = {v}\n")).unwrap();
        assert_eq!(experiments::read_photo_memory(&base), gb);
    }
    std::fs::remove_dir_all(root).unwrap();
}
