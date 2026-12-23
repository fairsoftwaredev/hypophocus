//! The photos of a run, each read from disk once: kept as 16-bit grey with
//! the brightness of its vertical stripes, up to a memory limit. `Memory`
//! hands them, and the lines found in them, on to the next run.

use super::detect::Detection;
use super::filters::{Gray, Stripes};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Size and date of a photo file: with another one, the photo changed.
type Stamp = (u64, SystemTime);

/// None: not known, so never taken as unchanged.
fn stamp(f: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(f).ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// What a run leaves for the next one of the same experiment: the photos
/// it kept, and the lines detected in each photo [as they were before
/// tracking and corrections]. Only what still fits is used: a photo with
/// another size or date is read again, and lines found with other
/// detection settings are searched for again.
pub struct Memory {
    /// Photos are kept up to this much memory [bytes]; the rest are read
    /// from disk each time they are needed. Changes the time a run takes,
    /// never its results
    limit: usize,
    photos: HashMap<PathBuf, (Stamp, Arc<Photo>)>,
    /// With the detection settings they were found with
    lines: HashMap<PathBuf, (Stamp, String, Vec<Detection>)>,
}

impl Memory {
    /// The usual limit [bytes]: about 35 photos of 12 megapixels
    pub const LIMIT: usize = 1 << 30;

    pub fn new(limit: usize) -> Self {
        Memory {
            limit,
            photos: HashMap::new(),
            lines: HashMap::new(),
        }
    }

    /// What a photo of this size takes [bytes].
    pub fn photo_bytes(w: usize, h: usize) -> usize {
        2 * w * h + 4 * w * h.div_ceil(8)
    }

    /// What each of these photos takes [bytes]: only its size is read, not
    /// the photo. One that does not say its size counts as the largest of
    /// the others; empty if none does.
    pub fn bytes_of(files: &[PathBuf]) -> Vec<usize> {
        let v: Vec<Option<usize>> = files
            .iter()
            .map(|f| {
                let (w, h) = ::image::image_dimensions(f).ok()?;
                Some(Self::photo_bytes(w as usize, h as usize))
            })
            .collect();
        let Some(largest) = v.iter().flatten().max().copied() else {
            return Vec::new();
        };
        v.into_iter().map(|b| b.unwrap_or(largest)).collect()
    }

    /// Another limit; photos kept beyond it are dropped right away.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        let mut size = 0;
        self.photos.retain(|_, (_, p)| {
            let fits = size + p.bytes() <= limit;
            size += if fits { p.bytes() } else { 0 };
            fits
        });
    }

    /// The lines of photo `f` of `photos`, if known.
    pub(super) fn lines(&self, photos: &Photos, f: usize, settings: &str) -> Option<Vec<Detection>> {
        let (s, with, d) = self.lines.get(&photos.files[f])?;
        (Some(*s) == photos.stamps[f] && with == settings).then(|| d.clone())
    }

    pub(super) fn keep_lines(&mut self, photos: &Photos, f: usize, settings: &str, d: &[Detection]) {
        if let Some(s) = photos.stamps[f] {
            let lines = (s, settings.to_string(), d.to_vec());
            self.lines.insert(photos.files[f].clone(), lines);
        }
    }
}

impl Default for Memory {
    fn default() -> Self {
        Memory::new(Memory::LIMIT)
    }
}

struct Photo {
    w: usize,
    h: usize,
    px: Vec<u16>,
    stripes: Stripes,
}

impl Photo {
    fn bytes(&self) -> usize {
        2 * self.px.len() + self.stripes.bytes()
    }
}

pub struct Photos<'a> {
    files: &'a [PathBuf],
    /// Taken before any photo is read: one that changes during the run is
    /// read again in the next
    stamps: Vec<Option<Stamp>>,
    /// Most memory for the photos kept [bytes]
    limit: usize,
    /// The photos kept, and their size [bytes]
    kept: Mutex<(Vec<Option<Arc<Photo>>>, usize)>,
}

impl<'a> Photos<'a> {
    /// With the photos the last run left in `memory`, where they are still
    /// the same; what it left of other photos is dropped.
    pub fn new(files: &'a [PathBuf], memory: &mut Memory) -> Self {
        let stamps: Vec<Option<Stamp>> = files.iter().map(|f| stamp(f)).collect();
        memory.lines.retain(|f, _| files.contains(f));
        let mut had = std::mem::take(&mut memory.photos);
        let (mut kept, mut size) = (vec![None; files.len()], 0);
        for ((f, now), k) in files.iter().zip(&stamps).zip(&mut kept) {
            if let Some((s, p)) = had.remove(f) {
                if Some(s) == *now {
                    size += p.bytes();
                    *k = Some(p);
                }
            }
        }
        Photos {
            files,
            stamps,
            limit: memory.limit,
            kept: Mutex::new((kept, size)),
        }
    }

    /// Leave the photos kept to the next run.
    pub fn leave(self, memory: &mut Memory) {
        let (kept, _) = self.kept.into_inner().unwrap();
        for ((f, s), p) in self.files.iter().zip(self.stamps).zip(kept) {
            if let (Some(s), Some(p)) = (s, p) {
                memory.photos.insert(f.clone(), (s, p));
            }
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
            .all(|&v| (0.0..=65535.0).contains(&v) && v.fract() == 0.0)
        {
            let p = Photo {
                w: g.w,
                h: g.h,
                px: g.d.iter().map(|&v| v as u16).collect(),
                stripes,
            };
            let mut k = self.kept.lock().unwrap();
            if k.0[f].is_none() && k.1 + p.bytes() <= self.limit {
                k.1 += p.bytes();
                k.0[f] = Some(Arc::new(p));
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
        // Room for two of them
        let mut memory = Memory::new(2 * Memory::photo_bytes(70, 90));
        let one = Memory::photo_bytes(70, 90);
        assert_eq!(Memory::bytes_of(&files), [one; 3]);
        let missing = [files[0].clone(), dir.join("none.png")];
        assert_eq!(Memory::bytes_of(&missing), [one; 2]);
        assert!(Memory::bytes_of(&missing[1..]).is_empty());
        let photos = Photos::new(&files, &mut memory);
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
        // Left to the next run; with less room, only one of them
        photos.leave(&mut memory);
        let photos = Photos::new(&files, &mut memory);
        assert_eq!([0, 1, 2].map(|f| photos.has(f)), [true, true, false]);
        photos.leave(&mut memory);
        memory.set_limit(memory.limit / 2);
        let photos = Photos::new(&files, &mut memory);
        assert_eq!((0..3).filter(|&f| photos.has(f)).count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
