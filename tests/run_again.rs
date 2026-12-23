//! Runs that use what the last one left in memory give exactly the results
//! of a fresh run, whatever changed in between: on small made-up photos of
//! bright bending stems.

use hypophocus::plate::cuts::{nearest, Correction, Corrections, End, CORRECTIONS};
use hypophocus::plate::{output, run, run_again, Memory, PlateConfig};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const PHOTOS: usize = 5;

/// Photo `k`: stems that grow and bend, on an uneven background.
fn photo(k: usize, stem: f64) -> image::GrayImage {
    let mut noise = 7u32;
    let mut px = vec![0.0f64; 600 * 420];
    for (i, p) in px.iter_mut().enumerate() {
        noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12345);
        *p = 60.0 + ((noise >> 16) % 7) as f64 + 4.0 * ((i % 600) as f64 / 40.0).sin();
    }
    for s in 0..6 {
        let (mut x, mut y) = (70.0 + 90.0 * s as f64, 330.0);
        let steps = 2 * (150 + 12 * k + 9 * s);
        for i in 0..steps {
            let bend = 0.12 * (k * i) as f64 / steps as f64;
            x += 0.5 * bend.sin();
            y -= 0.5 * bend.cos();
            for dy in -6i64..=6 {
                for dx in -6i64..=6 {
                    let (c, r) = (x.round() as i64 + dx, y.round() as i64 + dy);
                    let d2 = (c as f64 - x).powi(2) + (r as f64 - y).powi(2);
                    let p = &mut px[(r * 600 + c) as usize];
                    *p = p.max(60.0 + stem * (-d2 / 8.0).exp());
                }
            }
        }
    }
    let px = px.iter().map(|&v| v.clamp(0.0, 255.0) as u8).collect();
    image::GrayImage::from_raw(600, 420, px).unwrap()
}

/// Photo `k`, saved with a date of its own [uncompressed: always the same
/// size].
fn save(dir: &Path, k: usize, stem: f64, date: u64) {
    let f = dir.join(format!("p{k}.bmp"));
    photo(k, stem).save(&f).unwrap();
    let date = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + date);
    let f = std::fs::File::options().write(true).open(&f).unwrap();
    f.set_modified(date).unwrap();
}

/// Every file of the results and the configuration, with its name.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut v = Vec::new();
    for x in std::fs::read_dir(dir).unwrap() {
        let p = x.unwrap().path();
        if p.is_dir() {
            v.extend(files(&p));
        } else {
            let b = std::fs::read(&p).unwrap();
            v.push((p, b));
        }
    }
    v.sort();
    v
}

fn config_files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    files(&dir.join("configuration"))
}

struct Plate {
    dir: PathBuf,
    memory: Memory,
}

impl Plate {
    /// Runs with the memory and afresh, and compares every file. Returns
    /// how many photos' lines were taken from the last run, and the results.
    fn check(&mut self, what: &str, cfg: &PlateConfig) -> (usize, Vec<(PathBuf, Vec<u8>)>) {
        let results = cfg.result_dir();
        let log = Mutex::new(Vec::new());
        let r = run_again(cfg, &|s| log.lock().unwrap().push(s), &mut self.memory).unwrap();
        assert!(r.tracks.len() >= 5, "{what}: {} seedlings", r.tracks.len());
        output::write_all(cfg, &r).unwrap();
        let again = files(&results);
        std::fs::remove_dir_all(&results).unwrap();
        output::write_all(cfg, &run(cfg, &|_| ()).unwrap()).unwrap();
        let fresh = files(&results);
        std::fs::remove_dir_all(&results).unwrap();
        assert!(fresh.len() > 10, "{what}: {} files", fresh.len());
        assert_eq!(again.len(), fresh.len(), "{what}");
        for (a, b) in again.iter().zip(&fresh) {
            assert!(a == b, "{what}: {} differs", b.0.display());
        }
        let log = log.into_inner().unwrap();
        let known = log.iter().filter(|s| s.contains("[as in the last run]"));
        (known.count(), fresh)
    }

    fn correct(&self, corrections: Vec<Correction>) {
        let c = Corrections {
            corrections,
            ..Default::default()
        };
        c.save(&self.dir.join("configuration").join(CORRECTIONS))
            .unwrap();
    }
}

#[test]
fn the_same_results_as_a_fresh_run() {
    let dir = std::env::temp_dir().join(format!("hypophocus-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("configuration")).unwrap();
    for k in 0..PHOTOS {
        save(&dir, k, 120.0, 0);
    }
    let toml = dir.join("configuration").join("settings.toml");
    let settings = "[data]\nimages = \"..\"\nextension = \"bmp\"\n[growth]\nwindow_hours = 2.0\n";
    std::fs::write(&toml, settings).unwrap();
    let base = PlateConfig::load(&toml).unwrap();
    let mut p = Plate {
        dir: dir.clone(),
        memory: Memory::default(),
    };

    let (known, first) = p.check("first run", &base);
    assert_eq!(known, 0);
    let (known, r) = p.check("nothing changed", &base);
    assert_eq!(known, PHOTOS);
    assert!(r == first);

    // A cut point moved by hand, and taken back
    p.correct(vec![Correction {
        image: "p2".into(),
        seedling: 2,
        cut: End::Top,
        x: 163.0,
        y: 200.0,
    }]);
    let (known, r) = p.check("a correction", &base);
    assert_eq!(known, PHOTOS);
    assert!(r != first, "the correction was used");
    p.correct(vec![]);
    let (known, r) = p.check("no correction any more", &base);
    assert_eq!(known, PHOTOS);
    assert!(r == first);

    // The line pulled aside through a guide point: only in its own photo
    let lines = |files: &[(PathBuf, Vec<u8>)]| {
        let f = files.iter().find(|f| f.0.ends_with("midlines.json")).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&f.1).unwrap();
        v["seedlings"][1]["midlines"].as_array().unwrap().clone()
    };
    let line = |v: &serde_json::Value| -> Vec<[f64; 2]> { serde_json::from_value(v.clone()).unwrap() };
    let before = lines(&config_files(&dir));
    let old = line(&before[2]);
    let q = old[old.len() / 2];
    let q = [q[0] + 12.0, q[1]];
    let mut c = Corrections::default();
    c.set_guides("p2", 2, &[[q[1], q[0]]]);
    c.save(&dir.join("configuration").join(CORRECTIONS)).unwrap();
    let (known, r) = p.check("a guide point", &base);
    assert_eq!(known, PHOTOS);
    assert!(r != first, "the guide point was used");
    let after = lines(&config_files(&dir));
    for k in 0..PHOTOS {
        assert_eq!(after[k] == before[k], k != 2, "photo {k}");
    }
    assert!(nearest(&old, q, 0).unwrap().1 > 8.0);
    assert!(nearest(&line(&after[2]), q, 0).unwrap().1 < 1.1);
    let cuts = std::fs::read_to_string(dir.join("configuration").join("cuts.json")).unwrap();
    assert_eq!(cuts.matches("\"unguided\"").count(), 1);
    p.correct(vec![]);
    let (_, r) = p.check("no guide point any more", &base);
    assert!(r == first);

    // Other settings: of the detection, all lines are searched for again
    let mut c = base.clone();
    c.groups = PlateConfig::parse("[groups]\nA = [1, 2]\nB = [3, 4]\n")
        .unwrap()
        .groups;
    c.data.previews = true;
    c.plot.timelapse = true;
    assert_eq!(p.check("groups", &c).0, PHOTOS);
    let mut c = base.clone();
    c.detection.min_contrast = 0.4;
    assert_eq!(p.check("min_contrast", &c).0, 0);
    assert_eq!(p.check("min_contrast back", &base).0, 0);
    let mut c = base.clone();
    c.tracking.guided_search = false;
    assert_eq!(p.check("tracking", &c).0, PHOTOS);

    // A photo changed [same size, another date], gone, and back
    save(&dir, 3, 90.0, 60);
    let (known, r) = p.check("a photo changed", &base);
    assert_eq!(known, PHOTOS - 1);
    assert!(r != first, "the new photo was used");
    save(&dir, 3, 120.0, 0);
    let (known, r) = p.check("the photo changed back", &base);
    assert_eq!(known, PHOTOS - 1);
    assert!(r == first);
    std::fs::remove_file(dir.join("p4.bmp")).unwrap();
    assert_eq!(p.check("a photo gone", &base).0, PHOTOS - 1);
    save(&dir, 4, 120.0, 0);
    let (known, r) = p.check("the photo is back", &base);
    assert_eq!(known, PHOTOS - 1);
    assert!(r == first);

    // Room for two photos, and for none
    for limit in [2 * Memory::photo_bytes(600, 420), 0] {
        p.memory.set_limit(limit);
        let (known, r) = p.check("less memory", &base);
        assert_eq!(known, PHOTOS);
        assert!(r == first);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
