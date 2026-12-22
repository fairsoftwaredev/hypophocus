//! Pictures of the settings screen, for checking it by eye. Not run by
//! default:
//!
//! HYPOPHOCUS_SHOT_EXPERIMENT=<photo folder of an analysed experiment, a
//! copy: its settings are changed> HYPOPHOCUS_SHOT_OUT=<folder for the
//! PNGs> cargo test --release -p hypophocus-app --test settings_shots --
//! --ignored --test-threads=1 [a debug build stops at photos larger than 2048 pixels]

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hypophocus_app::app::App;
use hypophocus_app::experiments;
use hypophocus_app::figures::{Pic, SIZE};
use hypophocus_app::settings::SECTIONS;
use std::path::PathBuf;

/// Every example picture, a row per setting.
#[test]
#[ignore]
fn example_pictures() {
    let out = PathBuf::from(std::env::var("HYPOPHOCUS_SHOT_OUT").expect("set HYPOPHOCUS_SHOT_OUT"));
    let all: Vec<_> = SECTIONS.iter().flat_map(|s| s.settings).collect();
    for (n, part) in all.chunks(12).enumerate() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1640.0, 6.0 * 205.0))
            .with_pixels_per_point(2.0)
            .wgpu()
            .build_ui(|ui| {
                for (i, s) in part.iter().enumerate() {
                    let o = egui::pos2(820.0 * (i % 2) as f32 + 8.0, 205.0 * (i / 2) as f32 + 4.0);
                    ui.painter().text(
                        o,
                        egui::Align2::LEFT_TOP,
                        format!("{} [{}.{}]", s.name, s.at.0, s.at.1),
                        egui::FontId::proportional(15.0),
                        egui::Color32::WHITE,
                    );
                    for (k, c) in s.cases.iter().enumerate() {
                        let a = o + egui::vec2(266.0 * k as f32, 24.0);
                        let p = Pic::new(ui.painter(), egui::Rect::from_min_size(a, SIZE), k == 1);
                        (s.draw)(&p, &c.0);
                    }
                }
            });
        h.run_steps(2);
        let f = out.join(format!("settings_examples_{}.png", n + 1));
        h.render().expect("render").save(&f).unwrap();
        println!("wrote {}", f.display());
    }
}

/// The screen as the user goes through it.
#[test]
#[ignore]
fn screen_dark() {
    screen(egui::ThemePreference::Dark, "");
}

#[test]
#[ignore]
fn screen_light() {
    screen(egui::ThemePreference::Light, "light_");
}

fn screen(look: egui::ThemePreference, tag: &str) {
    let var = |k: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| panic!("set {k}")));
    let (photos, out) = (var("HYPOPHOCUS_SHOT_EXPERIMENT"), var("HYPOPHOCUS_SHOT_OUT"));
    let base = out.join(format!("settings_app{tag}"));
    let _ = std::fs::remove_dir_all(&base);
    let toml = experiments::open_existing(&base, &photos).unwrap();
    experiments::write_appearance(&base, look).unwrap();
    let mut app = App::new(base);
    app.open(&toml);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 1000.0))
        .with_pixels_per_point(2.0)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    h.run_steps(3);
    let save = |h: &mut Harness<'static, App>, name: &str| {
        // Longer than a header takes to open
        h.run_steps(30);
        let f = out.join(format!("settings_{tag}{name}.png"));
        h.render().expect("render").save(&f).unwrap();
        println!("wrote {}", f.display());
    };
    h.get_by_label("All settings...").click();
    save(&mut h, "a_opened");
    let e = h.state_mut().exp.as_mut().unwrap();
    e.save_values(&[
        (("detection", "min_contrast"), 0.4.into()),
        (("detection", "min_length_mm"), 3.0.into()),
        (("bending", "smooth_mm"), 0.3.into()),
        (("detection", "border"), 0.05.into()),
    ])
    .unwrap();
    h.run_steps(2);
    h.get_by_label("Example: Least contrast").click();
    // Until it is open and nothing moves any more
    h.run_steps(30);
    h.get_all_by_label("Advanced [1 not at the default]")
        .next()
        .unwrap()
        .click();
    save(&mut h, "b_changed");
    // Opened again: the advanced setting changed is shown with the others
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.get_by_label("All settings...").click();
    h.run_steps(2);
    h.get_by_label("Restore default settings").click();
    h.run_steps(2);
    h.get_by_label("Example: Least contrast").click();
    h.run_steps(20);
    for l in ["Smooth the curvature along the stem", "Colours of the REGR map"] {
        h.get_by_label(&format!("Example: {l}")).scroll_to_me();
        h.run_steps(20);
        h.get_by_label(&format!("Example: {l}")).click();
        h.run_steps(20);
        h.get_by_label(&format!("Example: {l}")).scroll_to_me();
        save(&mut h, if l.starts_with('S') { "c_bending" } else { "d_graphs" });
    }
    h.set_size(egui::vec2(900.0, 700.0));
    h.run_steps(5);
    h.get_by_label("Example: Colours of the REGR map").scroll_to_me();
    save(&mut h, "e_narrow");
    // The photo, with a mistake in the groups and the menu open
    h.set_size(egui::vec2(1400.0, 1000.0));
    let picked = hypophocus_app::seedlings::Picked {
        groups: vec![("Col-0".into(), vec![1, 999])],
        ..Default::default()
    };
    experiments::write_picked(&toml, &picked).unwrap();
    h.state_mut().open(&toml);
    h.run_steps(3);
    let e = h.state_mut().exp.as_mut().unwrap();
    if let Some(&(s, f)) = e.open_suggestions().first() {
        hypophocus_app::viewer::show_line(e, s, f);
    }
    for _ in 0..1000 {
        h.run_steps(1);
        let e = h.state().exp.as_ref().unwrap();
        if e.textures.map.contains_key(&e.frame) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.get_by_label("Appearance").click();
    save(&mut h, "f_photo");
}
