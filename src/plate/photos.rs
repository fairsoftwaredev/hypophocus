//! The photos of a run, each read from disk once: kept as 16-bit grey with
//! the brightness of its vertical stripes, up to a memory limit.

use super::filters::{Gray, Stripes};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Photos are kept up to this much memory [bytes]; the rest are read again.
const KEEP: usize = 1 << 30;

struct Photo {
    w: usize,
    h: usize,
    px: Vec<u16>,
    stripes: Stripes,
}

pub struct Photos<'a> {
    files: &'a [PathBuf],
    /// Most memory for the photos kept [bytes]
    limit: usize,
    /// The photos kept, and their size [bytes]
    kept: Mutex<(Vec<Option<Arc<Photo>>>, usize)>,
}

impl<'a> Photos<'a> {
    pub fn new(files: &'a [PathBuf]) -> Self {
        Photos {
            files,
            limit: KEEP,
            kept: Mutex::new((vec![None; files.len()], 0)),
        }
    }

    /// Whether photo `f` is kept.
    pub fn has(&self, f: usize) -> bool {
        self.kept.lock().unwrap().0[f].is_some()
    }

    /// Photo `f`, plain and with its vertical stripes removed, as asked for.
    fn get(&self, f: usize, plain: bool, clean: bool) -> Result<(Option<Gray>, Option<Gray>)> {
        let had = self.kept.lock().unwrap().0[f].clone();
        if let Some(p) = had {
            return Ok((
                plain.then(|| Gray {
                    w: p.w,
                    h: p.h,
                    d: p.px.iter().map(|&v| v as f32).collect(),
                }),
                clean.then(|| p.stripes.removed(p.w, p.h, |i| p.px[i] as f32)),
            ));
        }
        let g = super::load_gray(&self.files[f])
            .with_context(|| format!("in {}", self.files[f].display()))?;
        let stripes = Stripes::of(&g, 2001, 8);
        let c = clean.then(|| stripes.removed(g.w, g.h, |i| g.d[i]));
        // Whole numbers up to 65535 [8- and 16-bit photos] fit exactly
        if g.d
            .iter()
            .all(|&v| v >= 0.0 && v <= 65535.0 && v.fract() == 0.0)
        {
            let size = 2 * g.d.len() + stripes.bytes();
            let mut k = self.kept.lock().unwrap();
            if k.0[f].is_none() && k.1 + size <= self.limit {
                k.1 += size;
                let px = g.d.iter().map(|&v| v as u16).collect();
                k.0[f] = Some(Arc::new(Photo {
                    w: g.w,
                    h: g.h,
                    px,
                    stripes,
                }));
            }
        }
        Ok((plain.then_some(g), c))
    }

    pub fn plain(&self, f: usize) -> Result<Gray> {
        Ok(self.get(f, true, false)?.0.unwrap())
    }

    pub fn destriped(&self, f: usize) -> Result<Gray> {
        Ok(self.get(f, false, true)?.1.unwrap())
    }

    pub fn both(&self, f: usize) -> Result<(Gray, Gray)> {
        let (a, b) = self.get(f, true, true)?;
        Ok((a.unwrap(), b.unwrap()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plate::filters::destripe;

    #[test]
    fn the_same_kept_or_read_again() {
        let dir = std::env::temp_dir().join(format!("hypophocus-photos-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<PathBuf> = (0..3)
            .map(|k| {
                let f = dir.join(format!("p{k}.png"));
                ::image::ImageBuffer::from_fn(70, 90, |x, y| {
                    let v = (x * 977 + y * y * 31 + k * 5000) % 65536;
                    ::image::Rgb([v as u16, (v / 2) as u16, (65535 - v) as u16])
                })
                .save(&f)
                .unwrap();
                f
            })
            .collect();
        let mut photos = Photos::new(&files);
        // Room for two of them
        photos.limit = 2 * (2 * 70 * 90 + 4 * 70 * 90_usize.div_ceil(8));
        for _ in 0..2 {
            for f in 0..3 {
                let g = crate::plate::load_gray(&files[f]).unwrap();
                let clean = destripe(&g, 2001, 8);
                let (a, b) = photos.both(f).unwrap();
                assert_eq!((&a.d, &b.d), (&g.d, &clean.d));
                assert_eq!(photos.plain(f).unwrap().d, g.d);
                assert_eq!(photos.destriped(f).unwrap().d, clean.d);
            }
            assert_eq!([0, 1, 2].map(|f| photos.has(f)), [true, true, false]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
