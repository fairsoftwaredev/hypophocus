//! Made-up photos for the tests.

/// Photo `k`: stems that grow and bend, on an uneven background.
pub fn photo(k: usize, stem: f64) -> image::GrayImage {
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
