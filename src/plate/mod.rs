//! Hypocotyls on a whole plate, photographed over time [`hypophocus run`].
//!
//! For photos where HypoQuantyl's models do not fit [many seedlings at low
//! resolution, e.g. a camera over a square plate]: finds every hypocotyl
//! in each frame [`detect`], follows them through the frames and numbers
//! them [`track`], measures growth from the marks moving along each stem
//! [`regr`], the bending with [`crate::bending`], and fits growth and
//! bending curves per seedling and per group [`fit`].
//!
//! Run 1 analyses every seedling found and writes `overview.png` with
//! their numbers; `select`, `exclude` and `groups` then pick seedlings by
//! number for the next run. The same images and detection settings give
//! the same numbers.

pub mod cuts;
pub mod detect;
pub mod filters;
pub mod fit;
pub mod guide;
pub mod guided;
pub mod output;
mod photos;
pub mod regr;
pub mod single;
pub mod timelapse;
pub mod track;

use crate::bending::BendingParams;
use anyhow::{bail, Context, Result};
use filters::Gray;
pub use photos::Memory;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateConfig {
    pub experiment: PlateExperiment,
    pub data: PlateData,
    pub detection: PlateParams,
    pub tracking: PlateTracking,
    pub growth: PlateGrowth,
    pub bending: BendingParams,
    pub fit: PlateFit,
    pub groups: Groups,
    /// Colours of the groups in the graphs, the timelapse and the app,
    /// e.g. Col-0 = "#0072B2" [a group without one gets the next of
    /// [`crate::plot::SERIES_COLOURS`] by its place in `groups`]
    pub group_colours: std::collections::BTreeMap<String, String>,
    pub plot: PlatePlot,
    /// Folder of the settings file [set by `load`; "" : the working
    /// folder]: corrections are read from it, `cuts.json` and
    /// `midlines.json` written to it
    #[serde(skip)]
    pub dir: PathBuf,
}

/// What the experiment is called [shown in the app's list].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateExperiment {
    pub name: String,
}

/// Fitted curves [see [`fit`]].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateFit {
    /// Growth curve through each seedling's velocity along the hypocotyl
    pub velocity: bool,
    /// Bending curve through each seedling's tip angle over time
    pub tip_angle: bool,
    /// Largest fitted velocity at the apex [x vmax; 1: no limit]
    pub apex_fraction: f64,
}

impl Default for PlateFit {
    fn default() -> Self {
        PlateFit {
            velocity: true,
            tip_angle: true,
            apex_fraction: 1.0,
        }
    }
}

/// Named groups of seedling numbers [e.g. genotypes], in the order written.
#[derive(Clone, Debug, Default)]
pub struct Groups(pub Vec<(String, Vec<usize>)>);

impl Serialize for Groups {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Groups {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Groups;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("group names with lists of seedling numbers, e.g. Col-0 = [3, 4, 5]")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<Groups, A::Error> {
                let mut v = Vec::new();
                while let Some((k, n)) = a.next_entry::<String, Vec<usize>>()? {
                    v.push((k, n));
                }
                Ok(Groups(v))
            }
        }
        d.deserialize_map(V)
    }
}

impl PlateConfig {
    /// Colour of the group `name`: as set in `group_colours`, else by its
    /// place among the groups.
    pub fn group_colour(&self, name: &str) -> [u8; 3] {
        self.group_colours
            .get(name)
            .and_then(|s| crate::plot::parse_hex(s))
            .unwrap_or_else(|| {
                let i = self.groups.0.iter().position(|(k, _)| k == name);
                crate::plot::default_colour(i.unwrap_or(0))
            })
    }
}

impl Groups {
    /// The group of seedling `n`, if any.
    pub fn of(&self, n: usize) -> Option<&str> {
        self.0
            .iter()
            .find(|(_, v)| v.contains(&n))
            .map(|(k, _)| k.as_str())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateData {
    /// Folder with the frames [one photo per time point, in the order of
    /// their names, numbers by value]
    pub images: PathBuf,
    /// Extension of the frames [any letter case]
    pub extension: String,
    /// Where results go
    pub output: PathBuf,
    /// Hours between frames
    pub hours_per_frame: f64,
    /// Seedling numbers to analyse [empty: every one found]
    pub select: Vec<usize>,
    /// Seedling numbers to leave out
    pub exclude: Vec<usize>,
    /// Also write a preview image of every frame
    pub previews: bool,
}

impl Default for PlateData {
    fn default() -> Self {
        PlateData {
            images: PathBuf::from(".."),
            extension: "tif".into(),
            output: PathBuf::from("../results"),
            hours_per_frame: 1.0,
            select: Vec::new(),
            exclude: Vec::new(),
            previews: false,
        }
    }
}

/// Detection settings [the cut-offs].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateParams {
    /// Image scale [pixels per mm]
    pub pix_per_mm: f64,
    /// Ridge strength a hypocotyl needs somewhere along it, and everywhere
    /// along it [percentiles of the whole image]
    pub ridge_percentile: f64,
    pub ridge_low_percentile: f64,
    /// Least contrast against the background [x the median of all
    /// candidates in the frame]
    pub min_contrast: f64,
    /// Widest stem [x the median width]; wider ones are blurred ghosts
    pub max_width: f64,
    /// Margin along the plate edges where lines are ignored [fraction of
    /// the image width]
    pub border: f64,
    /// Shortest hypocotyl [mm]
    pub min_length_mm: f64,
    /// Follow faint bent tops past the apex
    pub extend_apex: bool,
    /// Contrast the line past the apex needs to be followed [noise units]
    pub extend_threshold: f64,
    /// End each midline where the hypocotyl meets the root [seed coat or
    /// where the line gets thinner]
    pub cut_root: bool,
    /// Start each midline below the cotyledons
    pub cut_cotyledons: bool,
    /// Carry each cut correction over to the neighbouring photos of its
    /// seedling, until the automatic cut comes within 1 mm of it again
    pub carry_corrections: bool,
}

impl Default for PlateParams {
    fn default() -> Self {
        PlateParams {
            pix_per_mm: 30.0,
            ridge_percentile: 97.0,
            ridge_low_percentile: 93.0,
            min_contrast: 0.5,
            max_width: 1.6,
            border: 0.03,
            min_length_mm: 2.0,
            extend_apex: false,
            extend_threshold: 0.7,
            cut_root: true,
            cut_cotyledons: true,
            carry_corrections: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateTracking {
    /// Largest distance between a seedling's midlines in two frames
    /// [pixels, median over the midline]
    pub max_shift_px: f64,
    /// Fraction of the frames a seedling must be found in
    pub min_frames: f64,
    /// Look for a seedling again in the photos where it was not found, or
    /// found only in part, along its line in the neighbouring photo [see
    /// guided.rs]
    pub guided_search: bool,
}

impl Default for PlateTracking {
    fn default() -> Self {
        PlateTracking {
            max_shift_px: 20.0,
            min_frames: 0.5,
            guided_search: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateGrowth {
    /// Measure velocity and REGR along the hypocotyl
    pub regr: bool,
    /// Time between the frames compared [hours]
    pub window_hours: f64,
    /// How far down from the apex [mm]
    pub max_mm: f64,
}

impl Default for PlateGrowth {
    fn default() -> Self {
        PlateGrowth {
            regr: true,
            window_hours: 4.0,
            max_mm: 12.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatePlot {
    /// Colour range of the REGR map [% / h]
    pub regr_range: [f64; 2],
    /// Range of the tip angle charts [degrees; [0, 0]: from the values]
    pub tip_angle_range: [f64; 2],
    /// Colour range of the curvature map and timelapses [degrees / mm]
    pub curvature_range: [f64; 2],
    /// Write timelapse/plain/: an animated GIF per seedling and per group
    pub timelapse: bool,
    /// Also write timelapse/midline/: the same with the analysed midline
    /// and the cut points
    pub timelapse_midlines: bool,
    /// Also write timelapse/curvature/: the same with the midline in the
    /// colours of the curvature [needs `bending.curvature`]
    pub timelapse_curvature: bool,
    /// Width of that line [mm]
    pub timelapse_curvature_mm: f64,
    /// Write the seedling number, hour and group name on the timelapse
    pub timelapse_labels: bool,
}

impl Default for PlatePlot {
    fn default() -> Self {
        PlatePlot {
            regr_range: [0.0, 0.6],
            tip_angle_range: [0.0, 0.0],
            curvature_range: [-60.0, 60.0],
            timelapse: false,
            timelapse_midlines: false,
            timelapse_curvature: false,
            timelapse_curvature_mm: 0.2,
            timelapse_labels: true,
        }
    }
}

/// How long an analysis took, e.g. "1 min 34 s", for its last message.
pub fn duration(d: std::time::Duration) -> String {
    let s = d.as_secs_f64();
    if s < 59.95 {
        return format!("{s:.1} s");
    }
    let s = s.round() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h} h {m} min {s} s")
    } else {
        format!("{m} min {s} s")
    }
}

/// The settings file `hypophocus init` writes.
pub const TEMPLATE: &str = include_str!("../../settings.example.toml");

impl PlateConfig {
    /// Read a settings file. Relative paths in it are relative to the file.
    pub fn load(path: &Path) -> Result<Self> {
        let txt = std::fs::read_to_string(path)
            .with_context(|| format!("could not read the settings file {}", path.display()))?;
        let mut cfg = Self::parse(&txt).with_context(|| format!("in {}", path.display()))?;
        let base = path.parent().unwrap_or(Path::new("."));
        cfg.dir = base.to_path_buf();
        for p in [&mut cfg.data.images, &mut cfg.data.output] {
            if !p.as_os_str().is_empty() && p.is_relative() {
                *p = base.join(&*p);
            }
        }
        Ok(cfg)
    }

    /// Folder the results go to [`data.output`].
    pub fn result_dir(&self) -> PathBuf {
        self.data.output.clone()
    }

    /// Folder of the settings file: corrections [`cut_corrections.json`],
    /// `cuts.json` and `midlines.json`.
    pub fn config_dir(&self) -> PathBuf {
        if self.dir.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            self.dir.clone()
        }
    }

    pub fn parse(txt: &str) -> Result<Self> {
        let user: toml::Table = txt.parse().context("not a valid settings file")?;
        let known = toml::Table::try_from(PlateConfig::default())?;
        let mut bad = Vec::new();
        // Group names are the user's own
        let mut chk = user.clone();
        chk.remove("groups");
        chk.remove("group_colours");
        unknown_keys(&chk, &known, "", &mut bad);
        if !bad.is_empty() {
            bail!(
                "unknown setting(s): {} [see settings.example.toml for the names]",
                bad.join(", ")
            );
        }
        let cfg: PlateConfig = user
            .try_into()
            .context("a setting has the wrong kind of value")?;
        cfg.bending.check()?;
        let d = &cfg.detection;
        if !(d.pix_per_mm > 0.0) || !(cfg.data.hours_per_frame > 0.0) {
            bail!("detection.pix_per_mm and data.hours_per_frame must be more than 0");
        }
        if !(0.0..=100.0).contains(&d.ridge_percentile)
            || !(0.0..=100.0).contains(&d.ridge_low_percentile)
            || d.ridge_low_percentile > d.ridge_percentile
        {
            bail!("detection: ridge_low_percentile <= ridge_percentile, both 0 to 100");
        }
        if !(cfg.tracking.min_frames >= 0.0 && cfg.tracking.min_frames <= 1.0) {
            bail!("tracking.min_frames is a fraction of the frames [0 to 1]");
        }
        if !(cfg.fit.apex_fraction >= 0.0 && cfg.fit.apex_fraction <= 1.0) {
            bail!("fit.apex_fraction is a fraction of vmax [0 to 1; 1: no limit]");
        }
        let w = cfg.plot.timelapse_curvature_mm;
        if !(w > 0.0 && w.is_finite()) {
            bail!("plot.timelapse_curvature_mm must be more than 0");
        }
        let mut seen = std::collections::HashMap::new();
        for (name, v) in &cfg.groups.0 {
            if name.trim().is_empty() || v.is_empty() {
                bail!("groups: each group needs a name and at least one seedling number");
            }
            for &n in v {
                if let Some(other) = seen.insert(n, name) {
                    bail!("groups: seedling {n} is in both '{other}' and '{name}'");
                }
                if cfg.data.exclude.contains(&n) {
                    bail!("groups: seedling {n} of '{name}' is also in data.exclude");
                }
            }
        }
        for (k, (name, _)) in cfg.groups.0.iter().enumerate() {
            for (other, _) in &cfg.groups.0[..k] {
                if same_files(name, other) {
                    bail!("groups: the result files of '{other}' and '{name}' would have the same names: rename one of them");
                }
            }
        }
        for (name, c) in &cfg.group_colours {
            if !cfg.groups.0.iter().any(|(k, _)| k == name) {
                bail!("group_colours: there is no group '{name}' in [groups]");
            }
            if crate::plot::parse_hex(c).is_none() {
                bail!("group_colours: '{c}' of '{name}' is no colour [write it like \"#0072B2\"]");
            }
        }
        Ok(cfg)
    }
}

/// Whether results of two groups would go into the same files: names that
/// differ only in capitals [the same file on a Mac and on Windows] or in
/// characters replaced by `_`, or one is the other's `_sem`.
pub fn same_files(a: &str, b: &str) -> bool {
    let (a, b) = (output::clean(a).to_lowercase(), output::clean(b).to_lowercase());
    a == b || a == format!("{b}_sem") || b == format!("{a}_sem")
}

/// Order of two photo names: text by letter, numbers in it by value, so
/// that img_2 comes before img_10.
fn name_order(a: &str, b: &str) -> std::cmp::Ordering {
    // The number a text starts with, without leading zeros, and the rest
    fn number(s: &str) -> Option<(&str, &str)> {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        (n > 0).then(|| (s[..n].trim_start_matches('0'), &s[n..]))
    }
    let (mut x, mut y) = (a, b);
    loop {
        let order = match (number(x), number(y)) {
            (Some((m, x1)), Some((n, y1))) => {
                (x, y) = (x1, y1);
                m.len().cmp(&n.len()).then(m.cmp(n))
            }
            _ => {
                let (mut cx, mut cy) = (x.chars(), y.chars());
                let (c, d) = (cx.next(), cy.next());
                (x, y) = (cx.as_str(), cy.as_str());
                if c.is_none() && d.is_none() {
                    // The same but for leading zeros
                    return a.cmp(b);
                }
                c.cmp(&d)
            }
        };
        if order.is_ne() {
            return order;
        }
    }
}

/// Frames in the folder, in the order of their names [name_order]. Hidden
/// files [a Mac puts `._photo.tif` beside photo.tif on USB sticks and
/// network drives] are no photos.
pub fn list_frames(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("could not open the image folder {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let hidden = |n: &std::ffi::OsStr| n.to_string_lossy().starts_with('.');
            p.is_file()
                && !p.file_name().is_some_and(hidden)
                && p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case(ext.trim_start_matches('.')))
        })
        .collect();
    let name = |p: &PathBuf| p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    v.sort_by(|a, b| name_order(&name(a), &name(b)).then(a.cmp(b)));
    if v.is_empty() {
        bail!("no .{ext} frames in {}", dir.display());
    }
    Ok(v)
}

fn load_gray(p: &Path) -> Result<Gray> {
    Ok(Gray::from_image(&crate::image::Image::load(p)?))
}

/// A seedling whose line is shorter than this fraction of the plate's
/// typical seedling [median length] is a fragment
const FRAGMENT: f64 = 0.5;

/// How a seedling is used.
#[derive(Clone, Debug, PartialEq)]
pub enum Use {
    /// In the analysis and the averages
    Used,
    /// Growth [velocity, REGR] left out automatically [the reason]; tip
    /// angle and curvature still analysed
    Flagged(String),
    /// Left out of everything automatically [the reason; e.g. a fragment]
    Dropped(String),
    /// Left out by `select` / `exclude`
    NotSelected,
}

impl Use {
    /// In the velocity and REGR analysis
    pub fn growth(&self) -> bool {
        *self == Use::Used
    }

    /// In the tip angle and curvature analysis [the growth flags do not
    /// concern it]
    pub fn bending(&self) -> bool {
        matches!(self, Use::Used | Use::Flagged(_))
    }
}

/// Everything `hypophocus run` found.
pub struct PlateResult {
    pub frames: Vec<PathBuf>,
    pub tracks: Vec<track::Track>,
    pub uses: Vec<Use>,
    pub distances_px: Vec<f64>,
    pub window: usize,
    pub growth: Vec<Option<regr::SeedlingGrowth>>,
    pub bending: Option<crate::bending::Bending>,
    /// Detections per frame [kept and rejected]
    pub counts: Vec<(usize, usize)>,
    /// 8-bit previews at half size [frame index, width, height, pixels]
    pub previews: Vec<(usize, usize, usize, Vec<u8>)>,
    pub fits: Fits,
    /// Each seedling's midline per frame before it was cut [apex first,
    /// row, col; None where not found]
    pub uncut: Vec<Vec<Option<Vec<[f64; 2]>>>>,
    /// The same before it was pulled through guide points, by track and
    /// frame [only those that were]
    pub unguided: std::collections::HashMap<(usize, usize), Vec<[f64; 2]>>,
    /// Each seedling's part of every frame, for the timelapse [None: not
    /// made]
    pub clips: Vec<Option<Clip>>,
    /// Suggested lines left out of the analysis [open or ignored, see
    /// guided.rs], in seedling and frame order
    pub suggestions: Vec<Suggested>,
    /// What the user should look at: seedlings that may be missing, tip
    /// angles that jump
    pub notes: Vec<String>,
    /// The corrections by hand it was made with
    pub corrections: cuts::Corrections,
}

/// A suggested line left out of the analysis: not decided yet, or ignored.
#[derive(Clone, Debug)]
pub struct Suggested {
    /// Index into `PlateResult::tracks`
    pub track: usize,
    pub frame: usize,
    /// The line as cut [its `suggestion` says whether open or ignored]
    pub line: detect::Detection,
    /// The line before cutting [apex first, row, col]
    pub uncut: Vec<[f64; 2]>,
}

/// A seedling's part of every frame, scaled down: the area its midlines
/// cover in all frames, with a margin.
pub struct Clip {
    /// Top left corner [row, col, full-size pixels]
    pub y0: f64,
    pub x0: f64,
    /// Clip pixels per full-size pixel
    pub scale: f64,
    pub w: usize,
    pub h: usize,
    /// Grey pixels per frame [row by row]
    pub frames: Vec<Vec<u8>>,
}

/// Highest timelapse clip [pixels].
const CLIP_HEIGHT: f64 = 360.0;

impl Clip {
    /// The clip of seedling midlines `lines` [row, col; every frame]:
    /// empty pixels yet. None when no midline was found.
    fn around(lines: &[Option<Vec<[f64; 2]>>], ppm: f64, nf: usize) -> Option<Clip> {
        let pts = lines.iter().flatten().flatten();
        let (mut r0, mut r1, mut c0, mut c1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in pts {
            r0 = r0.min(p[0]);
            r1 = r1.max(p[0]);
            c0 = c0.min(p[1]);
            c1 = c1.max(p[1]);
        }
        if r0 > r1 {
            return None;
        }
        // Room for the cotyledons and the hook
        let m = 1.5 * ppm;
        let (mut r0, r1, mut c0, mut c1) = (r0 - m, r1 + m, c0 - m, c1 + m);
        r0 -= 0.5 * ppm;
        // Not narrower than a third of the height
        let (hh, ww) = (r1 - r0, c1 - c0);
        if ww < hh / 3.0 {
            let mid = 0.5 * (c0 + c1);
            c0 = mid - hh / 6.0;
            c1 = mid + hh / 6.0;
        }
        let scale = (CLIP_HEIGHT / (r1 - r0)).min(1.0);
        let (w, h) = (
            ((c1 - c0) * scale).round().max(1.0) as usize,
            ((r1 - r0) * scale).round().max(1.0) as usize,
        );
        Some(Clip {
            y0: r0,
            x0: c0,
            scale,
            w,
            h,
            frames: vec![Vec::new(); nf],
        })
    }

    /// This clip's pixels of frame `g` [grey from `lo` to `hi`; black
    /// outside the frame]: each the mean of the pixels it covers.
    fn cut(&self, g: &Gray, lo: f32, hi: f32) -> Vec<u8> {
        let mut px = vec![0u8; self.w * self.h];
        let span = |o: usize, start: f64| {
            let a = (start + o as f64 / self.scale).floor() as i64;
            let b = ((start + (o + 1) as f64 / self.scale).floor() as i64).max(a + 1);
            (a, b)
        };
        for oy in 0..self.h {
            let (ya, yb) = span(oy, self.y0);
            for ox in 0..self.w {
                let (xa, xb) = span(ox, self.x0);
                let (mut sum, mut n) = (0.0f64, 0usize);
                for y in ya.max(0)..yb.min(g.h as i64) {
                    for x in xa.max(0)..xb.min(g.w as i64) {
                        sum += g.at(y as usize, x as usize) as f64;
                        n += 1;
                    }
                }
                if n > 0 {
                    let v = (sum / n as f64) as f32;
                    px[oy * self.w + ox] =
                        (((v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
        px
    }
}

/// Fitted curves.
#[derive(Default)]
pub struct Fits {
    /// Per seedling [None: not analysed, too few points or switched off]
    pub growth: Vec<Option<fit::Fit>>,
    pub bending: Vec<Option<fit::Fit>>,
    pub groups: Vec<GroupFit>,
}

/// A group's fits, through the mean curve of its seedlings.
pub struct GroupFit {
    pub name: String,
    /// Seedlings [indexes into the tracks]
    pub members: Vec<usize>,
    pub growth: Option<fit::Fit>,
    pub bending: Option<fit::Fit>,
}

/// Velocity [mm / h] of seedling `i` along `dist_mm`, if measured.
fn velocity_of(growth: &[Option<regr::SeedlingGrowth>], i: usize) -> Option<&[f64]> {
    growth[i].as_ref()?.velocity.as_deref()
}

fn fit_all(
    cfg: &PlateConfig,
    tracks: &[track::Track],
    uses: &[Use],
    growth: &[Option<regr::SeedlingGrowth>],
    bending: Option<&crate::bending::Bending>,
    s: &[f64],
    nf: usize,
) -> Fits {
    let ppm = cfg.detection.pix_per_mm;
    let dist: Vec<f64> = s.iter().map(|d| d / ppm).collect();
    let hours: Vec<f64> = (0..nf)
        .map(|f| f as f64 * cfg.data.hours_per_frame)
        .collect();
    let af = cfg.fit.apex_fraction;
    let angle_of = |i: usize| -> Option<&[f64]> {
        let b = bending?;
        b.tip_angle.as_ref()?;
        Some(&b.seedlings[i].tip_angle[..])
    };
    let n = tracks.len();
    let per: Vec<(Option<fit::Fit>, Option<fit::Fit>)> = (0..n)
        .into_par_iter()
        .map(|i| {
            if !uses[i].bending() {
                return (None, None);
            }
            let g = (cfg.fit.velocity && uses[i].growth())
                .then(|| velocity_of(growth, i).and_then(|v| fit::fit_growth(&dist, v, af)))
                .flatten();
            let b = cfg
                .fit
                .tip_angle
                .then(|| angle_of(i).and_then(|a| fit::fit_bending(&hours, a)))
                .flatten();
            (g, b)
        })
        .collect();
    let (gfit, bfit): (Vec<_>, Vec<_>) = per.into_iter().unzip();
    let vel: Vec<Option<&[f64]>> = (0..n).map(|i| velocity_of(growth, i)).collect();
    let ang: Vec<Option<&[f64]>> = (0..n).map(angle_of).collect();
    let groups = cfg
        .groups
        .0
        .par_iter()
        .map(|(name, nums)| {
            let members: Vec<usize> = nums
                .iter()
                .filter_map(|&k| tracks.iter().position(|t| t.number == k))
                .collect();
            // The group's mean curve [its seedlings share the distances and
            // times, so this fit equals the one through all their points;
            // R2 then says how well the curve fits the mean]
            let pool = |get: &[Option<&[f64]>], x: &[f64]| {
                let rows: Vec<&[f64]> = members.iter().filter_map(|&i| get[i]).collect();
                if rows.is_empty() {
                    return (Vec::new(), Vec::new());
                }
                (x.to_vec(), regr::mean_sem(&rows).0)
            };
            let growth = cfg
                .fit
                .velocity
                .then(|| {
                    let (x, y) = pool(&vel, &dist);
                    fit::fit_growth(&x, &y, af)
                })
                .flatten();
            let bending = cfg
                .fit
                .tip_angle
                .then(|| {
                    let (x, y) = pool(&ang, &hours);
                    fit::fit_bending(&x, &y)
                })
                .flatten();
            GroupFit {
                name: name.clone(),
                members,
                growth,
                bending,
            }
        })
        .collect();
    Fits {
        growth: gfit,
        bending: bfit,
        groups,
    }
}

/// 8-bit image at half size, stretched from the 1st to the 99.8th
/// percentile.
fn preview(g: &Gray) -> (usize, usize, Vec<u8>) {
    let lo = filters::percentile(&g.d, 1.0);
    let hi = filters::percentile(&g.d, 99.8);
    let (w, h) = (g.w / 2, g.h / 2);
    let mut px = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let v = 0.25
                * (g.at(2 * y, 2 * x)
                    + g.at(2 * y + 1, 2 * x)
                    + g.at(2 * y, 2 * x + 1)
                    + g.at(2 * y + 1, 2 * x + 1));
            px[y * w + x] =
                (((v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    (w, h, px)
}

/// Run the whole analysis.
pub fn run(cfg: &PlateConfig, log: &(dyn Fn(String) + Sync)) -> Result<PlateResult> {
    run_again(cfg, log, &mut Memory::default())
}

/// `run` with what the last run left in `memory` [photos and lines that
/// did not change since are not read and searched again]: the same results,
/// sooner. Leaves its own there for the next.
pub fn run_again(
    cfg: &PlateConfig,
    log: &(dyn Fn(String) + Sync),
    memory: &mut Memory,
) -> Result<PlateResult> {
    let frames = list_frames(&cfg.data.images, &cfg.data.extension)?;
    let nf = frames.len();
    log(format!("{nf} frames in {}", cfg.data.images.display()));
    let mut notes: Vec<String> = Vec::new();
    let named = |f: usize| cuts::image_name(&frames[f].to_string_lossy());
    if let Some(f) = (1..nf).find(|&f| frames[f] < frames[f - 1]) {
        log(format!(
            "  in the order of the numbers in their names: {} before {}",
            named(f - 1),
            named(f)
        ));
    }
    let p = &cfg.detection;

    // 1. Detection, a few frames at a time [memory]
    let batch = rayon::current_num_threads().clamp(1, 4);
    let photos = photos::Photos::new(&frames, memory);
    let settings = serde_json::to_string(p)?;
    let mut dets: Vec<Vec<detect::Detection>> = Vec::with_capacity(nf);
    let all: Vec<usize> = (0..nf).collect();
    for chunk in all.chunks(batch) {
        let part: Vec<Result<(Vec<detect::Detection>, bool)>> = chunk
            .par_iter()
            .map(|&f| {
                if let Some(d) = memory.lines(&photos, f, &settings) {
                    return Ok((d, true));
                }
                let (g0, g) = photos.both(f)?;
                Ok((detect::detect_clean(&g0, g, p), false))
            })
            .collect();
        for (r, &f) in part.into_iter().zip(chunk) {
            let (d, known) = r?;
            log(format!(
                "  {}: {} lines, {} kept{}",
                frames[f].file_name().unwrap_or_default().to_string_lossy(),
                d.len(),
                d.iter().filter(|x| x.reject.is_empty()).count(),
                if known { " [as in the last run]" } else { "" }
            ));
            if !known {
                memory.keep_lines(&photos, f, &settings, &d);
            }
            dets.push(d);
        }
    }
    let counts: Vec<(usize, usize)> = dets
        .iter()
        .map(|d| (d.len(), d.iter().filter(|x| x.reject.is_empty()).count()))
        .collect();

    // Contrast level of each photo [median contrast of its kept lines]
    let frame_c: Vec<f64> = dets
        .iter()
        .map(|d| {
            let c: Vec<f64> = d
                .iter()
                .filter(|x| x.reject.is_empty())
                .map(|x| x.c)
                .collect();
            filters::nanmedian(&c)
        })
        .collect();

    // 2. Tracking and numbers
    let (max_shift, min_frames) = (cfg.tracking.max_shift_px, cfg.tracking.min_frames);
    let mut tracks = track::track(dets.clone(), max_shift, min_frames);
    // Lines like seedlings that were not kept
    for t in track::left_out(&dets, &tracks, max_shift, min_frames) {
        let lines: Vec<&detect::Detection> = t.frames.iter().flatten().collect();
        let why = |w: &str| lines.iter().filter(|d| d.reject.contains(w)).count();
        let (faint, flat) = (why("contrast"), why("horizontal"));
        let mut reasons = Vec::new();
        if faint > 0 {
            reasons.push(format!("too faint in {faint} of them [detection.min_contrast]"));
        }
        if flat > 0 {
            reasons.push(format!("wider than tall in {flat} of them"));
        }
        let [y, x] = t.apex();
        notes.push(format!(
            "Maybe a seedling that is missing: a line with its top at x {x:.0}, y {y:.0}, seen in {} of {nf} photos, but {}",
            lines.len(),
            reasons.join(" and ")
        ));
    }
    drop(dets);
    // Gaps: the seedling looked for again along its line in the
    // neighbouring photo
    if cfg.tracking.guided_search {
        let gaps: usize = tracks.iter().map(|t| t.frames.len() - t.found()).sum();
        if gaps > 0 {
            let load = |f: usize| photos.destriped(f);
            let filled = guided::fill(&mut tracks, &load, &frame_c, p, cfg.tracking.max_shift_px)?;
            log(format!(
                "guided search: {} of {gaps} gap(s) filled",
                filled.len()
            ));
            for (i, f) in &filled {
                log(format!(
                    "  seedling {} in {}",
                    tracks[*i].number,
                    frames[*f].file_name().unwrap_or_default().to_string_lossy()
                ));
            }
        }
        // Lines found only in part: completed the same way
        let load = |f: usize| photos.destriped(f);
        let done = guided::complete(&mut tracks, &load, &frame_c, p, cfg.tracking.max_shift_px)?;
        if !done.is_empty() {
            log(format!(
                "guided search: {} line(s) found only in part completed",
                done.len()
            ));
            for (i, f) in &done {
                log(format!(
                    "  seedling {} in {}",
                    tracks[*i].number,
                    frames[*f].file_name().unwrap_or_default().to_string_lossy()
                ));
            }
        }
    }
    // Cuts, automatic and corrected by hand [cuts::CORRECTIONS]
    let cfile = cfg.config_dir().join(cuts::CORRECTIONS);
    let corr = cuts::Corrections::load(&cfile)?.unwrap_or_default();
    let names: Vec<String> = frames
        .iter()
        .map(|f| cuts::image_name(&f.to_string_lossy()))
        .collect();
    if !corr.corrections.is_empty() {
        log(format!(
            "{} cut corrections from {}",
            corr.corrections.len(),
            cfile.display()
        ));
        for c in &corr.corrections {
            if !names.contains(&c.image) {
                log(format!(
                    "  warning: correction for image {} ignored: no such image",
                    c.image
                ));
            } else if c.seedling == 0 || c.seedling > tracks.len() {
                log(format!(
                    "  warning: correction for seedling {} in {} ignored: no such seedling",
                    c.seedling, c.image
                ));
            }
        }
    }
    for (k, c) in corr.guides.iter().enumerate() {
        // Once per seedling and photo
        if corr.guides[..k]
            .iter()
            .any(|o| o.image == c.image && o.seedling == c.seedling)
        {
            continue;
        }
        if !names.contains(&c.image) {
            log(format!(
                "  warning: guide points for image {} ignored: no such image",
                c.image
            ));
        } else if c.seedling == 0 || c.seedling > tracks.len() {
            log(format!(
                "  warning: guide points for seedling {} in {} ignored: no such seedling",
                c.seedling, c.image
            ));
        }
    }
    // The corrections as seedling number, frame, end, point [row, col]
    let own: Vec<(usize, usize, cuts::End, [f64; 2])> = corr
        .corrections
        .iter()
        .filter_map(|c| {
            let f = names.iter().position(|n| *n == c.image)?;
            (c.seedling >= 1 && c.seedling <= tracks.len()).then_some((
                c.seedling,
                f,
                c.cut,
                [c.y, c.x],
            ))
        })
        .collect();
    // Gaps the guided search left: suggested lines, counted once accepted
    // or corrected by hand [decisions in cut_corrections.json]
    if cfg.tracking.guided_search {
        let load = |f: usize| photos.destriped(f);
        let placed = guided::suggest(&mut tracks, &load, p, cfg.tracking.max_shift_px)?;
        let mut open = Vec::new();
        let (mut accepted, mut fixed, mut ignored, mut left_out) = (0, 0, 0, 0);
        for &(i, f) in &placed {
            let number = tracks[i].number;
            // Nothing to check for a seedling left out by select / exclude
            let skip = (!cfg.data.select.is_empty() && !cfg.data.select.contains(&number))
                || cfg.data.exclude.contains(&number);
            let state = match corr.decision(&names[f], number) {
                Some(cuts::Decision::Accept) => guided::State::Accepted,
                Some(cuts::Decision::Ignore) => guided::State::Ignored,
                None if corr.corrected(&names[f], number) => guided::State::Fixed,
                None => guided::State::Open,
            };
            match state {
                _ if skip => left_out += 1,
                guided::State::Accepted => accepted += 1,
                guided::State::Fixed => fixed += 1,
                guided::State::Ignored => ignored += 1,
                guided::State::Open => open.push(format!("seedling {number} in {}", names[f])),
            }
            if let Some(d) = tracks[i].frames[f].as_mut() {
                d.suggestion = Some(state);
            }
        }
        if !placed.is_empty() {
            log(format!(
                "{} suggested line(s) where the guided search found no stem: {accepted} accepted, {fixed} corrected, {ignored} ignored, {left_out} of seedlings left out, {} to check [left out until then]",
                placed.len(),
                open.len()
            ));
            for o in &open {
                log(format!("  {o}"));
            }
        }
    }
    // Destriped frames, for re-tracing [loaded when first needed]: only the
    // last one of those `photos` has at hand, all of the others, which it
    // would read from disk each time
    let used: std::cell::RefCell<std::collections::HashMap<usize, std::rc::Rc<Gray>>> =
        Default::default();
    let destriped = |f: usize| -> Result<std::rc::Rc<Gray>> {
        if let Some(g) = used.borrow().get(&f) {
            return Ok(g.clone());
        }
        let g = std::rc::Rc::new(photos.destriped(f)?);
        let mut used = used.borrow_mut();
        used.retain(|&k, _| !photos.has(k));
        used.insert(f, g.clone());
        Ok(g)
    };
    // Carried over to the neighbouring photos, until the automatic cut
    // comes within 1 mm again. The midlines re-traced for them, by
    // seedling, frame, end and the line's new end
    let key = |p: [f64; 2]| ((p[0] * 16.0).round() as i64, (p[1] * 16.0).round() as i64);
    let retraced_for_carry: std::cell::RefCell<
        std::collections::HashMap<(usize, usize, cuts::End, (i64, i64)), detect::Detection>,
    > = Default::default();
    let carried = if p.carry_corrections && !own.is_empty() {
        let mut probe = tracks.clone();
        let none = |_: usize, _: usize, _: cuts::End| None;
        track::cut_at_junctions(&mut probe, p.pix_per_mm, p.cut_root, &none, &mut Vec::new());
        track::cut_at_cotyledons(
            &mut probe,
            p.pix_per_mm,
            p.cut_cotyledons,
            &none,
            &mut Vec::new(),
        );
        let auto = |n: usize, f: usize, end: cuts::End| {
            probe[n - 1].frames[f]
                .as_ref()
                .and_then(|d| match end {
                    cuts::End::Top => d.top_cut,
                    cuts::End::Bottom => d.bottom_cut,
                })
                .map(|c| c.at)
        };
        let paths: Vec<Vec<Option<&[[f64; 2]]>>> = tracks
            .iter()
            .map(|t| {
                t.frames
                    .iter()
                    .map(|d| d.as_ref().map(|d| d.path.as_slice()))
                    .collect()
            })
            .collect();
        // A point off the line is carried only where the re-traced piece
        // would run along a stem
        let off_line = |n: usize, f: usize, end: cuts::End, q: [f64; 2]| {
            let mut d = tracks[n - 1].frames[f].clone()?;
            let g = destriped(f).ok()?;
            let at = cuts::retrace_supported(&g, &mut d, q, end, cuts::MIN_SUPPORT)?;
            let new_end = match end {
                cuts::End::Top => d.path.first(),
                cuts::End::Bottom => d.path.last(),
            }
            .copied()?;
            if tracks[n - 1].frames[f].as_ref().map(|o| &o.path) == Some(&d.path) {
                return Some((at, None));
            }
            let line = d.path.clone();
            retraced_for_carry
                .borrow_mut()
                .insert((n, f, end, key(new_end)), d);
            Some((at, Some(line)))
        };
        cuts::carry(&paths, &own, &auto, &off_line, p.pix_per_mm)
    } else {
        Default::default()
    };
    if !carried.is_empty() {
        log(format!(
            "{} cut point(s) carried over to neighbouring photos",
            carried.len()
        ));
    }
    // Corrections off the detected line [1 mm or more]: re-trace the line to
    // them first, so the cut lands on them. Carried points take the line
    // re-traced for them while carrying
    let mut retraced = Vec::new();
    let mut retraced_for_carry = retraced_for_carry.into_inner();
    for (&(number, f, end), c) in &carried {
        let Some(via) = c.via else { continue };
        let Some(new) = retraced_for_carry.remove(&(number, f, end, key(via))) else {
            continue;
        };
        if let Some(Some(d)) = tracks
            .get_mut(number.wrapping_sub(1))
            .map(|t| t.frames[f].as_mut())
        {
            *d = new;
            retraced.push((number, f, end));
        }
    }
    drop(retraced_for_carry);
    // The midlines of the other seedlings in a photo that count
    let others = |tracks: &[track::Track], number: usize, f: usize| -> Vec<Vec<[f64; 2]>> {
        tracks
            .iter()
            .filter(|t| t.number != number)
            .filter_map(|t| t.frames[f].as_ref())
            .filter(|d| d.suggestion.is_none_or(|s| s.counts()))
            .map(|d| d.path.clone())
            .collect()
    };
    let on = |v: &[Vec<[f64; 2]>], d: &detect::Detection, q: [f64; 2]| {
        cuts::belongs(q, &d.path, v.iter().map(Vec::as_slice), p.pix_per_mm)
    };
    for &(number, f, end, pt) in &own {
        let rest = others(&tracks, number, f);
        let Some(Some(d)) = tracks
            .get_mut(number.wrapping_sub(1))
            .map(|t| t.frames[f].as_mut())
        else {
            continue;
        };
        let off = cuts::nearest(&d.path, pt, 0).map_or(0.0, |q| q.1);
        if off <= p.pix_per_mm || !on(&rest, d, pt) {
            continue;
        }
        let g = destriped(f)?;
        let mut guides = corr.guide_points(&names[f], number);
        guides.retain(|&q| on(&rest, d, q));
        if cuts::retrace_by(&g, d, pt, end, &guides, p.pix_per_mm) {
            retraced.push((number, f, end));
        }
    }
    drop(used);
    if !retraced.is_empty() {
        log(format!(
            "{} midline(s) re-traced to a correction off the detected line",
            retraced.len()
        ));
    }
    let manual = |number: usize, f: usize, end: cuts::End| {
        corr.get(&names[f], number, end)
            .or_else(|| carried.get(&(number, f, end)).map(|c| c.at))
    };
    // Lines pulled through guide points, each in its own photo only; the
    // lines as they were, by track and frame
    let mut unguided = std::collections::HashMap::new();
    if !corr.guides.is_empty() {
        // [the others' lines as they were, too]
        let before = tracks.clone();
        for (i, t) in tracks.iter_mut().enumerate() {
            for (f, slot) in t.frames.iter_mut().enumerate() {
                let points = corr.guide_points(&names[f], t.number);
                if points.is_empty() {
                    continue;
                }
                let why = match slot {
                    None => "it was not found in this photo",
                    Some(d) => {
                        let old = d.path.clone();
                        let rest = others(&before, t.number, f);
                        let end = |end| manual(t.number, f, end).filter(|&q| on(&rest, d, q));
                        let (bottom, top) = (end(cuts::End::Bottom), end(cuts::End::Top));
                        if points.iter().all(|&q| on(&rest, d, q))
                            && guide::apply(d, &points, bottom, top, p.pix_per_mm)
                        {
                            unguided.insert((i, f), old);
                            continue;
                        }
                        "one lies on another seedling, far from the midline"
                    }
                };
                log(format!(
                    "  warning: guide points for seedling {} in {} ignored: {why}",
                    t.number, names[f]
                ));
            }
        }
        log(format!(
            "{} midline(s) pulled through guide points",
            unguided.len()
        ));
    }
    let mut skipped = Vec::new();
    let mut uncut: Vec<Vec<Option<Vec<[f64; 2]>>>> = tracks
        .iter()
        .map(|t| {
            t.frames
                .iter()
                .map(|d| d.as_ref().map(|d| d.path.clone()))
                .collect()
        })
        .collect();
    track::cut_at_junctions(&mut tracks, p.pix_per_mm, p.cut_root, &manual, &mut skipped);
    track::cut_at_cotyledons(
        &mut tracks,
        p.pix_per_mm,
        p.cut_cotyledons,
        &manual,
        &mut skipped,
    );
    for &(number, f, end) in &retraced {
        if let Some(d) = tracks[number - 1].frames[f].as_mut() {
            let c = if end == cuts::End::Top {
                &mut d.top_cut
            } else {
                &mut d.bottom_cut
            };
            if let Some(c) = c.as_mut().filter(|c| c.corrected) {
                c.retraced = true;
            }
        }
    }
    for (&(number, f, end), cc) in &carried {
        if let Some(d) = tracks[number - 1].frames[f].as_mut() {
            let c = if end == cuts::End::Top {
                &mut d.top_cut
            } else {
                &mut d.bottom_cut
            };
            if let Some(c) = c.as_mut().filter(|c| c.corrected) {
                c.carried_from = Some(cc.from);
            }
        }
    }
    for (number, f, end, why) in &skipped {
        let what = if carried.contains_key(&(*number, *f, *end)) {
            "carried-over cut point"
        } else {
            "cut correction"
        };
        log(format!(
            "  warning: {} {what} for seedling {number} in {} ignored: {why}",
            if *end == cuts::End::Top {
                "top"
            } else {
                "bottom"
            },
            names[*f]
        ));
    }
    // Suggested lines not counted [open or ignored]: out of the analysis
    let mut suggestions = Vec::new();
    for (k, t) in tracks.iter_mut().enumerate() {
        for (f, slot) in t.frames.iter_mut().enumerate() {
            if slot
                .as_ref()
                .and_then(|d| d.suggestion)
                .is_some_and(|s| !s.counts())
            {
                suggestions.push(Suggested {
                    track: k,
                    frame: f,
                    line: slot.take().unwrap(),
                    uncut: uncut[k][f].take().unwrap_or_default(),
                });
            }
        }
    }
    let count = |end: cuts::End| {
        tracks
            .iter()
            .filter(|t| {
                t.frames.iter().flatten().any(|d| {
                    let c = if end == cuts::End::Top {
                        d.top_cut
                    } else {
                        d.bottom_cut
                    };
                    c.is_some_and(|c| !c.corrected)
                })
            })
            .count()
    };
    if p.cut_root {
        log(format!(
            "root-shoot junction found for {} of {} seedlings",
            count(cuts::End::Bottom),
            tracks.len()
        ));
    }
    if p.cut_cotyledons {
        log(format!(
            "cotyledons cut off for {} of {} seedlings",
            count(cuts::End::Top),
            tracks.len()
        ));
    }
    let used: usize = tracks
        .iter()
        .flat_map(|t| t.frames.iter().flatten())
        .map(|d| {
            let own = |c: Option<detect::CutPoint>| {
                c.is_some_and(|c| c.corrected && c.carried_from.is_none()) as usize
            };
            own(d.top_cut) + own(d.bottom_cut)
        })
        .sum();
    if !corr.corrections.is_empty() {
        log(format!(
            "{used} of {} cut corrections used",
            corr.corrections.len()
        ));
    }
    log(format!(
        "{} seedlings followed through the frames",
        tracks.len()
    ));
    if tracks.is_empty() {
        bail!("no seedling was found in enough frames [see tracking.min_frames and the detection settings]");
    }
    let maxn = tracks.len();
    for &k in cfg.data.select.iter().chain(&cfg.data.exclude) {
        if k == 0 || k > maxn {
            bail!("seedling {k} in select / exclude does not exist [1 to {maxn}]");
        }
    }
    for (name, v) in &cfg.groups.0 {
        if let Some(k) = v.iter().find(|&&k| k == 0 || k > maxn) {
            bail!("seedling {k} of group '{name}' does not exist [1 to {maxn}]");
        }
    }

    // 3. Profiles along the stems, previews and timelapse clips [frames
    // read again]
    let want_prev = |f: usize| cfg.data.previews || f == 0 || f == nf - 1;
    let mut clips: Vec<Option<Clip>> = if cfg.plot.timelapse {
        uncut
            .iter()
            .enumerate()
            .map(|(k, lines)| {
                let n = tracks[k].number;
                let left_out = (!cfg.data.select.is_empty() && !cfg.data.select.contains(&n))
                    || cfg.data.exclude.contains(&n);
                if left_out && cfg.groups.of(n).is_none() {
                    None
                } else {
                    Clip::around(lines, p.pix_per_mm, nf)
                }
            })
            .collect()
    } else {
        (0..tracks.len()).map(|_| None).collect()
    };
    let mut profiles: Vec<Vec<Option<Vec<f64>>>> = vec![vec![None; nf]; tracks.len()];
    let mut previews = Vec::new();
    let idx: Vec<usize> = (0..nf).collect();
    for chunk in idx.chunks(batch) {
        let part: Vec<
            Result<(
                usize,
                Vec<Option<Vec<f64>>>,
                Option<(usize, usize, Vec<u8>)>,
                Vec<Option<Vec<u8>>>,
            )>,
        > = chunk
            .par_iter()
            .map(|&f| {
                if !cfg.growth.regr && !want_prev(f) && !cfg.plot.timelapse {
                    return Ok((f, Vec::new(), None, Vec::new()));
                }
                let g = photos.plain(f)?;
                let pr = if cfg.growth.regr {
                    tracks
                        .iter()
                        .map(|t| {
                            t.frames[f]
                                .as_ref()
                                .map(|d| regr::profile(&g, &d.path[d.ext..]))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                // The grey range of the whole frame [from a sample]
                let cl = if clips.iter().any(|c| c.is_some()) {
                    let sample: Vec<f32> = g.d.iter().step_by(13).copied().collect();
                    let (lo, hi) = (
                        filters::percentile(&sample, 1.0),
                        filters::percentile(&sample, 99.8),
                    );
                    clips
                        .iter()
                        .map(|c| c.as_ref().map(|c| c.cut(&g, lo, hi)))
                        .collect()
                } else {
                    Vec::new()
                };
                Ok((f, pr, want_prev(f).then(|| preview(&g)), cl))
            })
            .collect();
        for r in part {
            let (f, pr, pv, cl) = r?;
            for (k, px) in cl.into_iter().enumerate() {
                if let (Some(c), Some(px)) = (clips[k].as_mut(), px) {
                    c.frames[f] = px;
                }
            }
            for (k, v) in pr.into_iter().enumerate() {
                profiles[k][f] = v;
            }
            if let Some((w, h, px)) = pv {
                previews.push((f, w, h, px));
            }
        }
    }

    // 4. Growth
    let ppm = p.pix_per_mm;
    let window = ((cfg.growth.window_hours / cfg.data.hours_per_frame).round() as usize).max(1);
    let s = regr::distances(cfg.growth.max_mm * ppm);
    let growth: Vec<Option<regr::SeedlingGrowth>> = if nf == 1 {
        log("One photo: its bending is analysed; growth and curves over time need more photos".into());
        vec![None; tracks.len()]
    } else if cfg.growth.regr && window >= nf {
        log(format!(
            "No growth: it is measured between photos {} hours apart [growth.window_hours], and these {nf} photos span less; their bending is analysed",
            crate::plot::label(cfg.growth.window_hours)
        ));
        vec![None; tracks.len()]
    } else if cfg.growth.regr {
        profiles
            .par_iter()
            .map(|pr| Some(regr::growth(pr, &s, window, cfg.data.hours_per_frame, ppm)))
            .collect()
    } else {
        vec![None; tracks.len()]
    };

    // 5. Who is analysed. Much shorter lines than the plate's typical
    //    seedling are fragments [a broken detection, a piece of root]
    let median_len = |t: &track::Track| {
        filters::nanmedian(
            &t.frames
                .iter()
                .flatten()
                .map(|d| d.length)
                .collect::<Vec<_>>(),
        )
    };
    let typical = filters::nanmedian(&tracks.iter().map(median_len).collect::<Vec<_>>());
    let uses: Vec<Use> = tracks
        .iter()
        .zip(&growth)
        .map(|(t, g)| {
            let n = t.number;
            // Picked by hand [select or a group]: used even when flagged
            let picked = cfg.data.select.contains(&n) || cfg.groups.of(n).is_some();
            if cfg.data.exclude.contains(&n) {
                Use::NotSelected
            } else if picked {
                Use::Used
            } else if !cfg.data.select.is_empty() {
                Use::NotSelected
            } else if median_len(t) < FRAGMENT * typical {
                Use::Dropped(format!(
                    "fragment [{:.1} mm, typical {:.1} mm]",
                    median_len(t) / p.pix_per_mm,
                    typical / p.pix_per_mm
                ))
            } else {
                match g.as_ref().map(|g| g.flag.clone()).filter(|f| !f.is_empty()) {
                    Some(f) => Use::Flagged(f),
                    None => Use::Used,
                }
            }
        })
        .collect();
    log(format!(
        "{} used, {} with growth left out automatically [tip angle still analysed], {} fragments left out, {} not selected",
        uses.iter().filter(|u| **u == Use::Used).count(),
        uses.iter().filter(|u| matches!(u, Use::Flagged(_))).count(),
        uses.iter().filter(|u| matches!(u, Use::Dropped(_))).count(),
        uses.iter().filter(|u| **u == Use::NotSelected).count()
    ));

    // 6. Bending [midlines base to apex, x and y]
    let bending = if cfg.bending.any() {
        let mids: Vec<Vec<Vec<[f64; 2]>>> = tracks
            .iter()
            .map(|t| {
                t.frames
                    .iter()
                    .map(|d| {
                        d.as_ref().map_or(Vec::new(), |d| {
                            d.path.iter().rev().map(|q| [q[1], q[0]]).collect()
                        })
                    })
                    .collect()
            })
            .collect();
        let avg: Vec<bool> = uses.iter().map(Use::bending).collect();
        Some(crate::bending::analyse(&mids, &avg, &cfg.bending, ppm)?)
    } else {
        None
    };

    if let Some(b) = &bending {
        for (i, t) in tracks.iter().enumerate().filter(|(i, _)| uses[*i].bending()) {
            let a = &b.seedlings[i].tip_angle;
            let jumps = crate::bending::jumps(a, cfg.data.hours_per_frame);
            let Some(&(f, g, d)) = jumps.iter().max_by(|x, y| x.2.abs().total_cmp(&y.2.abs()))
            else {
                continue;
            };
            let more = match jumps.len() {
                1 => String::new(),
                n => format!(", and jumps {} more time{}", n - 1, if n == 2 { "" } else { "s" }),
            };
            notes.push(format!(
                "Seedling {}: the tip angle jumps by {:.0} degrees from {} to {} [{:.0} to {:.0}]{more}. Check its line and its top cut there",
                t.number,
                d.abs(),
                named(f),
                named(g),
                a[f],
                a[g]
            ));
        }
    }
    if !notes.is_empty() {
        log(format!("{} thing(s) to check:", notes.len()));
        for n in &notes {
            log(format!("  {n}"));
        }
    }

    // 7. Fitted curves: each analysed seedling, and each group [its mean
    //    curve]
    let fits = fit_all(cfg, &tracks, &uses, &growth, bending.as_ref(), &s, nf);
    if !cfg.groups.0.is_empty() {
        for g in &fits.groups {
            log(format!(
                "Group {}: {} seedlings{}{}",
                g.name,
                g.members.len(),
                g.growth
                    .as_ref()
                    .map_or(String::new(), |f| format!(", growth curve R2 {:.2}", f.r2)),
                g.bending
                    .as_ref()
                    .map_or(String::new(), |f| format!(", bending curve R2 {:.2}", f.r2)),
            ));
        }
    }

    photos.leave(memory);
    Ok(PlateResult {
        notes,
        corrections: corr,
        fits,
        frames,
        tracks,
        uses,
        distances_px: s,
        window,
        growth,
        bending,
        counts,
        previews,
        uncut,
        unguided,
        clips,
        suggestions,
    })
}

/// Keys of `user` that `known` lacks, as dotted paths.
fn unknown_keys(user: &toml::Table, known: &toml::Table, pre: &str, out: &mut Vec<String>) {
    for (k, v) in user {
        let path = format!("{pre}{k}");
        match known.get(k) {
            None => out.push(path),
            Some(toml::Value::Table(kt)) => {
                if let toml::Value::Table(ut) = v {
                    unknown_keys(ut, kt, &format!("{path}."), out);
                }
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_by_the_numbers_in_their_names() {
        let sorted = |v: &[&str]| {
            let mut w = v.to_vec();
            w.sort_by(|a, b| name_order(a, b));
            assert_eq!(w, v);
            w.reverse();
            w.sort_by(|a, b| name_order(a, b));
            assert_eq!(w, v);
        };
        sorted(&["img_1", "img_2", "img_10", "img_11", "img_100"]);
        sorted(&["DSC_0056", "DSC_0057", "DSC_0099", "DSC_0100"]);
        sorted(&["2024-5-1 9.30", "2024-5-1 10", "2024-5-1 10.30", "2024-5-12 1"]);
        sorted(&["", "a", "a1b2", "a1b10", "a01c", "b"]);
        // Too large for any number type
        sorted(&["99999999999999999999998", "99999999999999999999999"]);
        // By leading zeros only when nothing else differs
        sorted(&["a01", "a1", "a1b"]);
        assert!(name_order("p7", "p7").is_eq());
    }

    #[test]
    fn groups_need_files_of_their_own() {
        let groups = |a: &str, b: &str| {
            PlateConfig::parse(&format!("[groups]\n\"{a}\" = [1]\n\"{b}\" = [2]\n"))
        };
        assert!(groups("WT", "phot1").is_ok());
        assert!(groups("WT", "WT 1").is_ok());
        for (a, b) in [("WT/1", "WT 1"), ("phot1", "PHOT1"), ("WT", "wt_sem"), ("Ä", "ä")] {
            let e = groups(a, b).unwrap_err().to_string();
            assert!(e.contains("same names"), "{a} {b}: {e}");
        }
    }

    #[test]
    fn template_gives_the_defaults() {
        let c = PlateConfig::parse(TEMPLATE).unwrap();
        assert_eq!(
            toml::Table::try_from(&c).unwrap(),
            toml::Table::try_from(PlateConfig::default()).unwrap()
        );
        assert!(PlateConfig::parse("[detection]\nridge_percent = 9\n").is_err());
    }

    #[test]
    fn durations() {
        let d = |s: f64| duration(std::time::Duration::from_secs_f64(s));
        assert_eq!(d(3.14), "3.1 s");
        assert_eq!(d(59.96), "1 min 0 s");
        assert_eq!(d(93.5), "1 min 34 s");
        assert_eq!(d(3725.0), "1 h 2 min 5 s");
    }

    #[test]
    fn group_colours_set_or_by_place() {
        let c = PlateConfig::parse(
            "[groups]\nB = [3]\nA = [4]\nC = [5]\n[group_colours]\nA = \"#ff0000\"\n",
        )
        .unwrap();
        assert_eq!(c.group_colour("A"), [255, 0, 0]);
        assert_eq!(c.group_colour("B"), crate::plot::SERIES_COLOURS[0]);
        assert_eq!(
            c.group_colour("C"),
            crate::plot::SERIES_COLOURS[2],
            "by place"
        );
        assert!(PlateConfig::parse("[groups]\nA = [4]\n[group_colours]\nA = \"red\"\n").is_err());
        assert!(
            PlateConfig::parse("[groups]\nA = [4]\n[group_colours]\nZ = \"#000000\"\n").is_err()
        );
        assert_eq!(crate::plot::hex([0, 114, 178]), "#0072B2");
        assert_eq!(crate::plot::parse_hex("0072b2"), Some([0, 114, 178]));
    }

    #[test]
    fn paths_are_relative_to_the_settings_file() {
        let base = std::env::temp_dir().join(format!("hypophocus-paths-{}", std::process::id()));
        let conf = base.join("photos").join("configuration");
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::write(conf.join("settings.toml"), TEMPLATE).unwrap();
        let c = PlateConfig::load(&conf.join("settings.toml")).unwrap();
        assert_eq!(c.config_dir(), conf);
        assert_eq!(c.data.images, conf.join(".."));
        assert_eq!(c.result_dir(), conf.join("../results"));
        assert_eq!(PlateConfig::default().config_dir(), PathBuf::from("."));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
