//! Nothing the user did is lost or put in the wrong place: damaged files,
//! corrections made during a run, photos added or removed, two experiments
//! at once, names with dots.

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hypophocus::plate::cuts::{Corrections, Decision, End, CORRECTIONS};
use hypophocus_app::app::{App, Experiment};
use hypophocus_app::experiments;
use std::path::{Path, PathBuf};
use std::time::Duration;

type H = Harness<'static, App>;

/// Photo `k`: four bright stems that grow and bend.
fn photo(k: usize) -> image::GrayImage {
    let mut img = image::GrayImage::from_fn(420, 420, |x, y| {
        image::Luma([60 + ((x * 7919 + y * 104_729) % 7) as u8])
    });
    for s in 0..4 {
        let (mut x, mut y) = (70.0 + 90.0 * s as f64, 330.0);
        let steps = 2 * (150 + 12 * k + 9 * s);
        for i in 0..steps {
            let bend = 0.12 * (k * i) as f64 / steps as f64;
            x += 0.5 * bend.sin();
            y -= 0.5 * bend.cos();
            for dy in -6i32..=6 {
                for dx in -6i32..=6 {
                    let (c, r) = (x.round() as i32 + dx, y.round() as i32 + dy);
                    let d2 = (c as f64 - x).powi(2) + (r as f64 - y).powi(2);
                    let p = &mut img.get_pixel_mut(c as u32, r as u32).0[0];
                    *p = (*p).max((60.0 + 120.0 * (-d2 / 8.0).exp()) as u8);
                }
            }
        }
    }
    img
}

/// A fresh folder, and in it one with photos of these names.
fn folder(tag: &str, names: &[&str]) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("hypophocus-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let photos = root.join("photos");
    std::fs::create_dir_all(&photos).unwrap();
    for (k, n) in names.iter().enumerate() {
        photo(k).save(photos.join(format!("{n}.png"))).unwrap();
    }
    (root, photos)
}

/// An experiment for these photos, short enough for the growth window.
fn create(root: &Path, name: &str, photos: &Path) -> PathBuf {
    let toml = experiments::create(&root.join("app"), name, photos).unwrap();
    let key = (("growth", "window_hours"), serde_json::json!(2.0));
    experiments::write_values(&toml, &[key]).unwrap();
    toml
}

fn window(root: &Path, toml: &Path) -> H {
    let mut app = App::new(root.join("app"));
    app.open(toml);
    Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_ui_state(
        |ui, app: &mut App| {
            app.poll(ui.ctx());
            app.draw(ui);
        },
        app,
    )
}

fn exp(h: &mut H) -> &mut Experiment {
    h.state_mut().exp.as_mut().unwrap()
}

/// Steps until `done`.
fn until(h: &mut H, what: &str, done: impl Fn(&App) -> bool) {
    for _ in 0..6000 {
        h.step();
        if done(h.state()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never: {what}");
}

fn run(h: &mut H) {
    h.step();
    let first = exp(h).cuts.is_none();
    h.get_by_label(if first { "Run analysis" } else { "Re-run analysis" }).click();
    until(h, "the run starts", |a| a.exp.as_ref().unwrap().running());
}

fn finish(h: &mut H) {
    until(h, "the run ends", |a| !a.exp.as_ref().unwrap().running());
    h.step();
    let log = exp(h).log.join("\n");
    assert!(log.contains("Analysis finished"), "{log}");
}

const FIVE: [&str; 5] = ["p1", "p2", "p3", "p4", "p5"];

#[test]
fn damaged_corrections_are_kept() {
    let (root, photos) = folder("damaged", &["p1", "p2"]);
    let toml = create(&root, "Damaged", &photos);
    let file = photos.join("configuration").join(CORRECTIONS);
    let mut h = window(&root, &toml);
    for s in 1..=20 {
        exp(&mut h).correct(s, End::Top, [10.0, 10.0]);
    }
    let whole = std::fs::read_to_string(&file).unwrap();
    let half = &whole[..whole.len() / 2];
    std::fs::write(&file, half).unwrap();
    drop(h);

    let mut h = window(&root, &toml);
    h.step();
    assert!(exp(&mut h).corrections_error.is_some());
    h.get_by_label_contains("Your corrections can't be read");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), half, "not touched");
    // Repaired meanwhile: the next correction is added to them
    std::fs::write(&file, &whole).unwrap();
    exp(&mut h).correct(21, End::Top, [10.0, 10.0]);
    let saved = || Corrections::load(&file).unwrap().unwrap().corrections.len();
    assert_eq!(saved(), 21);
    // Damaged for good: kept under another name
    std::fs::write(&file, half).unwrap();
    exp(&mut h).reload();
    exp(&mut h).correct(1, End::Top, [10.0, 10.0]);
    assert_eq!(saved(), 1);
    let kept = file.with_file_name("cut_corrections.unreadable.json");
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), half);
    h.step();
    h.get_by_label_contains("are kept in cut_corrections.unreadable.json");
    // The button does the same without a correction
    std::fs::write(&file, "?").unwrap();
    exp(&mut h).reload();
    h.step();
    h.get_by_label("Start without them").click();
    h.run_steps(2);
    assert!(!file.exists() && exp(&mut h).corrections_error.is_none());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn damaged_list_of_experiments_is_kept() {
    let (root, photos) = folder("list", &["p1"]);
    let base = root.join("app");
    create(&root, "One", &photos);
    let list = base.join("experiments.toml");
    let bad = std::fs::read_to_string(&list).unwrap().replace(']', "");
    std::fs::write(&list, &bad).unwrap();
    // Another appearance chosen, by an app that started before the damage
    experiments::write_appearance(&base, egui::ThemePreference::Dark).unwrap();
    let kept = |n: &str| std::fs::read_to_string(base.join(n)).unwrap();
    assert_eq!(kept("experiments.unreadable.toml"), bad);
    // At the start: told
    std::fs::write(&list, &bad).unwrap();
    let mut h: H = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_ui_state(
        |ui, app: &mut App| app.draw(ui),
        App::new(base.clone()),
    );
    h.step();
    h.get_by_label_contains("was damaged and starts empty");
    assert_eq!(kept("experiments.unreadable_2.toml"), bad);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn undo_in_a_photo_with_a_dot_in_its_name() {
    let names = ["2024-05-01 10", "2024-05-01 10.30"];
    let (root, photos) = folder("dots", &names);
    let toml = create(&root, "Dots", &photos);
    let mut h = window(&root, &toml);
    let e = exp(&mut h);
    for f in 0..2 {
        e.frame = f;
        e.correct(1, End::Top, [10.0, 10.0]);
    }
    e.frame = (0..2).find(|&f| e.frames[f].ends_with("2024-05-01 10.30.png")).unwrap();
    e.uncorrect(1, End::Top);
    e.uncorrect(1, End::Top);
    let left: Vec<&str> = e.corrections.corrections.iter().map(|c| c.image.as_str()).collect();
    assert_eq!(left, [names[0]]);
    std::fs::remove_dir_all(&root).unwrap();
}

/// The app knows by what the run used, not by file dates, whether a new
/// one is needed; and it finds each photo's lines by its name.
#[test]
fn corrections_during_a_run_and_photos_removed() {
    let (root, photos) = folder("during", &FIVE);
    let toml = create(&root, "During", &photos);
    let mut h = window(&root, &toml);
    run(&mut h);
    finish(&mut h);
    let e = exp(&mut h);
    assert!(!e.unanalysed);
    let line = |e: &Experiment, f: usize| {
        let c = e.cuts.as_ref().unwrap();
        c.seedlings[1].frames[f].as_ref().unwrap().uncut.clone()
    };
    let lines: Vec<_> = (0..5).map(|f| line(e, f)).collect();
    let top = e.cuts.as_ref().unwrap().seedlings[1].frames[4].as_ref().unwrap();
    let top = top.uncut[top.uncut.len() - 12];

    // Corrected after the run has read the corrections
    e.frame = 4;
    run(&mut h);
    until(&mut h, "the corrections are read", |a| {
        a.exp.as_ref().unwrap().log.iter().any(|l| l.contains("seedlings followed"))
    });
    let running = exp(&mut h).running();
    exp(&mut h).correct(2, End::Top, top);
    finish(&mut h);
    assert!(running, "the run was still going");
    assert!(exp(&mut h).unanalysed, "the run did not use it");
    drop(h);
    let mut h = window(&root, &toml);
    assert!(exp(&mut h).unanalysed, "still known after the app was closed");
    // Taken back: as analysed. Set again and analysed: used
    exp(&mut h).frame = 4;
    exp(&mut h).uncorrect(2, End::Top);
    assert!(!exp(&mut h).unanalysed);
    exp(&mut h).correct(2, End::Top, top);
    assert!(exp(&mut h).unanalysed);
    run(&mut h);
    finish(&mut h);
    assert!(!exp(&mut h).unanalysed);
    exp(&mut h).decide(2, Some(Decision::Ignore));
    assert!(exp(&mut h).unanalysed);
    exp(&mut h).decide(2, None);
    assert!(!exp(&mut h).unanalysed);
    drop(h);

    // Without the first photo, and with a new one at the end
    std::fs::rename(photos.join("p1.png"), photos.join("p6.png")).unwrap();
    let mut h = window(&root, &toml);
    let e = exp(&mut h);
    assert!(e.unanalysed);
    for f in 0..4 {
        assert_eq!(line(e, f), lines[f + 1], "photo {f}");
    }
    assert!(e.cuts.as_ref().unwrap().seedlings[1].frames[4].is_none());
    // The same from a cuts.json that does not list its photos [before
    // 0.1.10]
    let cuts = photos.join("configuration").join("cuts.json");
    let mut v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&cuts).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("images");
    std::fs::write(&cuts, v.to_string()).unwrap();
    e.reload();
    assert!(e.unanalysed);
    assert_eq!(line(e, 0), lines[1]);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn another_experiment_opened_during_a_run() {
    let (root, photos) = folder("two", &FIVE);
    let (root2, photos2) = folder("two-b", &["q1", "q2"]);
    let one = create(&root, "One", &photos);
    let two = create(&root, "Two", &photos2);
    let mut h = window(&root, &one);
    run(&mut h);
    h.state_mut().open(&two);
    h.step();
    assert!(!exp(&mut h).running());
    h.get_by_label("One [analysing]");
    // Back: still running, so no second run on the same files
    h.state_mut().open(&one);
    h.step();
    assert!(exp(&mut h).running());
    assert!(h.query_by_label("Run analysis").is_none());
    finish(&mut h);
    // Finished while the other one is shown
    run(&mut h);
    h.state_mut().open(&two);
    let cuts = photos.join("configuration").join("cuts.json");
    std::fs::remove_file(&cuts).unwrap();
    for _ in 0..6000 {
        h.step();
        if h.query_by_label("One [analysing]").is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    h.get_by_label("One");
    h.state_mut().open(&one);
    h.step();
    assert!(!exp(&mut h).running() && exp(&mut h).cuts.is_some());

    // Failed in the background: said in the list, and the log is kept
    let good = std::fs::read(photos.join("p3.png")).unwrap();
    std::fs::write(photos.join("p3.png"), &good[..good.len() / 2]).unwrap();
    run(&mut h);
    h.state_mut().open(&two);
    for _ in 0..6000 {
        h.step();
        if h.query_by_label("One [analysis failed]").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    h.get_by_label("One [analysis failed]");
    h.state_mut().open(&one);
    h.step();
    assert!(exp(&mut h).log.iter().any(|l| l.starts_with("Error:") && l.contains("p3.png")));
    assert!(h.query_by_label("One [analysis failed]").is_none());

    // The question about all corrections does not move to another experiment
    exp(&mut h).correct(1, End::Top, [10.0, 10.0]);
    h.step();
    h.get_by_label("Clear all...").click();
    h.run_steps(2);
    h.get_by_label("Delete every correction?");
    std::fs::copy(&cuts, photos2.join("configuration").join("cuts.json")).unwrap();
    h.state_mut().open(&two);
    h.run_steps(2);
    h.get_by_label("Clear all...");
    assert!(h.query_by_label("Delete every correction?").is_none());
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&root2).unwrap();
}

/// What the last run found worth a look is shown, also when the
/// experiment is opened again; groups that would share files block the run.
#[test]
fn worth_a_look_and_groups_sharing_files() {
    let (root, photos) = folder("look", &["p1", "p2"]);
    let toml = create(&root, "Look", &photos);
    let conf = photos.join("configuration");
    std::fs::write(conf.join("cuts.json"), r#"{"images":["p1","p2"],"seedlings":[]}"#).unwrap();
    let raw = photos.join("results").join("raw_data");
    std::fs::create_dir_all(&raw).unwrap();
    let results = r#"{"to_check":["Seedling 3: the tip angle jumps"]}"#;
    std::fs::write(raw.join("results.json"), results).unwrap();
    let mut h = window(&root, &toml);
    h.step();
    assert!(h.query_by_label("Seedling 3: the tip angle jumps").is_none(), "folded");
    h.get_by_label("Worth a look: 1").click();
    h.run_steps(20);
    h.get_by_label("Seedling 3: the tip angle jumps");

    let e = exp(&mut h);
    for (name, numbers) in [("phot1", "1"), ("PHOT1", "2")] {
        e.fields.add_group();
        let g = e.fields.groups.last_mut().unwrap();
        (g.name, g.numbers) = (name.into(), numbers.into());
    }
    e.save_picked();
    assert!(e.picked.groups.is_empty(), "not saved");
    h.step();
    h.get_by_label_contains("would have the same names as those of 'phot1'");
    h.get_by_label("Fix the seedlings and groups first [see above].");
    std::fs::remove_dir_all(&root).unwrap();
}
