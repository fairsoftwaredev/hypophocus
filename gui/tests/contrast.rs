//! Every text can be read, in the light and the dark mode of the system:
//! its contrast to what it is drawn on.

use egui::{Color32, Rect, Shape, ThemePreference};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hypophocus_app::app::App;
use hypophocus_app::experiments;
use hypophocus_app::seedlings::Picked;
use serde_json::json;

/// As WCAG defines it: 1 [the same] to 21 [black on white].
fn contrast(a: Color32, b: Color32) -> f32 {
    let l = |c: Color32| {
        let c = egui::Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() + 0.05
    };
    (l(a) / l(b)).max(l(b) / l(a))
}

/// Texts with less contrast than 3 to the last area filled below them.
/// Left out: on a disabled button [half transparent] or on the photo.
fn unreadable(h: &Harness<'static, App>, seen: &mut usize) -> Vec<String> {
    fn go(s: &Shape, filled: &mut Vec<(Rect, Option<Color32>)>, seen: &mut usize, bad: &mut Vec<String>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| go(s, filled, seen, bad)),
            Shape::Rect(r) if r.fill != Color32::TRANSPARENT => {
                let plain = r.brush.is_none() && r.fill.is_opaque();
                filled.push((r.rect, plain.then_some(r.fill)));
            }
            Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                filled.push((m.calc_bounds(), None));
            }
            // The gradient behind the example pictures: its lightest colour
            Shape::Mesh(m) if m.vertices.iter().all(|v| v.color.is_opaque()) => {
                let light = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
                if let Some(v) = m.vertices.iter().max_by_key(|v| light(v.color)) {
                    filled.push((m.calc_bounds(), Some(v.color)));
                }
            }
            Shape::Text(t) if t.opacity_factor > 0.99 => {
                let at = t.visual_bounding_rect().center();
                let Some(&(_, Some(back))) = filled.iter().rev().find(|(r, _)| r.contains(at)) else {
                    return;
                };
                for part in &t.galley.job.sections {
                    let c = match (t.override_text_color, part.format.color) {
                        (Some(c), _) => c,
                        (None, Color32::PLACEHOLDER) => t.fallback_color,
                        (None, c) => c,
                    };
                    *seen += 1;
                    if c.is_opaque() && contrast(c, back) < 3.0 {
                        bad.push(format!(
                            "{:.1} {c:?} on {back:?}: {}",
                            contrast(c, back),
                            t.galley.text()
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    let (mut filled, mut bad) = (Vec::new(), Vec::new());
    for s in &h.output().shapes {
        go(&s.shape, &mut filled, seen, &mut bad);
    }
    bad
}

fn check(theme: ThemePreference) {
    let root = std::env::temp_dir().join(format!("hypophocus-c-{theme:?}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let photos = root.join("photos");
    std::fs::create_dir_all(photos.join("results/raw_data")).unwrap();
    for i in 0..2 {
        image::GrayImage::from_pixel(40, 40, image::Luma([100]))
            .save(photos.join(format!("p{i}.png")))
            .unwrap();
    }
    let toml = experiments::create(&root.join("app"), "Test", &photos).unwrap();
    // Analysed: seedling 1 found in photo 0 and suggested in photo 1
    let results = json!({ "settings": experiments::read_config(&toml).unwrap() }).to_string();
    std::fs::write(photos.join("results/raw_data/results.json"), results).unwrap();
    let line = json!([[20.0, 5.0], [20.0, 20.0], [20.0, 35.0]]);
    let cuts = json!({ "seedlings": [{ "seedling": 1, "frames": [
        { "uncut": line },
        { "uncut": line, "suggestion": "open" },
    ]}]});
    std::fs::write(toml.with_file_name("cuts.json"), cuts.to_string()).unwrap();
    experiments::write_appearance(&root.join("app"), theme).unwrap();
    let mut app = App::new(root.join("app"));
    app.open(&toml);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 6000.0))
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    // Sections open at once
    h.ctx.all_styles_mut(|s| s.animation_time = 0.0);
    h.run_steps(5);
    let (mut bad, mut seen) = (Vec::new(), 0);
    let mut look = |h: &Harness<'static, App>, what: &str| {
        bad.extend(unreadable(h, &mut seen).into_iter().map(|b| format!("{what}: {b}")));
    };
    look(&h, "photos, tip");
    // Changed, with a mistake in the groups
    let picked = Picked {
        exclude: vec![2],
        groups: vec![("Col-0".into(), vec![1, 99])],
        ..Default::default()
    };
    experiments::write_picked(&toml, &picked).unwrap();
    h.state_mut().open(&toml);
    let e = h.state_mut().exp.as_mut().unwrap();
    e.save_values(&[
        (("detection", "min_contrast"), json!(0.4)),
        (("plot", "tip_angle_range"), json!([-50.0, 50.0])),
        (("bending", "curvature"), json!(false)),
    ])
    .unwrap();
    h.run_steps(5);
    look(&h, "photos, changed");
    // Every section and example open
    h.get_by_label("All settings...").click();
    h.run_steps(5);
    for label in ["Advanced", "Example: "] {
        let n = h.get_all_by_label_contains(label).count();
        for i in 0..n {
            h.get_all_by_label_contains(label).nth(i).unwrap().click();
            h.run_steps(2);
        }
    }
    look(&h, "settings");
    h.get_by_label("Restore default settings").click();
    h.run_steps(5);
    look(&h, "settings, restore");
    std::fs::remove_dir_all(root).unwrap();
    assert!(seen > 300, "only {seen} texts looked at");
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{theme:?}, hard to read:\n{}", bad.join("\n"));
}

#[test]
fn light_mode() {
    check(ThemePreference::Light);
}

#[test]
fn dark_mode() {
    check(ThemePreference::Dark);
}
