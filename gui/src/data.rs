//! What the window shows: the cut points and midlines of a run [cuts.json],
//! and the photos, loaded in the background.

use anyhow::{Context, Result};
use hypophocus::plate::cuts::Corrections;
use hypophocus::plate::filters::{percentile, Gray};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

/// A cut point [full-size pixels].
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub at: [f32; 2],
    /// "auto", "corrected", "retraced" or "carried" [over from a
    /// correction in a neighbouring photo]
    pub source: String,
    /// Where the automatic detection would have cut
    pub auto: Option<[f32; 2]>,
}

/// One seedling in one photo.
#[derive(Clone, Debug, Default)]
pub struct FrameCuts {
    pub top: Option<Cut>,
    pub bottom: Option<Cut>,
    /// The midline before cutting [x, y; base to apex]
    pub uncut: Vec<[f32; 2]>,
    /// The same before it was pulled through guide points, if it was
    pub unguided: Option<Vec<[f32; 2]>>,
    /// A suggested line [the guided search found no stem here]: its state
    /// at the last run, "open", "accepted", "fixed" or "ignored"
    pub suggestion: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SeedlingCuts {
    pub number: usize,
    /// Per photo of the folder as it is now [None: not found in it]
    pub frames: Vec<Option<FrameCuts>>,
}

/// Everything from cuts.json.
#[derive(Clone, Debug, Default)]
pub struct Cuts {
    pub seedlings: Vec<SeedlingCuts>,
    /// Photos were added, removed or renamed since the run
    pub other_photos: bool,
    /// The corrections the run used [None: a run before 0.1.10, which did
    /// not note them]
    pub used: Option<Corrections>,
}

fn xy(v: &Value) -> Option<[f32; 2]> {
    Some([v.get("x")?.as_f64()? as f32, v.get("y")?.as_f64()? as f32])
}

fn cut(v: &Value) -> Option<Cut> {
    Some(Cut {
        at: xy(v)?,
        source: v.get("source")?.as_str()?.to_string(),
        auto: v.get("auto").and_then(xy),
    })
}

impl Cuts {
    /// The cuts in `path`, each photo's found by its name: `photos` are
    /// those in the folder now [names without extension], which need not be
    /// those of the run.
    pub fn load(path: &Path, photos: &[String]) -> Result<Self> {
        let s = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let v: Value = serde_json::from_str(&s)
            .with_context(|| format!("{} is not valid JSON", path.display()))?;
        let list = v
            .get("seedlings")
            .and_then(Value::as_array)
            .context("cuts.json has no seedlings")?;
        // The photos of the run, in its order. Before 0.1.10 they were only
        // named where a seedling was found: None where none was
        let text = |v: &Value| v.as_str().map(str::to_string);
        let run: Vec<Option<String>> = match v.get("images").and_then(Value::as_array) {
            Some(a) => a.iter().map(text).collect(),
            None => {
                let frames = |s: &Value| s.get("frames").and_then(Value::as_array).cloned();
                let all: Vec<Vec<Value>> = list.iter().filter_map(frames).collect();
                (0..all.iter().map(Vec::len).max().unwrap_or(0))
                    .map(|k| all.iter().find_map(|f| text(f.get(k)?.get("image")?)))
                    .collect()
            }
        };
        // Where each photo of now was in the run
        let place: Vec<Option<usize>> = photos
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (run.iter().position(|r| r.as_ref() == Some(name)))
                    .or_else(|| (i < run.len() && run[i].is_none()).then_some(i))
            })
            .collect();
        // [not known from an older file without any seedling]
        let known = v.get("images").is_some() || !run.is_empty();
        let changed = place.iter().enumerate().any(|(i, p)| *p != Some(i));
        let other_photos = known && (changed || run.len() != photos.len());
        let used = v
            .get("corrections")
            .and_then(|c| serde_json::from_value(c.clone()).ok());
        let seedlings = list
            .iter()
            .filter_map(|s| {
                let number = s.get("seedling")?.as_u64()? as usize;
                let frames = s.get("frames")?.as_array()?;
                let frames = place
                    .iter()
                    .map(|k| {
                        let f = frames.get((*k)?)?;
                        if f.is_null() {
                            return None;
                        }
                        let line = |v: &Value| -> Option<Vec<[f32; 2]>> {
                            let xy = |p: &Value| {
                                Some([p.get(0)?.as_f64()? as f32, p.get(1)?.as_f64()? as f32])
                            };
                            Some(v.as_array()?.iter().filter_map(xy).collect())
                        };
                        Some(FrameCuts {
                            top: f.get("top").and_then(cut),
                            bottom: f.get("bottom").and_then(cut),
                            suggestion: f
                                .get("suggestion")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            uncut: f.get("uncut").and_then(line).unwrap_or_default(),
                            unguided: f.get("unguided").and_then(line),
                        })
                    })
                    .collect();
                Some(SeedlingCuts { number, frames })
            })
            .collect();
        Ok(Cuts {
            seedlings,
            other_photos,
            used,
        })
    }
}

/// A photo as 8-bit grey [contrast stretched], ready for a texture.
pub struct Photo {
    pub frame: usize,
    pub w: usize,
    pub h: usize,
    pub grey: Vec<u8>,
}

/// Grey values stretched so that 1 % of the pixels are black and 0.5 %
/// white [the photos are dark].
pub fn load_photo(path: &Path, frame: usize) -> Result<Photo> {
    let g = Gray::from_image(&hypophocus::image::Image::load(path)?);
    let sample: Vec<f32> = g.d.iter().step_by(7).copied().collect();
    let (lo, hi) = (percentile(&sample, 1.0), percentile(&sample, 99.5));
    let span = (hi - lo).max(1e-6);
    let grey =
        g.d.iter()
            .map(|&v| (((v - lo) / span).clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
    Ok(Photo {
        frame,
        w: g.w,
        h: g.h,
        grey,
    })
}

/// Loads photos on a background thread; asks are answered in any order.
pub struct Loader {
    ask: Sender<(usize, PathBuf)>,
    pub done: Receiver<std::result::Result<Photo, String>>,
    /// Frames asked for and not yet answered
    pub pending: std::collections::HashSet<usize>,
}

impl Loader {
    pub fn new(repaint: impl Fn() + Send + 'static) -> Self {
        let (ask, asks) = channel::<(usize, PathBuf)>();
        let (tell, done) = channel();
        std::thread::spawn(move || {
            while let Ok((f, p)) = asks.recv() {
                let r = load_photo(&p, f).map_err(|e| format!("{e:#}"));
                if tell.send(r).is_err() {
                    break;
                }
                repaint();
            }
        });
        Loader {
            ask,
            done,
            pending: Default::default(),
        }
    }

    pub fn request(&mut self, frame: usize, path: &Path) {
        if self.pending.insert(frame) {
            let _ = self.ask.send((frame, path.to_path_buf()));
        }
    }
}

/// Photos on the graphics card, at most `KEEP` of them [each is ~50 MB].
pub struct Textures {
    pub map: HashMap<usize, (egui::TextureHandle, [usize; 2])>,
    order: Vec<usize>,
}

const KEEP: usize = 5;

impl Textures {
    pub fn new() -> Self {
        Textures {
            map: HashMap::new(),
            order: Vec::new(),
        }
    }

    pub fn insert(&mut self, ctx: &egui::Context, p: Photo) {
        let img = egui::ColorImage::from_gray([p.w, p.h], &p.grey);
        let tex = ctx.load_texture(
            format!("photo-{}", p.frame),
            img,
            egui::TextureOptions::LINEAR,
        );
        self.map.insert(p.frame, (tex, [p.w, p.h]));
        self.order.retain(|&f| f != p.frame);
        self.order.push(p.frame);
        while self.order.len() > KEEP {
            let old = self.order.remove(0);
            self.map.remove(&old);
        }
    }

    /// Keep `frame` from being dropped next.
    pub fn touch(&mut self, frame: usize) {
        if self.map.contains_key(&frame) {
            self.order.retain(|&f| f != frame);
            self.order.push(frame);
        }
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
}
