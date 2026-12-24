//! What used to go wrong without a word: the order of the photos, hidden
//! files, results of an earlier run, few photos, seedlings left out.

mod common;

use hypophocus::plate::{list_frames, output, run, PlateConfig, PlateResult};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const SETTINGS: &str =
    "[data]\nimages = \"..\"\nextension = \"bmp\"\n[growth]\nwindow_hours = 2.0\n";

/// A plate with these photos [name, which one, brightness of the stems; not
/// photo 0: stems straight as a ruler pass for background stripes].
fn plate(tag: &str, photos: &[(&str, usize, f64)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hypophocus-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("configuration")).unwrap();
    for (name, k, stem) in photos {
        common::photo(*k, *stem).save(dir.join(format!("{name}.bmp"))).unwrap();
    }
    dir
}

/// Runs with these settings added; the result and the log.
fn analyse(dir: &Path, more: &str) -> (PlateResult, String) {
    let toml = dir.join("configuration").join("settings.toml");
    std::fs::write(&toml, format!("{SETTINGS}{more}")).unwrap();
    let cfg = PlateConfig::load(&toml).unwrap();
    let log = Mutex::new(Vec::new());
    let r = run(&cfg, &|s| log.lock().unwrap().push(s)).unwrap();
    output::write_all(&cfg, &r).unwrap();
    (r, log.into_inner().unwrap().join("\n"))
}

fn table(dir: &Path, name: &str) -> Vec<Vec<String>> {
    let s = std::fs::read_to_string(dir.join("results/raw_data").join(name)).unwrap();
    s.lines().map(|l| l.split(',').map(str::to_string).collect()).collect()
}

#[test]
fn photos_in_the_order_of_their_numbers() {
    let names: Vec<String> = (8..13).map(|k| format!("img_{k}")).collect();
    let photos: Vec<(&str, usize, f64)> =
        names.iter().enumerate().map(|(k, n)| (n.as_str(), k + 1, 120.0)).collect();
    let dir = plate("order", &photos);
    // What a Mac leaves beside a photo on a USB stick
    std::fs::write(dir.join("._img_8.bmp"), "no photo").unwrap();
    let found: Vec<String> = list_frames(&dir, "bmp")
        .unwrap()
        .iter()
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(found, names);
    let (r, log) = analyse(&dir, "");
    assert!(log.contains("numbers in their names: img_9 before img_10"), "{log}");
    // The stems grow from photo to photo
    let t = &r.tracks[1];
    let length = |f: usize| t.frames[f].as_ref().unwrap().length;
    assert!((1..5).all(|f| length(f) > length(f - 1)));
    std::fs::remove_dir_all(&dir).unwrap();
}

const FIVE: [(&str, usize, f64); 5] =
    [("p1", 1, 120.0), ("p2", 2, 120.0), ("p3", 3, 120.0), ("p4", 4, 120.0), ("p5", 5, 120.0)];

#[test]
fn results_of_an_earlier_run_go() {
    // [enough of them for fits]
    let mut photos = FIVE.to_vec();
    photos.extend([("p6", 6, 120.0), ("p7", 7, 120.0), ("p8", 8, 120.0)]);
    let dir = plate("stale", &photos);
    let raw = dir.join("results").join("raw_data");
    let plots = dir.join("results").join("plots");
    analyse(&dir, "[groups]\nWT = [1, 2]\nphot = [3]\nold = [4, 5]\n");
    assert!(raw.join("curvature_old.csv").exists() && raw.join("curvature_phot.csv").exists());
    assert!(plots.join("group_old.png").exists());
    // The user's own file, and a result opened and changed
    std::fs::write(raw.join("mine.csv"), "1").unwrap();
    std::fs::write(raw.join("curvature_old_sem.csv"), "changed").unwrap();
    // A list from elsewhere must not lead out of the results folder
    let list = raw.join("results.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    std::fs::write(dir.join("notes.txt"), "abc").unwrap();
    v["files"]["../notes.txt"] = 3.into();
    v["files"][dir.join("notes.txt").to_str().unwrap()] = 3.into();
    std::fs::write(&list, v.to_string()).unwrap();

    analyse(&dir, "[groups]\nWT = [1, 2]\nPhot = [3]\nnew = [4, 5]\n");
    for gone in ["curvature_old.csv", "regr_map_old.csv"] {
        assert!(!raw.join(gone).exists(), "{gone}");
    }
    assert!(!plots.join("group_old.png").exists());
    assert!(raw.join("curvature_new.csv").exists() && raw.join("curvature_Phot.csv").exists());
    assert_eq!(std::fs::read_to_string(raw.join("mine.csv")).unwrap(), "1");
    assert_eq!(std::fs::read_to_string(raw.join("curvature_old_sem.csv")).unwrap(), "changed");
    assert!(dir.join("notes.txt").exists());
    let left: Vec<_> = std::fs::read_dir(dir.join("results")).unwrap().collect();
    assert_eq!(left.len(), 2, "raw_data and plots only: {left:?}");

    // Without groups and fits: their folder goes as well
    assert!(plots.join("fits").exists());
    analyse(&dir, "[fit]\nvelocity = false\ntip_angle = false\n");
    assert!(!plots.join("fits").exists() && !raw.join("groups.csv").exists());
    assert!(raw.join("tip_angle.csv").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A mean of one seedling has no standard error, and groups.csv says how
/// many seedlings are behind its numbers.
#[test]
fn one_seedling_has_no_standard_error() {
    let dir = plate("sem", &FIVE);
    analyse(&dir, "[groups]\none = [2]\ntwo = [3, 4]\n");
    let t = table(&dir, "groups_tip_angle.csv");
    let col = |n: &str| t[0].iter().position(|c| c == n).unwrap();
    assert!(t[1..].iter().all(|r| r[col("one_sem")] == "NaN" && r[col("one_mean")] != "NaN"));
    assert!(t[1..].iter().all(|r| r[col("two_sem")] != "NaN"));
    let g = table(&dir, "groups.csv");
    let col = |n: &str| g[0].iter().position(|c| c == n).unwrap();
    assert!(g.iter().all(|r| r.len() == g[0].len()));
    assert_eq!(g[1][col("bending_n")], "1");
    assert_eq!(g[4][col("bending_n")], "2");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn two_to_four_photos() {
    for n in 2..=4 {
        let dir = plate(&format!("few{n}"), &FIVE[..n]);
        let toml = dir.join("configuration").join("settings.toml");
        std::fs::write(&toml, "[data]\nimages = \"..\"\nextension = \"bmp\"\n").unwrap();
        let cfg = PlateConfig::load(&toml).unwrap();
        let log = Mutex::new(Vec::new());
        let r = run(&cfg, &|s| log.lock().unwrap().push(s)).unwrap();
        output::write_all(&cfg, &r).unwrap();
        let log = log.into_inner().unwrap().join("\n");
        assert!(log.contains("No growth: it is measured between photos 4 hours apart"), "{log}");
        assert!(r.growth.iter().all(|g| g.is_none()));
        assert_eq!(table(&dir, "tip_angle.csv").len(), n + 1);
        assert!(!dir.join("results/raw_data/velocity.csv").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A seedling too faint in most photos is not analysed, but told about.
#[test]
fn a_faint_seedling_is_told_about() {
    let dir = plate("faint", &FIVE);
    // The third stem dimmed, below half the contrast of the others; in the
    // first photo bright
    for k in 2..=5 {
        let f = dir.join(format!("p{k}.bmp"));
        let mut img = image::open(&f).unwrap().to_luma8();
        for (x, _, p) in img.enumerate_pixels_mut() {
            if (210..295).contains(&x) && p.0[0] > 70 {
                p.0[0] = 70 + ((p.0[0] - 70) as f64 * 0.32) as u8;
            }
        }
        img.save(&f).unwrap();
    }
    let (r, log) = analyse(&dir, "");
    assert_eq!(r.tracks.len(), 5, "{log}");
    assert_eq!(r.notes.len(), 1, "{log}");
    assert!(r.notes[0].contains("seen in 4 of 5 photos, but too faint in 3 of them"), "{log}");
    assert!(log.contains(&r.notes[0]));
    let list = std::fs::read(dir.join("results/raw_data/results.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&list).unwrap();
    assert_eq!(v["to_check"][0], r.notes[0].as_str());
    let (r, _) = analyse(&dir, "[detection]\nmin_contrast = 0.1\n");
    assert_eq!((r.tracks.len(), r.notes.len()), (6, 0));
    std::fs::remove_dir_all(&dir).unwrap();
}
