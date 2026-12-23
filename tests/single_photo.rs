//! An experiment of one photo: the final bending of made-up stems whose
//! tips are bent by known angles, in a plate that leans itself.

use hypophocus::plate::{output, run, PlateConfig};

const LEAN: [f64; 4] = [0.0, 20.0, 40.0, 60.0]; // to the right [deg]
/// The whole stems, as in a photo taken at an angle
const LEANING: f64 = 7.0;

/// Stems 12 mm upright [swaying a little: a line straight as a ruler passes
/// for a background stripe], then a bend, then 2 mm straight;
/// on an uneven background.
fn photo() -> image::GrayImage {
    let (w, h) = (1000usize, 1100usize);
    let mut noise = 7u32;
    let mut px = vec![0.0f64; w * h];
    for (i, p) in px.iter_mut().enumerate() {
        noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12345);
        *p = 60.0 + ((noise >> 16) % 7) as f64 + 4.0 * ((i % w) as f64 / 40.0).sin();
    }
    for (s, lean) in LEAN.iter().enumerate() {
        let (mut x, mut y) = (80.0 + 220.0 * s as f64, 800.0);
        for i in 0..940 {
            let t = ((i as f64 - 720.0) / 100.0).clamp(0.0, 1.0);
            let sway = 6.0 * (1.0 - t) * (i as f64 / 60.0).sin();
            let a = (LEANING + lean * t + sway).to_radians();
            x += 0.5 * a.sin();
            y -= 0.5 * a.cos();
            for dy in -6i64..=6 {
                for dx in -6i64..=6 {
                    let (c, r) = (x.round() as i64 + dx, y.round() as i64 + dy);
                    let d2 = (c as f64 - x).powi(2) + (r as f64 - y).powi(2);
                    let p = &mut px[r as usize * w + c as usize];
                    *p = p.max(60.0 + 150.0 * (-d2 / 8.0).exp());
                }
            }
        }
    }
    let px = px.iter().map(|&v| v.clamp(0.0, 255.0) as u8).collect();
    image::GrayImage::from_raw(w as u32, h as u32, px).unwrap()
}

#[test]
fn final_bending_from_one_photo() {
    let dir = std::env::temp_dir().join(format!("hypophocus-single-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    photo().save(dir.join("last.png")).unwrap();
    let mut cfg = PlateConfig::default();
    cfg.dir = dir.clone();
    cfg.data.images = dir.clone();
    cfg.data.extension = "png".into();
    cfg.data.output = dir.join("results");
    cfg.bending.positive = "right".into();
    cfg.groups.0 = vec![("low".into(), vec![1, 2]), ("high".into(), vec![3, 4])];
    assert!(cfg.growth.regr, "with the default settings, growth on");
    let r = run(&cfg, &|s| println!("{s}")).unwrap();
    let out = output::write_all(&cfg, &r).unwrap();

    let read = |f: &str| std::fs::read_to_string(out.join("raw_data").join(f)).unwrap();
    let table = read("bending_per_seedling.csv");
    let rows: Vec<Vec<&str>> = table.lines().skip(1).map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), 4, "{table}");
    for (row, lean) in rows.iter().zip(LEAN) {
        let angle: f64 = row[3].parse().unwrap();
        assert!((angle - lean).abs() < 3.0, "{row:?} should be bent by {lean}");
        assert_eq!(row[1], if lean < 30.0 { "low" } else { "high" });
    }
    let groups = read("bending_groups.csv");
    let high: Vec<&str> = groups.lines().nth(2).unwrap().split(',').collect();
    assert_eq!((high[0], high[4]), ("high", "2"));
    assert!((high[1].parse::<f64>().unwrap() - 50.0).abs() < 2.0, "{groups}");

    for f in ["overview.png", "bending.png", "curvature.png"] {
        assert!(out.join("plots").join(f).exists(), "{f}");
    }
    // Nothing over time
    for f in ["plots/fits", "plots/growth.png", "raw_data/tip_angle_relative.csv", "raw_data/fits.csv"] {
        assert!(!out.join(f).exists(), "{f}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
