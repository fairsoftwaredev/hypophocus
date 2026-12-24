//! Cut points: where each midline was cut, and corrections by hand.
//!
//! Every run writes `cuts.json` next to the settings file: for each seedling and
//! frame, the top cut [below the cotyledons] and the bottom cut [at the
//! root-shoot junction], each with where it was cut, where the automatic
//! detection would have cut, and whether it was corrected by hand.
//!
//! Corrections live in `cut_corrections.json` in the same folder. A run
//! reads that file when it is there and never writes it, so corrections
//! survive any number of runs. Each correction names an image, a seedling
//! and an end [top or bottom] and gives a point in the image [x, y
//! full-size pixels]; that frame's midline is cut at its point nearest to
//! it. Only that frame changes: the other frames keep their automatic cut.
//! A point more than 1 mm off the midline first re-traces the line along the
//! stem to it [retrace]; one that lies on another seedling is ignored with a
//! warning [e.g. after a change of settings has renumbered them: belongs].
//!
//! The same file holds the guide points: points the midline itself is
//! pulled through in one photo [super::guide].

use super::detect::{arc_len, smooth_path, Detection};
use super::filters::{percentile, sato_bright, Gray};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// File name of the corrections, next to the settings file
pub const CORRECTIONS: &str = "cut_corrections.json";
/// File name of the cut points a run used, next to the settings file
pub const CUTS: &str = "cuts.json";

/// Which end of the midline a cut is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    /// Below the cotyledons
    Top,
    /// At the root-shoot junction
    Bottom,
}

impl std::str::FromStr for End {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "top" => Ok(End::Top),
            "bottom" => Ok(End::Bottom),
            _ => bail!("cut must be top or bottom, not '{s}'"),
        }
    }
}

/// One cut point set by hand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Correction {
    /// Image name without its extension, e.g. DSC_0079
    pub image: String,
    pub seedling: usize,
    pub cut: End,
    /// Full-size pixels
    pub x: f64,
    pub y: f64,
}

/// A point of the midline set by hand: the line is pulled through it
/// [super::guide]. Several of the same photo and seedling are listed in
/// their order from the base up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuidePoint {
    /// Image name without its extension, e.g. DSC_0079
    pub image: String,
    pub seedling: usize,
    /// Full-size pixels
    pub x: f64,
    pub y: f64,
}

/// What the user decided about a suggested line [super::guided].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// Count it in the analysis as it is
    Accept,
    /// The seedling is not in this photo: no data point for it here
    Ignore,
}

/// A decision about the suggested line of a seedling in a photo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    /// Image name without its extension, e.g. DSC_0079
    pub image: String,
    pub seedling: usize,
    pub decision: Decision,
}

/// The contents of `cut_corrections.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corrections {
    pub version: u32,
    pub corrections: Vec<Correction>,
    /// Decisions about suggested lines [written only when there are any]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Suggestion>,
    /// Points the midlines are pulled through [written only when there are
    /// any]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<GuidePoint>,
}

impl Default for Corrections {
    fn default() -> Self {
        Corrections {
            version: 1,
            corrections: Vec::new(),
            suggestions: Vec::new(),
            guides: Vec::new(),
        }
    }
}

/// An image name without folder and extension, as the corrections use it.
pub fn image_name(s: &str) -> String {
    Path::new(s)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| s.to_string())
}

impl Corrections {
    /// The corrections in `path`, or none when there is no such file.
    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let s = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let c: Corrections = serde_json::from_str(&s)
            .with_context(|| format!("{} is not a valid corrections file", path.display()))?;
        if c.version != 1 {
            bail!(
                "{}: version {} is not supported [1]",
                path.display(),
                c.version
            );
        }
        Ok(Some(c))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let s = serde_json::to_string_pretty(self)?;
        crate::files::replace(path, &(s + "\n"))
    }

    /// Whether both say the same, in whatever order they were made.
    pub fn same(&self, other: &Self) -> bool {
        type Entry<'a> = (&'a str, usize, u8, f64, f64);
        fn key<'a>(p: &Entry<'a>) -> (&'a str, usize, u8) {
            (p.0, p.1, p.2)
        }
        fn all(c: &Corrections) -> [Vec<Entry<'_>>; 3] {
            let cuts = (c.corrections.iter())
                .map(|c| (c.image.as_str(), c.seedling, c.cut as u8, c.x, c.y))
                .collect::<Vec<_>>();
            let guides = (c.guides.iter())
                .map(|c| (c.image.as_str(), c.seedling, 2, c.x, c.y))
                .collect();
            let decisions = (c.suggestions.iter())
                .map(|c| (c.image.as_str(), c.seedling, 3 + c.decision as u8, 0.0, 0.0))
                .collect();
            [cuts, guides, decisions].map(|mut v| {
                // The guide points of a line stay in their order along it
                v.sort_by(|a, b| key(a).cmp(&key(b)));
                v
            })
        }
        let (a, b) = (all(self), all(other));
        a.iter().zip(&b).all(|(a, b)| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(p, q)| {
                    key(p) == key(q) && (p.3 - q.3).abs() < 1e-6 && (p.4 - q.4).abs() < 1e-6
                })
        })
    }

    /// Add a correction, in place of an earlier one for the same image,
    /// seedling and end.
    pub fn set(&mut self, c: Correction) {
        match self
            .corrections
            .iter_mut()
            .find(|o| o.image == c.image && o.seedling == c.seedling && o.cut == c.cut)
        {
            Some(o) => *o = c,
            None => self.corrections.push(c),
        }
    }

    /// Remove the corrections that match every filter given [none given:
    /// all of them], and, without a `cut` filter, the decisions about
    /// suggested lines and the guide points that match; returns how many
    /// were removed. `image`: its name as in the corrections [a dot in it
    /// is part of the name].
    pub fn remove(
        &mut self,
        image: Option<&str>,
        seedling: Option<usize>,
        cut: Option<End>,
    ) -> usize {
        let count = |c: &Self| c.corrections.len() + c.suggestions.len() + c.guides.len();
        let before = count(self);
        self.corrections.retain(|c| {
            let hit = image.map_or(true, |i| i == c.image)
                && seedling.map_or(true, |s| s == c.seedling)
                && cut.map_or(true, |e| e == c.cut);
            !hit
        });
        if cut.is_none() {
            self.suggestions.retain(|c| {
                let hit = image.map_or(true, |i| i == c.image)
                    && seedling.map_or(true, |s| s == c.seedling);
                !hit
            });
            self.guides.retain(|c| {
                let hit = image.map_or(true, |i| i == c.image)
                    && seedling.map_or(true, |s| s == c.seedling);
                !hit
            });
        }
        before - count(self)
    }

    /// Set [or with None, take back] the decision about the suggested line
    /// of a seedling in an image.
    pub fn decide(&mut self, image: &str, seedling: usize, decision: Option<Decision>) {
        self.suggestions
            .retain(|c| !(c.image == image && c.seedling == seedling));
        if let Some(decision) = decision {
            self.suggestions.push(Suggestion {
                image: image.to_string(),
                seedling,
                decision,
            });
        }
    }

    /// The decision about the suggested line of a seedling in an image.
    pub fn decision(&self, image: &str, seedling: usize) -> Option<Decision> {
        self.suggestions
            .iter()
            .find(|c| c.image == image && c.seedling == seedling)
            .map(|c| c.decision)
    }

    /// Whether a cut point of the seedling was corrected in the image, or
    /// its line pulled through a guide point.
    pub fn corrected(&self, image: &str, seedling: usize) -> bool {
        self.corrections
            .iter()
            .any(|c| c.image == image && c.seedling == seedling)
            || self
                .guides
                .iter()
                .any(|c| c.image == image && c.seedling == seedling)
    }

    /// The guide points of a seedling in an image, from the base up [row,
    /// col].
    pub fn guide_points(&self, image: &str, seedling: usize) -> Vec<[f64; 2]> {
        self.guides
            .iter()
            .filter(|c| c.image == image && c.seedling == seedling)
            .map(|c| [c.y, c.x])
            .collect()
    }

    /// Set the guide points of a seedling in an image, from the base up
    /// [row, col], in place of the earlier ones; none: remove them.
    pub fn set_guides(&mut self, image: &str, seedling: usize, points: &[[f64; 2]]) {
        self.guides
            .retain(|c| !(c.image == image && c.seedling == seedling));
        self.guides.extend(points.iter().map(|p| GuidePoint {
            image: image.to_string(),
            seedling,
            x: p[1],
            y: p[0],
        }));
    }

    /// The point set for this image, seedling and end [row, col].
    pub fn get(&self, image: &str, seedling: usize, cut: End) -> Option<[f64; 2]> {
        self.corrections
            .iter()
            .find(|c| c.image == image && c.seedling == seedling && c.cut == cut)
            .map(|c| [c.y, c.x])
    }
}

/// The point of `path` nearest to `p` from index `from` on, and its
/// distance.
pub fn nearest(path: &[[f64; 2]], p: [f64; 2], from: usize) -> Option<(usize, f64)> {
    (from..path.len())
        .map(|i| (i, (path[i][0] - p[0]).hypot(path[i][1] - p[1])))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Largest distance of a point carried over from another photo from the
/// detected midline that is re-traced [mm]; nearer than 1 mm the midline is
/// only cut. Points set by hand may be farther off [see belongs].
pub const RETRACE_MM: f64 = 5.0;

/// Whether the point `p` set by hand can be one of the seedling with the
/// midline `line`: within `RETRACE_MM` of it, or farther off [the detected
/// line may be a short piece of a long stem] but not on the midline of one
/// of the `others` in the photo that stands beside it [then the seedlings
/// have probably been renumbered since]. One above or below it may be
/// another piece of the same stem.
pub fn belongs<'a>(
    p: [f64; 2],
    line: &[[f64; 2]],
    others: impl IntoIterator<Item = &'a [[f64; 2]]>,
    ppm: f64,
) -> bool {
    let off = |l: &[[f64; 2]]| nearest(l, p, 0).map_or(f64::INFINITY, |n| n.1);
    let rows = |l: &[[f64; 2]]| {
        l.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (q[0].min(a), q[0].max(b)))
    };
    let beside = |o: &[[f64; 2]]| {
        let ((a, b), (c, d)) = (rows(line), rows(o));
        b.min(d) - a.max(c) > 0.5 * (b - a).min(d - c)
    };
    !line.is_empty()
        && (off(line) <= RETRACE_MM * ppm || others.into_iter().all(|o| off(o) > ppm || !beside(o)))
}

/// Re-trace the midline of `d` to the cut point `p` set by hand, by way of
/// the guide points `guides` [from the base up] beyond the end of the line:
/// there they show where the stem goes. Returns false when no way was found.
pub fn retrace_by(g: &Gray, d: &mut Detection, p: [f64; 2], end: End, guides: &[[f64; 2]], ppm: f64) -> bool {
    let last = match end {
        End::Top => 0,
        End::Bottom => d.path.len() - 1,
    };
    let beyond = |q: &[f64; 2]| nearest(&d.path, *q, 0).is_some_and(|(i, off)| i == last && off > ppm);
    let mut on_the_way: Vec<[f64; 2]> = match end {
        End::Top => guides.iter().skip_while(|q| !beyond(q)).copied().collect(),
        End::Bottom => guides.iter().rev().skip_while(|q| !beyond(q)).copied().collect(),
    };
    on_the_way.push(p);
    let mut new = d.clone();
    if !on_the_way.iter().all(|&q| retrace(g, &mut new, q, end)) {
        return false;
    }
    *d = new;
    true
}

/// Re-trace the midline of `d` to the point `p` [row, col], set by hand
/// off the detected line: the cheapest way from `p` to the line through
/// bright, line-like pixels [a ridge filter on the image around them].
/// For the top, the new piece replaces the line above where it joins; for
/// the bottom, the line below. `g` is the destriped frame. Returns false
/// when no way was found.
pub fn retrace(g: &Gray, d: &mut Detection, p: [f64; 2], end: End) -> bool {
    retrace_with(g, d, p, end, None).is_some()
}

/// Least ridge strength along a re-traced piece for a carried-over point
/// [its median, as a multiple of the median of the image around it]:
/// weaker, the piece crosses empty agar, e.g. to where the seedling has
/// not grown yet. On Sarah's series pieces along a stem had 1.5 to 6.5,
/// pieces across agar 1.0 to 1.4.
pub const MIN_SUPPORT: f64 = 1.45;

/// As [`retrace`], for a point carried over from another photo: the new
/// piece starts where the stem starts on the way from `p` to the line [a
/// carried point may lie where the seedling has not grown yet], and must
/// run along a stem: its median ridge strength at least `min_support`
/// times the median of the image around it. Returns the point the line
/// now starts [or ends] at, or None [`d` unchanged]; a point that ends up
/// at the line is returned without re-tracing.
pub fn retrace_supported(
    g: &Gray,
    d: &mut Detection,
    p: [f64; 2],
    end: End,
    min_support: f64,
) -> Option<[f64; 2]> {
    retrace_with(g, d, p, end, Some(min_support))
}

fn retrace_with(
    g: &Gray,
    d: &mut Detection,
    p: [f64; 2],
    end: End,
    min_support: Option<f64>,
) -> Option<[f64; 2]> {
    let n = d.path.len();
    if !(p[0] >= 0.0 && p[1] >= 0.0 && p[0] < g.h as f64 - 0.5 && p[1] < g.w as f64 - 0.5) {
        return None;
    }
    let Some((_, dmin)) = nearest(&d.path, p, 0) else {
        return None;
    };
    // The image around the point and the line nearby
    let rad = 1.5 * dmin + 30.0;
    let (r0, c0) = (
        (p[0] - rad).floor().max(0.0) as usize,
        (p[1] - rad).floor().max(0.0) as usize,
    );
    let (r1, c1) = (
        ((p[0] + rad).ceil() as usize).min(g.h - 1),
        ((p[1] + rad).ceil() as usize).min(g.w - 1),
    );
    if r1 <= r0 + 4 || c1 <= c0 + 4 {
        return None;
    }
    let (h, w) = (r1 - r0 + 1, c1 - c0 + 1);
    let mut crop = Gray::new(w, h);
    for y in 0..h {
        for x in 0..w {
            crop.d[y * w + x] = g.at(r0 + y, c0 + x);
        }
    }
    // Bright and dark lines: in focus a stem is bright, but thin or bent
    // parts often show as a dark line between two faint bright edges
    let sig = [2.0, 3.0, 4.0, 5.0];
    let mut ridge = sato_bright(&crop, &sig);
    let mut neg = crop.clone();
    neg.d.iter_mut().for_each(|v| *v = -*v);
    let dark = sato_bright(&neg, &sig);
    ridge
        .d
        .iter_mut()
        .zip(&dark.d)
        .for_each(|(a, b)| *a = a.max(*b));
    let top = percentile(&ridge.d, 99.0).max(1e-6);
    let cost: Vec<f64> = ridge
        .d
        .iter()
        .map(|&v| 1.0 / (0.03 + (v / top).clamp(0.0, 1.0) as f64))
        .collect();
    // Where it may join the line: the upper three quarters for the top,
    // the lower three quarters for the bottom
    let allowed = match end {
        End::Top => 0..(3 * n / 4).max(1),
        End::Bottom => n / 4..n,
    };
    let mut target = vec![usize::MAX; w * h];
    for i in allowed {
        let (y, x) = (d.path[i][0].round() as i64, d.path[i][1].round() as i64);
        for (dy, dx) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (yy, xx) = (y + dy - r0 as i64, x + dx - c0 as i64);
            if (0..h as i64).contains(&yy) && (0..w as i64).contains(&xx) {
                target[yy as usize * w + xx as usize] = i;
            }
        }
    }
    // Cheapest path from the point [Dijkstra, 8 neighbours]
    let start = (p[0].round() as usize - r0) * w + (p[1].round() as usize - c0);
    let mut dist = vec![f64::INFINITY; w * h];
    let mut from = vec![usize::MAX; w * h];
    let mut heap = std::collections::BinaryHeap::new();
    dist[start] = 0.0;
    heap.push(Node(0.0, start));
    let mut hit = None;
    while let Some(Node(dv, i)) = heap.pop() {
        if dv > dist[i] {
            continue;
        }
        if target[i] != usize::MAX {
            hit = Some(i);
            break;
        }
        let (y, x) = ((i / w) as i64, (i % w) as i64);
        for (dy, dx) in [
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (0, -1),
            (0, 1),
            (1, -1),
            (1, 0),
            (1, 1),
        ] {
            let (yy, xx) = (y + dy, x + dx);
            if !(0..h as i64).contains(&yy) || !(0..w as i64).contains(&xx) {
                continue;
            }
            let k = yy as usize * w + xx as usize;
            let step = if dy != 0 && dx != 0 {
                std::f64::consts::SQRT_2
            } else {
                1.0
            };
            let nd = dv + step * 0.5 * (cost[i] + cost[k]);
            if nd < dist[k] {
                dist[k] = nd;
                from[k] = i;
                heap.push(Node(nd, k));
            }
        }
    }
    let Some(hit) = hit else { return None };
    let j = target[hit];
    // The pixels from the point to the line, every 2 pixels, centred on
    // the stem
    let mut chain = vec![hit];
    while *chain.last().unwrap() != start {
        chain.push(from[*chain.last().unwrap()]);
    }
    chain.reverse();
    let mut start = start;
    if let Some(min) = min_support {
        let rn = |i: usize| (ridge.d[i] / top).clamp(0.0, 1.0) as f64;
        let med = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        let background = med((0..w * h).step_by(7).map(rn).collect());
        // Start where the stem starts: the first pixel from the point whose
        // neighbourhood along the piece [7 pixels] is strong enough
        let k = chain.len();
        let local = |j: usize| {
            let (a, b) = (j.saturating_sub(3), (j + 4).min(k));
            chain[a..b].iter().map(|&i| rn(i)).sum::<f64>() / (b - a) as f64
        };
        let first = (0..k)
            .find(|&j| local(j) >= min * background)
            .unwrap_or(k - 1);
        chain.drain(..first);
        start = chain[0];
        let piece = med(chain.iter().map(|&i| rn(i)).collect());
        if piece < min * background {
            return None;
        }
        if chain.len() < 6 {
            // At the line: nothing to re-trace
            let q = [(r0 + start / w) as f64, (c0 + start % w) as f64];
            return Some(q);
        }
    }
    let used = [(r0 + start / w) as f64, (c0 + start % w) as f64];
    let px: Vec<[f64; 2]> = chain
        .iter()
        .map(|&i| [(r0 + i / w) as f64, (c0 + i % w) as f64])
        .collect();
    let mut new = resample(&smooth_path(&px, 4.0), 2.0);
    // Drop the end that overlaps the line
    new.pop();
    if new.len() < 2 {
        return None;
    }
    // Not moved onto the brightest line across [refine]: the piece may run
    // along a dark line
    let k = new.len();
    let (mut wd, mut ct) = (vec![f64::NAN; k], vec![f64::NAN; k]);
    match end {
        End::Top => {
            // new runs from the point down to the line: the new apex first
            let m = new.len();
            new.extend_from_slice(&d.path[j..]);
            wd.extend_from_slice(&d.width[j..]);
            ct.extend_from_slice(&d.contrast[j..]);
            d.junction = d.junction.and_then(|k| k.checked_sub(j)).map(|k| k + m);
            d.cotyledons = None;
        }
        End::Bottom => {
            new.reverse();
            wd.reverse();
            ct.reverse();
            let mut path = d.path[..=j].to_vec();
            path.extend(new);
            new = path;
            let mut w0 = d.width[..=j].to_vec();
            w0.extend(wd);
            wd = w0;
            let mut c0 = d.contrast[..=j].to_vec();
            c0.extend(ct);
            ct = c0;
            d.junction = None;
            d.cotyledons = d.cotyledons.filter(|&k| k <= j);
        }
    }
    d.path = new;
    d.width = wd;
    d.contrast = ct;
    d.ext = 0;
    d.length = arc_len(&d.path);
    Some(used)
}

/// A queue entry: cost so far, pixel [cheapest first].
struct Node(f64, usize);

impl PartialEq for Node {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}
impl Eq for Node {}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.total_cmp(&self.0)
    }
}

/// Points every `step` pixels along `p`, from its first point.
pub(super) fn resample(p: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    let mut out = vec![p[0]];
    let mut left = step;
    for w in p.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut t = 0.0;
        while l - t >= left {
            t += left;
            out.push([a[0] + (b[0] - a[0]) * t / l, a[1] + (b[1] - a[1]) * t / l]);
            left = step;
        }
        left -= l - t;
    }
    if let Some(&last) = p.last() {
        if out.last() != Some(&last) {
            out.push(last);
        }
    }
    out
}

/// A cut point carried over from a correction to a neighbouring photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    /// Where to cut [row, col]
    pub at: [f64; 2],
    /// The frame of the correction it comes from [between two corrections:
    /// the nearer one, the earlier when both are as near]
    pub from: usize,
    /// When `at` lies on a midline re-traced by `off_line`: that line's
    /// new end [its first point for the top, its last for the bottom]
    pub via: Option<[f64; 2]>,
}

/// Where `off_line` put a point: the point, and the re-traced midline it
/// lies on [row, col, apex first], or None when the midline is unchanged.
pub type Placed = ([f64; 2], Option<Vec<[f64; 2]>>);

/// The point `w` [0 to 1] of the way from `a` to `b` along `line`
/// [both put onto the line first].
fn along(line: &[[f64; 2]], a: [f64; 2], b: [f64; 2], w: f64) -> Option<[f64; 2]> {
    let (ia, _) = nearest(line, a, 0)?;
    let (ib, _) = nearest(line, b, 0)?;
    let mut s = vec![0.0; line.len()];
    for i in 1..line.len() {
        s[i] = s[i - 1] + (line[i][0] - line[i - 1][0]).hypot(line[i][1] - line[i - 1][1]);
    }
    let t = s[ia] + w * (s[ib] - s[ia]);
    let k = (0..line.len().saturating_sub(1))
        .find(|&k| s[k + 1] >= t)
        .unwrap_or(line.len() - 1);
    if k + 1 >= line.len() {
        return Some(line[k]);
    }
    let len = s[k + 1] - s[k];
    let u = if len > 0.0 { (t - s[k]) / len } else { 0.0 };
    Some([
        line[k][0] + u * (line[k + 1][0] - line[k][0]),
        line[k][1] + u * (line[k + 1][1] - line[k][1]),
    ])
}

/// Carry corrections over to the neighbouring photos of their seedling.
///
/// A point is followed photo by photo from a correction [seedling number,
/// frame, end, point as row, col]: in each next photo it moves to the
/// nearest point of that photo's midline when that is within 1 mm; else,
/// up to `RETRACE_MM` away, `off_line` says where it goes [where the stem
/// starts on the way to the line, see retrace_supported] or that it
/// can't be followed. Following stops where the seedling was not found
/// or the point can't be followed.
///
/// - Before the first and after the last correction of a seedling's end,
///   the point is followed from that correction outwards until the
///   automatic cut [`auto`] comes within 1 mm of it: from there the
///   automatic cut is right again.
/// - Between two corrections every photo gets a point: the one followed
///   forwards from the earlier correction and the one followed back from
///   the later one, mixed by how near the photo is to each [at a quarter
///   of the way, 3/4 of the earlier one]. Mixed along the stem, not
///   straight across the photo: on the midline re-traced to the one of
///   them farther off the detected line [the stem may bend between them,
///   e.g. where the hook opens]. Where only one of them could be
///   followed, that one.
///
/// `paths[number - 1][f]` is the midline of seedling `number` in frame
/// `f` [row, col, apex first], before cutting.
pub fn carry(
    paths: &[Vec<Option<&[[f64; 2]]>>],
    corrections: &[(usize, usize, End, [f64; 2])],
    auto: &dyn Fn(usize, usize, End) -> Option<[f64; 2]>,
    off_line: &dyn Fn(usize, usize, End, [f64; 2]) -> Option<Placed>,
    ppm: f64,
) -> std::collections::HashMap<(usize, usize, End), Carried> {
    use std::collections::{BTreeMap, HashMap};
    let dist = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // Where a point near q goes in frame f, or None
    let place = |number: usize, f: usize, end: End, q: [f64; 2]| -> Option<Placed> {
        let path = paths.get(number.wrapping_sub(1))?.get(f)?.as_ref()?;
        match nearest(path, q, 0)? {
            (i, d) if d <= ppm => Some((path[i], None)),
            (_, d) if d <= RETRACE_MM * ppm => off_line(number, f, end, q),
            _ => None,
        }
    };
    // The points followed from frame f0 [point p] towards `to` [exclusive],
    // stopping where the automatic cut agrees when `until_auto`
    let follow = |number: usize, end: End, f0: usize, p: [f64; 2], to: isize, until_auto: bool| {
        let mut out: BTreeMap<usize, Placed> = BTreeMap::new();
        let step: isize = if to > f0 as isize { 1 } else { -1 };
        let mut q = p;
        let mut f = f0 as isize + step;
        while f != to {
            let fu = f as usize;
            let Some(at) = place(number, fu, end, q) else {
                break;
            };
            if until_auto && auto(number, fu, end).is_some_and(|a| dist(a, at.0) <= ppm) {
                break;
            }
            q = at.0;
            out.insert(fu, at);
            f += step;
        }
        out
    };
    let carried = |at: [f64; 2], from: usize, line: &Option<Vec<[f64; 2]>>, end: End| Carried {
        at,
        from,
        via: line.as_deref().and_then(|l| match end {
            End::Top => l.first().copied(),
            End::Bottom => l.last().copied(),
        }),
    };
    // The corrections of each seedling's end, in frame order
    let mut groups: BTreeMap<(usize, End), BTreeMap<usize, [f64; 2]>> = BTreeMap::new();
    for &(number, f, end, p) in corrections {
        groups.entry((number, end)).or_default().insert(f, p);
    }
    let mut out: HashMap<(usize, usize, End), Carried> = HashMap::new();
    for (&(number, end), own) in &groups {
        let Some(frames) = paths.get(number.wrapping_sub(1)) else {
            continue;
        };
        let nf = frames.len() as isize;
        let own: Vec<(usize, [f64; 2])> = own.iter().map(|(&f, &p)| (f, p)).collect();
        // Before the first, after the last
        let (f_first, p_first) = own[0];
        for (f, (at, line)) in follow(number, end, f_first, p_first, -1, true) {
            out.insert((number, f, end), carried(at, f_first, &line, end));
        }
        let (f_last, p_last) = own[own.len() - 1];
        for (f, (at, line)) in follow(number, end, f_last, p_last, nf, true) {
            out.insert((number, f, end), carried(at, f_last, &line, end));
        }
        // Between two
        for pair in own.windows(2) {
            let ((f1, p1), (f2, p2)) = (pair[0], pair[1]);
            if f2 <= f1 + 1 {
                continue;
            }
            let fwd = follow(number, end, f1, p1, f2 as isize, false);
            let back = follow(number, end, f2, p2, f1 as isize, false);
            for f in f1 + 1..f2 {
                let w = (f - f1) as f64 / (f2 - f1) as f64;
                let from = if w <= 0.5 { f1 } else { f2 };
                let (at, line) = match (fwd.get(&f), back.get(&f)) {
                    (Some(a), Some(b)) => {
                        // Mixed along the line re-traced to the one
                        // farther off the detected line
                        let Some(Some(orig)) = frames.get(f) else {
                            continue;
                        };
                        let off = |p: &Placed| nearest(orig, p.0, 0).map_or(0.0, |n| n.1);
                        let line = match (&a.1, &b.1) {
                            (Some(_), Some(_)) if off(a) >= off(b) => a.1.clone(),
                            (Some(_), Some(_)) => b.1.clone(),
                            (Some(_), None) => a.1.clone(),
                            (None, _) => b.1.clone(),
                        };
                        let nearer = if w <= 0.5 { a } else { b };
                        match along(line.as_deref().unwrap_or(orig), a.0, b.0, w) {
                            Some(p) => (p, line),
                            None => nearer.clone(),
                        }
                    }
                    (Some(a), None) => a.clone(),
                    (None, Some(b)) => b.clone(),
                    (None, None) => continue,
                };
                out.insert((number, f, end), carried(at, from, &line, end));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_same_corrections_in_another_order() {
        let cut = |image: &str, seedling, cut, x| Correction {
            image: image.into(),
            seedling,
            cut,
            x,
            y: 5.0,
        };
        let mut a = Corrections::default();
        a.set(cut("p1", 1, End::Top, 1.0));
        a.set(cut("p1", 1, End::Bottom, 2.0));
        a.set_guides("p1", 1, &[[9.0, 1.0], [5.0, 2.0]]);
        a.set_guides("p2", 1, &[[4.0, 3.0]]);
        a.decide("p3", 2, Some(Decision::Accept));
        let mut b = Corrections::default();
        b.set_guides("p2", 1, &[[4.0, 3.0]]);
        b.decide("p3", 2, Some(Decision::Accept));
        b.set_guides("p1", 1, &[[9.0, 1.0], [5.0, 2.0]]);
        b.set(cut("p1", 1, End::Bottom, 2.0));
        assert!(!a.same(&b) && !b.same(&a), "one is missing");
        b.set(cut("p1", 1, End::Top, 1.0));
        assert!(a.same(&b) && b.same(&a));
        // Another place, decision or order along the line: not the same
        let but = |f: &dyn Fn(&mut Corrections)| {
            let mut c = b.clone();
            f(&mut c);
            !a.same(&c)
        };
        assert!(but(&|c| c.set(cut("p1", 1, End::Top, 1.1))));
        assert!(but(&|c| c.decide("p3", 2, Some(Decision::Ignore))));
        assert!(but(&|c| c.set_guides("p1", 1, &[[5.0, 2.0], [9.0, 1.0]])));
    }

    #[test]
    fn far_points_belong_unless_on_a_neighbour() {
        let up = |x: f64, from: usize, to: usize| -> Vec<[f64; 2]> {
            (from..to).rev().map(|y| [y as f64, x]).collect()
        };
        // A short line, the upper piece of its stem, and a neighbour 10 mm
        // to the right [30 pixels per mm]
        let line = up(100.0, 400, 500);
        let (piece, neighbour) = (up(100.0, 100, 380), up(400.0, 100, 500));
        let on = |p| belongs(p, &line, [piece.as_slice(), neighbour.as_slice()], 30.0);
        assert!(on([450.0, 240.0]));
        assert!(on([150.0, 100.0]), "on the other piece of the stem");
        assert!(on([50.0, 300.0]));
        assert!(!on([420.0, 395.0]) && !on([150.0, 400.0]));
    }

    #[test]
    fn carry_until_the_automatic_cut_agrees() {
        // One seedling, 8 frames: a straight line, columns 50, drifting
        // 1 px right per frame. A correction in frame 3 at row 20.
        let lines: Vec<Vec<[f64; 2]>> = (0..8)
            .map(|f| (0..100).map(|r| [r as f64, 50.0 + f as f64]).collect())
            .collect();
        let paths = vec![lines.iter().map(|l| Some(l.as_slice())).collect::<Vec<_>>()];
        // Automatic top cut: row 60 [wrong] except frames 0 and 6, where
        // it is at row 22 [within 1 mm = 10 px of the carried point]
        let auto = |_: usize, f: usize, _: End| {
            Some(if f == 0 || f == 6 {
                [22.0, 50.0 + f as f64]
            } else {
                [60.0, 50.0 + f as f64]
            })
        };
        let yes = |_: usize, _: usize, _: End, q: [f64; 2]| Some((q, None));
        let c = carry(&paths, &[(1, 3, End::Top, [20.0, 53.0])], &auto, &yes, 10.0);
        let mut got: Vec<usize> = c.keys().map(|k| k.1).collect();
        got.sort();
        assert_eq!(got, vec![1, 2, 4, 5], "stops before frames 0 and 6");
        // Followed photo by photo: on each frame's own line
        assert_eq!(c[&(1, 5, End::Top)].at, [20.0, 55.0]);
        assert_eq!(c[&(1, 1, End::Top)].from, 3);
        // Not into the other end
        assert!(c.keys().all(|k| k.2 == End::Top));
    }

    #[test]
    fn carry_stops_where_the_point_cannot_be_retraced() {
        // The corrected point is 3 px right of every line [off the line at
        // 1 mm = 2 px]: carried as is while off_line_ok allows it
        let line: Vec<[f64; 2]> = (0..100).map(|r| [r as f64, 50.0]).collect();
        let paths = vec![vec![Some(line.as_slice()); 8]];
        let never = |_: usize, _: usize, _: End| None;
        let until_5 = |_: usize, f: usize, _: End, q: [f64; 2]| (f < 5).then_some((q, None));
        let c = carry(
            &paths,
            &[(1, 2, End::Top, [10.0, 53.0])],
            &never,
            &until_5,
            2.0,
        );
        let mut got: Vec<usize> = c.keys().map(|k| k.1).collect();
        got.sort();
        assert_eq!(got, vec![0, 1, 3, 4]);
        assert_eq!(c[&(1, 4, End::Top)].at, [10.0, 53.0]);
    }

    #[test]
    fn carry_interpolates_between_two_corrections() {
        let line: Vec<[f64; 2]> = (0..100).map(|r| [r as f64, 50.0]).collect();
        let paths = vec![vec![Some(line.as_slice()); 10]];
        let never = |_: usize, _: usize, _: End| None;
        let c = carry(
            &paths,
            &[
                (1, 2, End::Bottom, [80.0, 50.0]),
                (1, 6, End::Bottom, [90.0, 50.0]),
            ],
            &never,
            &|_, _, _, q| Some((q, None)),
            10.0,
        );
        // Between: a quarter, half and 3/4 of the way from 80 to 90
        assert_eq!(c[&(1, 4, End::Bottom)].at, [85.0, 50.0]);
        assert!((82.0..=83.0).contains(&c[&(1, 3, End::Bottom)].at[0]));
        assert!((87.0..=88.0).contains(&c[&(1, 5, End::Bottom)].at[0]));
        // From the nearer one [the earlier when as near]; outside as before
        for (f, from) in [(0, 2), (1, 2), (3, 2), (4, 2), (5, 6), (7, 6), (9, 6)] {
            assert_eq!(c[&(1, f, End::Bottom)].from, from, "frame {f}");
        }
        assert_eq!(c[&(1, 9, End::Bottom)].at, [90.0, 50.0]);
        assert!(!c.contains_key(&(1, 2, End::Bottom)) && !c.contains_key(&(1, 6, End::Bottom)));
        // Between two corrections every photo is filled, also where the
        // automatic cut agrees; outside it stops there
        let agree = |_: usize, _: usize, _: End| Some([85.0, 50.0]);
        let c = carry(
            &paths,
            &[
                (1, 2, End::Bottom, [80.0, 50.0]),
                (1, 6, End::Bottom, [90.0, 50.0]),
            ],
            &agree,
            &|_, _, _, q| Some((q, None)),
            10.0,
        );
        let mut got: Vec<usize> = c.keys().map(|k| k.1).collect();
        got.sort();
        assert_eq!(got, vec![3, 4, 5]);
        // A missing frame: the other side still reaches it... except the
        // missing one itself
        let mut gap = paths.clone();
        gap[0][4] = None;
        let c = carry(
            &gap,
            &[
                (1, 2, End::Bottom, [80.0, 50.0]),
                (1, 6, End::Bottom, [90.0, 50.0]),
            ],
            &never,
            &|_, _, _, q| Some((q, None)),
            10.0,
        );
        assert_eq!(
            c[&(1, 3, End::Bottom)].at,
            [80.0, 50.0],
            "only followed from frame 2"
        );
        assert_eq!(
            c[&(1, 5, End::Bottom)].at,
            [90.0, 50.0],
            "only followed from frame 6"
        );
        assert!(!c.contains_key(&(1, 4, End::Bottom)));
        let c = carry(
            &gap,
            &[(1, 2, End::Bottom, [80.0, 50.0])],
            &never,
            &|_, _, _, q| Some((q, None)),
            10.0,
        );
        let mut got: Vec<usize> = c.keys().map(|k| k.1).collect();
        got.sort();
        assert_eq!(got, vec![0, 1, 3]);
    }

    #[test]
    fn carry_interpolates_along_a_bent_stem() {
        // Detected: a straight stem, rows 50 to 100 at column 50 [apex
        // first]. The hook bends up to row 20 and left to column 20, which
        // only a re-traced line follows
        let line: Vec<[f64; 2]> = (50..=100).map(|r| [r as f64, 50.0]).collect();
        let mut hooked: Vec<[f64; 2]> = (20..50).map(|c| [20.0, c as f64]).collect();
        hooked.extend((20..50).map(|r| [r as f64, 50.0]));
        hooked.extend_from_slice(&line);
        let paths = vec![vec![Some(line.as_slice()); 5]];
        let never = |_: usize, _: usize, _: End| None;
        let off_line = |_: usize, _: usize, _: End, q: [f64; 2]| {
            let (i, _) = nearest(&hooked, q, 0)?;
            Some((hooked[i], Some(hooked.clone())))
        };
        let c = carry(
            &paths,
            &[
                (1, 0, End::Top, [50.0, 50.0]),
                (1, 4, End::Top, [20.0, 20.0]),
            ],
            &never,
            &off_line,
            10.0,
        );
        // Half way along the stem: the corner, not straight across [35, 35]
        let mid = c[&(1, 2, End::Top)];
        assert!(
            (mid.at[0] - 20.0).abs() < 1.0 && (mid.at[1] - 50.0).abs() < 1.0,
            "{mid:?}"
        );
        assert_eq!(mid.via, Some([20.0, 20.0]), "on the re-traced line");
        // A quarter: on the way up; 3/4: on the way left
        let q1 = c[&(1, 1, End::Top)].at;
        assert!(
            (q1[0] - 35.0).abs() < 1.0 && (q1[1] - 50.0).abs() < 1e-9,
            "{q1:?}"
        );
        let q3 = c[&(1, 3, End::Top)].at;
        assert!(
            (q3[0] - 20.0).abs() < 1e-9 && (q3[1] - 35.0).abs() < 1.0,
            "{q3:?}"
        );
    }

    use super::*;

    fn c(image: &str, seedling: usize, cut: End, x: f64) -> Correction {
        Correction {
            image: image.into(),
            seedling,
            cut,
            x,
            y: 1.0,
        }
    }

    #[test]
    fn set_replaces_and_remove_filters() {
        let mut k = Corrections::default();
        k.set(c("A", 1, End::Top, 1.0));
        k.set(c("A", 1, End::Bottom, 2.0));
        k.set(c("A", 2, End::Top, 3.0));
        k.set(c("B", 1, End::Top, 4.0));
        k.set(c("A", 1, End::Top, 5.0)); // replaces the first
        assert_eq!(k.corrections.len(), 4);
        assert_eq!(k.get("A", 1, End::Top), Some([1.0, 5.0]));
        // a single correction
        assert_eq!(k.remove(Some("A"), Some(1), Some(End::Bottom)), 1);
        // a whole frame [the extension is ignored]
        assert_eq!(k.remove(Some("A.tif"), None, None), 0, "another name");
        assert_eq!(k.remove(Some("A"), None, None), 2);
        assert_eq!(k.corrections, vec![c("B", 1, End::Top, 4.0)]);
        // all
        assert_eq!(k.remove(None, None, None), 1);
        assert!(k.corrections.is_empty());
    }

    #[test]
    fn retrace_follows_a_bent_top() {
        // A bright L: up from row 150 to row 50 at column 120, then left to
        // column 40. The detected line is only the vertical part.
        let mut g = Gray::new(200, 200);
        for y in 0..200 {
            for x in 0..200 {
                let dv = if x <= 120 {
                    (y as f64 - 50.0).abs()
                } else {
                    1e9
                };
                let dh = if y >= 50 {
                    (x as f64 - 120.0).abs()
                } else {
                    1e9
                };
                let horiz = if (40..=120).contains(&x) { dv } else { 1e9 };
                let vert = if (50..=150).contains(&y) { dh } else { 1e9 };
                let d = horiz.min(vert);
                g.d[y * 200 + x] = (100.0 * (-d * d / 8.0).exp()) as f32;
            }
        }
        let path: Vec<[f64; 2]> = (0..50).map(|i| [60.0 + 2.0 * i as f64, 120.0]).collect();
        let mut d = Detection {
            length: arc_len(&path),
            width: vec![5.0; 50],
            contrast: vec![1.0; 50],
            path,
            ext: 0,
            c: 1.0,
            w: 5.0,
            xres: 0.0,
            dx: 0.0,
            dy: 98.0,
            bg: 0.0,
            border: false,
            junction: Some(45),
            cotyledons: None,
            top_cut: None,
            bottom_cut: None,
            reject: String::new(),
            guided: false,
            suggestion: None,
        };
        // By way of guide points: only those beyond the end of the line are
        // on the way
        let mut by = d.clone();
        let guides = [[100.0, 135.0], [50.0, 100.0], [50.0, 70.0]];
        assert!(retrace_by(&g, &mut by, [50.0, 45.0], End::Top, &guides, 4.0));
        let off = |q| nearest(&by.path, q, 0).unwrap().1;
        let offs = guides.map(off);
        assert!(offs[0] > 12.0 && offs[1] < 2.0 && offs[2] < 2.0, "{offs:?}");
        assert_eq!(by.path.last(), d.path.last());
        assert!(retrace(&g, &mut d, [50.0, 45.0], End::Top));
        // starts at the point, runs along the row, then down the column
        assert!((d.path[0][0] - 50.0).abs() < 2.0 && (d.path[0][1] - 45.0).abs() < 2.0);
        let horiz = d.path.iter().take_while(|q| q[1] < 110.0).count();
        assert!(horiz > 25);
        assert!(d.path.iter().take(horiz).all(|q| (q[0] - 50.0).abs() < 3.0));
        assert_eq!(d.path.last().unwrap(), &[158.0, 120.0]);
        assert_eq!(
            (d.path.len(), d.width.len(), d.contrast.len()),
            (d.path.len(), d.path.len(), d.path.len())
        );
        // the junction still points at the same place
        assert_eq!(d.path[d.junction.unwrap()], [150.0, 120.0]);
    }

    #[test]
    fn round_trip_and_format() {
        let mut k = Corrections::default();
        k.set(c("DSC_0079", 14, End::Top, 1234.5));
        let s = serde_json::to_string(&k).unwrap();
        assert_eq!(
            s,
            r#"{"version":1,"corrections":[{"image":"DSC_0079","seedling":14,"cut":"top","x":1234.5,"y":1.0}]}"#
        );
        assert_eq!(serde_json::from_str::<Corrections>(&s).unwrap(), k);
    }

    #[test]
    fn guide_points() {
        let mut k = Corrections::default();
        k.set(c("DSC_0079", 14, End::Top, 1234.5));
        k.set_guides("DSC_0079", 14, &[[20.0, 10.0], [15.0, 11.5]]);
        k.set_guides("DSC_0078", 14, &[[1.0, 2.0]]);
        k.set_guides("DSC_0079", 14, &[[20.0, 10.5], [15.0, 11.5]]); // replaces
        assert_eq!(k.guides.len(), 3);
        assert_eq!(
            k.guide_points("DSC_0079", 14),
            [[20.0, 10.5], [15.0, 11.5]]
        );
        let s = serde_json::to_string(&k).unwrap();
        assert!(
            s.contains(r#""guides":[{"image":"DSC_0078","seedling":14,"x":2.0,"y":1.0},"#),
            "{s}"
        );
        assert_eq!(serde_json::from_str::<Corrections>(&s).unwrap(), k);
        // a line pulled counts as corrected; a cut filter keeps the points,
        // a whole photo or an empty list drops them
        assert!(k.corrected("DSC_0078", 14) && !k.corrected("DSC_0078", 15));
        assert_eq!(k.remove(Some("DSC_0079"), None, Some(End::Top)), 1);
        assert_eq!(k.remove(Some("DSC_0079"), None, None), 2);
        k.set_guides("DSC_0078", 14, &[]);
        assert!(k.guides.is_empty());
    }

    #[test]
    fn decisions_about_suggested_lines() {
        let mut k = Corrections::default();
        k.decide("DSC_0071", 29, Some(Decision::Ignore));
        k.decide("DSC_0061", 52, Some(Decision::Accept));
        k.decide("DSC_0071", 29, Some(Decision::Accept)); // replaces
        assert_eq!(k.decision("DSC_0071", 29), Some(Decision::Accept));
        assert_eq!(k.suggestions.len(), 2);
        let s = serde_json::to_string(&k).unwrap();
        assert!(
            s.contains(r#"{"image":"DSC_0061","seedling":52,"decision":"accept"}"#),
            "{s}"
        );
        assert_eq!(serde_json::from_str::<Corrections>(&s).unwrap(), k);
        // taken back
        k.decide("DSC_0071", 29, None);
        assert_eq!(k.decision("DSC_0071", 29), None);
        // a cut filter keeps the decisions, a whole seedling drops them
        assert_eq!(k.remove(None, Some(52), Some(End::Top)), 0);
        assert_eq!(k.remove(None, Some(52), None), 1);
        assert!(k.suggestions.is_empty());
    }
}
