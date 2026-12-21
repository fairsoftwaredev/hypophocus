//! Guided search: finding a seedling again in the photos where the
//! detection missed it.
//!
//! The detection looks at each photo on its own. Where it misses a
//! seedling [too faint there, run into a stripe, joined to something
//! else, broken in two], the seedling's track has a gap. The guided search
//! looks for it again in that photo, along its midline in the neighbouring
//! photo [the one before or after]:
//!
//! 1. That line, 1 mm longer at the apex [the seedling may have grown]
//!    and at the base as long as the seedling's usual line [the line
//!    may be only part of the stem, where the detection found only part
//!    of it], is moved by the shift [up to `max_shift_px`] that puts it best on a
//!    bright line.
//! 2. It is moved onto the middle of the stem as in the detection
//!    [detect::refine], which also measures width and contrast along it.
//! 3. Its ends are cut back to where the contrast is the seedling's
//!    [stem, not agar].
//! 4. It is kept only when it runs along a stem all the way: at least
//!    `MIN_SUPPORTED` of its points with at least `MIN_CONTRAST` of the
//!    seedling's own contrast, at least `MIN_LENGTH` as long as the
//!    line it was found from, that line within `max_shift_px` of it, and not
//!    on another seedling's line.
//!
//! The seedling's own contrast is measured relative to each photo [its
//! median over the photo's kept lines], since the photos of a series may
//! differ in exposure: on Sarah's series the first photo is darker and
//! every stem has about half the contrast it has later.
//!
//! Gaps are filled a photo at a time, so a gap of several photos is
//! followed step by step: backwards from the photo after it, and forwards
//! from the photo before only where the seedling is not known later or
//! the search backwards stopped. Nothing is made up: a photo where the
//! stem can't be seen stays a gap. Lines found this way are drawn and
//! analysed like detected ones; [`Detection::guided`] only records it
//! [cuts.json, seedlings.csv].
//!
//! Lines the detection found only in part [shorter than `PARTIAL` of the
//! seedling's usual line: e.g. only the upper part of the stem, where the
//! lower part runs next to the seed coat, or the middle, where the stem
//! is fainter for a moment] are completed the same way [`complete`]: the
//! search runs from a neighbouring photo where the line is whole, and its
//! line replaces the part when it is at least 1 mm longer and runs along
//! it. Else the part stays as it was. An end of the part that the search
//! goes past by less than `KEEP_MM` stays where the detection put it: the
//! part ended there, not short of a missing piece [the search may run on
//! past the apex into the agar, by the 1 mm it was lengthened there]. A
//! completed line stops 0.5 mm before another seedling's line [lengthened
//! at the base, it may run on along the root onto the seedling below;
//! fragments don't count, they may be bits of its own seed coat].
//!
//! Where the search can't confirm the seedling, [`suggest`] places a
//! suggested line instead: the line from the neighbouring photo, moved to
//! where it fits best. It counts in the analysis only once the user
//! accepts it or corrects one of its cut points; the user can also ignore
//! it [no data point for that seedling and photo]. The decisions are kept
//! with the cut corrections [cuts::Decision].

use rayon::prelude::*;

use super::detect::{
    arc_len, cotyledons, junction, measure, refine, smooth_path, tangents, Detection,
};
use super::filters::{destripe, nanmedian, Gray};
use super::track::{one_way, path_distance, Track};
use super::PlateParams;

/// What became of a suggested line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Not decided yet: left out of the analysis
    Open,
    /// Accepted by the user: counted
    Accepted,
    /// A cut point corrected by the user: counted
    Fixed,
    /// The seedling is not in this photo [the user]: left out
    Ignored,
}

impl State {
    /// Whether the line counts in the analysis.
    pub fn counts(self) -> bool {
        matches!(self, State::Accepted | State::Fixed)
    }

    /// The name used in cuts.json.
    pub fn name(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Accepted => "accepted",
            State::Fixed => "fixed",
            State::Ignored => "ignored",
        }
    }
}

/// Least contrast of a point on a line found by the guided search, as a
/// fraction of the seedling's contrast expected in that photo.
pub const MIN_CONTRAST: f64 = 0.5;
/// Least share of the line's points with at least `MIN_CONTRAST`.
pub const MIN_SUPPORTED: f64 = 0.8;
/// Least length, as a fraction of the line it was found from.
pub const MIN_LENGTH: f64 = 0.7;
/// Shorter than this share of the seedling's usual line: found only in
/// part.
pub const PARTIAL: f64 = 0.6;
/// How far a line found only in part may lie from the completed one
/// [median, mm]: it must run along it.
const ALONG_MM: f64 = 0.5;
/// How far the search may go past an end of a line found only in part
/// before that end counts as missing [mm]; less, and the end found by the
/// detection is kept.
const KEEP_MM: f64 = 1.5;
/// How far the line from the neighbouring photo is lengthened at the apex
/// before the search [mm].
const GROWTH_MM: f64 = 1.0;
/// Distance beside the line where the background is sampled when
/// shifting [pixels].
const SIDE: f64 = 10.0;

/// The shift [rows, cols] within `max_shift` that puts `path` best on a
/// bright line in `g`: the largest mean of the brightness on the line
/// minus beside it. Also whether that one stands out clearly from the
/// other shifts [more than 4 robust spreads above their median]: where no
/// stem is seen, the best shift is chance.
fn best_shift(g: &Gray, path: &[[f64; 2]], max_shift: f64) -> ([f64; 2], bool) {
    let t = tangents(path);
    let pts: Vec<([f64; 2], [f64; 2])> = path
        .iter()
        .zip(&t)
        .step_by(3)
        .map(|(p, d)| (*p, [-d[1], d[0]]))
        .collect();
    let score = |s: [f64; 2]| -> f64 {
        pts.iter()
            .map(|(p, n)| {
                let (r, c) = (p[0] + s[0], p[1] + s[1]);
                g.bilinear(r, c)
                    - 0.5
                        * (g.bilinear(r + SIDE * n[0], c + SIDE * n[1])
                            + g.bilinear(r - SIDE * n[0], c - SIDE * n[1]))
            })
            .sum()
    };
    let m = max_shift.max(0.0).floor() as i64;
    let mut best = ([0.0, 0.0], f64::NEG_INFINITY);
    let mut all = Vec::new();
    let look = |s: [f64; 2], best: &mut ([f64; 2], f64), all: &mut Vec<f64>| {
        if s[0].hypot(s[1]) <= max_shift {
            let v = score(s);
            all.push(v);
            if v > best.1 {
                *best = (s, v);
            }
        }
    };
    for dy in (-m..=m).step_by(2) {
        for dx in (-m..=m).step_by(2) {
            look([dy as f64, dx as f64], &mut best, &mut all);
        }
    }
    let med = nanmedian(&all);
    let mad = 1.4826 * nanmedian(&all.iter().map(|v| (v - med).abs()).collect::<Vec<_>>());
    let clear = best.1 > med + 4.0 * mad;
    let c = best.0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            look([c[0] + dy as f64, c[1] + dx as f64], &mut best, &mut Vec::new());
        }
    }
    (best.0, clear)
}

/// `path` [apex first] lengthened at the apex by `len` pixels, straight on
/// along its top 1 mm, a point per pixel [at the base: reverse it before
/// and after].
fn lengthen(path: &[[f64; 2]], len: f64, ppm: f64) -> Vec<[f64; 2]> {
    let n = path.len();
    if n < 2 || len <= 0.0 {
        return path.to_vec();
    }
    // Direction of the top 1 mm, towards the apex
    let mut k = 1;
    while k + 1 < n && arc_len(&path[..=k]) < ppm {
        k += 1;
    }
    let d = [path[0][0] - path[k][0], path[0][1] - path[k][1]];
    let l = d[0].hypot(d[1]);
    if l <= 0.0 {
        return path.to_vec();
    }
    let d = [d[0] / l, d[1] / l];
    let steps = len.round() as usize;
    let mut out: Vec<[f64; 2]> = (1..=steps)
        .rev()
        .map(|s| [path[0][0] + s as f64 * d[0], path[0][1] + s as f64 * d[1]])
        .collect();
    out.extend_from_slice(path);
    out
}

/// The first index from which most of the next points [12 of 15] reach
/// `thr`, walking from the start.
fn first_supported(ct: &[f64], thr: f64) -> Option<usize> {
    const RUN: usize = 15;
    const NEED: usize = 12;
    if ct.len() < RUN {
        return None;
    }
    (0..=ct.len() - RUN).find(|&i| ct[i..i + RUN].iter().filter(|&&v| v >= thr).count() >= NEED)
}

/// Look for the seedling of `prior` [its line in a neighbouring photo] in
/// the destriped photo `g`. `c_ref` is the contrast expected of the
/// seedling in this photo, `usual` the usual length of its line [pixels,
/// before cutting]. None when it is not found as described in the
/// module docs.
pub fn search(
    g: &Gray,
    prior: &Detection,
    c_ref: f64,
    usual: f64,
    p: &PlateParams,
    max_shift: f64,
) -> Option<Detection> {
    if prior.path.len() < 15 || !(c_ref > 0.0) {
        return None;
    }
    let ppm = p.pix_per_mm;
    let more = (usual - arc_len(&prior.path)).max(0.0) + GROWTH_MM * ppm;
    let mut start: Vec<[f64; 2]> = prior.path.iter().rev().copied().collect();
    start = lengthen(&start, more, ppm);
    start.reverse();
    let start = lengthen(&start, GROWTH_MM * ppm, ppm);
    let (s, _) = best_shift(g, &start, max_shift);
    let moved: Vec<[f64; 2]> = start.iter().map(|q| [q[0] + s[0], q[1] + s[1]]).collect();
    let (pa, wd, ct) = refine(g, &smooth_path(&moved, 3.0));
    let thr = MIN_CONTRAST * c_ref;
    let a = first_supported(&ct, thr)?;
    let rev: Vec<f64> = ct.iter().rev().copied().collect();
    let b = ct.len() - 1 - first_supported(&rev, thr)?;
    if b < a + 15 {
        return None;
    }
    let (pa, wd, ct) = (pa[a..=b].to_vec(), wd[a..=b].to_vec(), ct[a..=b].to_vec());
    let supported = ct.iter().filter(|&&v| v >= thr).count() as f64 / ct.len() as f64;
    if supported < MIN_SUPPORTED
        || arc_len(&pa) < MIN_LENGTH * arc_len(&prior.path)
        || one_way(&pa, &prior.path) > max_shift
    {
        return None;
    }
    let mut d = measure(pa, 0, wd, ct);
    d.junction = junction(&d.path, &d.width, 0, p.pix_per_mm);
    d.cotyledons = cotyledons(g, &d.path, &d.width, &d.contrast, 0, p.pix_per_mm);
    d.guided = true;
    Some(d)
}

/// A suggested line for the seedling of `prior` [its line in a
/// neighbouring photo] in the destriped photo `g`: that line moved to where
/// it fits best and onto the stem as far as one is seen [not moved where
/// no stem stands out]. None for a line
/// too short to place.
pub fn place(g: &Gray, prior: &Detection, p: &PlateParams, max_shift: f64) -> Option<Detection> {
    if prior.path.len() < 15 {
        return None;
    }
    let (s, clear) = best_shift(g, &prior.path, max_shift);
    let n = prior.path.len();
    let (pa, wd, ct) = if clear {
        // A stem stands out: moved there, and onto its middle [unless the
        // refined line wanders off]
        let moved: Vec<[f64; 2]> = prior
            .path
            .iter()
            .map(|q| [q[0] + s[0], q[1] + s[1]])
            .collect();
        let moved = smooth_path(&moved, 3.0);
        let (pa, wd, ct) = refine(g, &moved);
        if one_way(&pa, &moved) <= 0.5 * max_shift {
            (pa, wd, ct)
        } else {
            (moved, vec![f64::NAN; n], vec![f64::NAN; n])
        }
    } else {
        // No stem stands out: where it was in the neighbouring photo
        (prior.path.clone(), vec![f64::NAN; n], vec![f64::NAN; n])
    };
    let mut d = measure(pa, 0, wd, ct);
    d.junction = junction(&d.path, &d.width, 0, p.pix_per_mm);
    d.cotyledons = cotyledons(g, &d.path, &d.width, &d.contrast, 0, p.pix_per_mm);
    d.guided = true;
    d.suggestion = Some(State::Open);
    Some(d)
}

/// Suggested lines for the gaps of `tracks` the guided search left
/// [`fill` first]: from the photo after, else from the photo before, a
/// photo at a time as in `fill`. `load(f)` gives photo `f`. Returns the
/// gaps given one [track index, frame].
pub fn suggest(
    tracks: &mut [Track],
    load: &(dyn Fn(usize) -> anyhow::Result<Gray> + Sync),
    p: &PlateParams,
    max_shift: f64,
) -> anyhow::Result<Vec<(usize, usize)>> {
    use std::collections::{BTreeMap, HashSet};
    let mut placed = Vec::new();
    let mut tried: HashSet<(usize, usize)> = HashSet::new();
    loop {
        let mut todo: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, t) in tracks.iter().enumerate() {
            let nf = t.frames.len();
            for f in 0..nf {
                if t.frames[f].is_some() || tried.contains(&(i, f)) {
                    continue;
                }
                let pick = if f + 1 < nf && t.frames[f + 1].is_some() {
                    Some(f + 1)
                } else if f > 0 && t.frames[f - 1].is_some() {
                    Some(f - 1)
                } else {
                    None
                };
                if let Some(n) = pick {
                    todo.entry(f).or_default().push((i, n));
                }
            }
        }
        if todo.is_empty() {
            break;
        }
        for (f, gaps) in todo {
            let g = destripe(&load(f)?, 2001, 8);
            let found: Vec<Option<Detection>> = gaps
                .par_iter()
                .map(|&(i, n)| place(&g, tracks[i].frames[n].as_ref()?, p, max_shift))
                .collect();
            for ((i, _), d) in gaps.into_iter().zip(found) {
                tried.insert((i, f));
                if let Some(d) = d {
                    tracks[i].frames[f] = Some(d);
                    placed.push((i, f));
                }
            }
        }
    }
    placed.sort_unstable();
    Ok(placed)
}

/// Each seedling's usual line length [detected lines, before cutting;
/// pixels] and its contrast relative to its photos' [`frame_c`].
fn norms(tracks: &[Track], frame_c: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let usual = tracks
        .iter()
        .map(|t| {
            nanmedian(
                &t.frames
                    .iter()
                    .flatten()
                    .filter(|d| !d.guided)
                    .map(|d| arc_len(&d.path))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let rel = tracks
        .iter()
        .map(|t| {
            nanmedian(
                &t.frames
                    .iter()
                    .enumerate()
                    .filter_map(|(f, d)| Some((f, d.as_ref()?)))
                    .filter(|(_, d)| !d.guided)
                    .map(|(f, d)| d.c / frame_c.get(f).copied().unwrap_or(f64::NAN))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    (usual, rel)
}

/// Whether `d`, a line of seedling `t`, lies on another seedling's line in
/// photo `f` [within `max_shift`].
fn taken(tracks: &[Track], i: usize, f: usize, d: &Detection, max_shift: f64) -> bool {
    tracks.iter().enumerate().any(|(j, t)| {
        j != i
            && t.frames[f]
                .as_ref()
                .is_some_and(|o| path_distance(&d.path, &o.path) <= max_shift)
    })
}

/// `d` [the search's line for a line found only in part, `had`] with
/// the ends of `had` kept where `d` only goes a little past them [less
/// than `KEEP_MM`]: `d` cut there, measured again in `g`.
fn keep_ends(g: &Gray, d: Detection, had: &Detection, p: &PlateParams) -> Detection {
    let ppm = p.pix_per_mm;
    let nearest = |q: [f64; 2]| -> (usize, f64) {
        d.path
            .iter()
            .enumerate()
            .map(|(k, r)| (k, (r[0] - q[0]).hypot(r[1] - q[1])))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, f64::INFINITY))
    };
    let n = d.path.len();
    let (ka, da) = nearest(had.path[0]);
    let (kb, db) = nearest(had.path[had.path.len() - 1]);
    let near = ALONG_MM * ppm;
    let a = if da <= near && arc_len(&d.path[..=ka]) < KEEP_MM * ppm { ka } else { 0 };
    let b = if db <= near && arc_len(&d.path[kb..]) < KEEP_MM * ppm { kb } else { n - 1 };
    if (a, b) == (0, n - 1) || b < a + 15 {
        return d;
    }
    cut_to(g, &d, a, b, p)
}

/// The points `a..=b` of the guided line `d`, measured again in `g`.
fn cut_to(g: &Gray, d: &Detection, a: usize, b: usize, p: &PlateParams) -> Detection {
    let ppm = p.pix_per_mm;
    let mut e = measure(
        d.path[a..=b].to_vec(),
        0,
        d.width[a..=b].to_vec(),
        d.contrast[a..=b].to_vec(),
    );
    e.junction = junction(&e.path, &e.width, 0, ppm);
    e.cotyledons = cotyledons(g, &e.path, &e.width, &e.contrast, 0, ppm);
    e.guided = true;
    e
}

/// The guided line `d` for track `i` in photo `f` cut back to its longest
/// run of points clear of the other seedlings' lines there [farther than
/// `ALONG_MM`; lines at least `long` pixels long, so not fragments, which
/// may be bits of this seedling's own seed coat]: lengthened at the base,
/// it may run on along the root and onto the seedling below. None when
/// under 15 points are left.
fn clear_of_others(
    g: &Gray,
    d: Detection,
    tracks: &[Track],
    i: usize,
    f: usize,
    long: f64,
    p: &PlateParams,
) -> Option<Detection> {
    let near = ALONG_MM * p.pix_per_mm;
    let others: Vec<&Detection> = tracks
        .iter()
        .enumerate()
        .filter(|&(j, _)| j != i)
        .filter_map(|(_, t)| t.frames.get(f)?.as_ref())
        .filter(|o| arc_len(&o.path) >= long)
        .collect();
    let clear: Vec<bool> = d
        .path
        .iter()
        .map(|q| {
            !others.iter().any(|o| {
                o.path
                    .iter()
                    .any(|r| (r[0] - q[0]).abs() <= near && (r[0] - q[0]).hypot(r[1] - q[1]) <= near)
            })
        })
        .collect();
    if clear.iter().all(|&c| c) {
        return Some(d);
    }
    // Longest run of clear points [a, b]
    let (mut best, mut start) = (None::<(usize, usize)>, None::<usize>);
    for (k, &c) in clear.iter().chain([false].iter()).enumerate() {
        match (c, start) {
            (true, None) => start = Some(k),
            (false, Some(a)) => {
                if best.is_none_or(|(x, y)| k - a > y - x + 1) {
                    best = Some((a, k - 1));
                }
                start = None;
            }
            _ => {}
        }
    }
    let (a, b) = best?;
    (b >= a + 15).then(|| cut_to(g, &d, a, b, p))
}

/// Complete the lines of `tracks` the detection found only in part
/// [shorter than `PARTIAL` of the seedling's usual line], by the guided
/// search from a neighbouring photo where the line is whole [the photo
/// after first, as in `fill`; a photo at a time, so a run of such photos
/// is followed step by step]. A completed line replaces the part when it
/// is at least 1 mm longer and runs along it [`ALONG_MM`]. Returns the
/// lines completed [track index, frame].
pub fn complete(
    tracks: &mut [Track],
    load: &(dyn Fn(usize) -> anyhow::Result<Gray> + Sync),
    frame_c: &[f64],
    p: &PlateParams,
    max_shift: f64,
) -> anyhow::Result<Vec<(usize, usize)>> {
    use std::collections::{BTreeMap, HashSet};
    let (usual, rel) = norms(tracks, frame_c);
    let part = |i: usize, d: &Detection| arc_len(&d.path) < PARTIAL * usual[i];
    // Half the plate's typical line: shorter ones are fragments
    let long = 0.5 * nanmedian(&usual);
    let mut done = Vec::new();
    // Tried from a neighbour without success [track, frame, neighbour]
    let mut tried: HashSet<(usize, usize, usize)> = HashSet::new();
    loop {
        let mut todo: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, t) in tracks.iter().enumerate() {
            let nf = t.frames.len();
            let whole = |n: usize, f: usize| {
                t.frames[n].as_ref().is_some_and(|d| !part(i, d) && d.suggestion.is_none())
                    && !tried.contains(&(i, f, n))
            };
            for f in 0..nf {
                let Some(d) = &t.frames[f] else { continue };
                if !part(i, d) || d.suggestion.is_some() {
                    continue;
                }
                let pick = if f + 1 < nf && whole(f + 1, f) {
                    Some(f + 1)
                } else if f > 0 && whole(f - 1, f) {
                    Some(f - 1)
                } else {
                    None
                };
                if let Some(n) = pick {
                    todo.entry(f).or_default().push((i, n));
                }
            }
        }
        if todo.is_empty() {
            break;
        }
        for (f, list) in todo {
            let g = destripe(&load(f)?, 2001, 8);
            let found: Vec<Option<Detection>> = list
                .par_iter()
                .map(|&(i, n)| {
                    let prior = tracks[i].frames[n].as_ref()?;
                    let had = tracks[i].frames[f].as_ref()?;
                    let c = rel[i] * frame_c.get(f).copied().unwrap_or(f64::NAN);
                    let d = search(&g, prior, c, usual[i], p, max_shift)?;
                    let d = keep_ends(&g, d, had, p);
                    let d = clear_of_others(&g, d, tracks, i, f, long, p)?;
                    // Longer, and along the part found
                    (arc_len(&d.path) >= arc_len(&had.path) + p.pix_per_mm
                        && one_way(&d.path, &had.path) <= ALONG_MM * p.pix_per_mm)
                        .then_some(d)
                })
                .collect();
            for ((i, n), d) in list.into_iter().zip(found) {
                match d {
                    Some(d) if !taken(tracks, i, f, &d, max_shift) => {
                        tracks[i].frames[f] = Some(d);
                        done.push((i, f));
                    }
                    _ => {
                        tried.insert((i, f, n));
                    }
                }
            }
        }
    }
    done.sort_unstable();
    Ok(done)
}

/// Fill the gaps of `tracks` by the guided search; `load(f)` gives photo
/// `f`, `frame_c[f]` its contrast level [median contrast of its kept
/// lines]. Returns the gaps filled [track index, frame].
pub fn fill(
    tracks: &mut [Track],
    load: &(dyn Fn(usize) -> anyhow::Result<Gray> + Sync),
    frame_c: &[f64],
    p: &PlateParams,
    max_shift: f64,
) -> anyhow::Result<Vec<(usize, usize)>> {
    use std::collections::{BTreeMap, HashSet};
    let (usual, rel) = norms(tracks, frame_c);
    let mut filled = Vec::new();
    // Gaps tried from a neighbour without success [track, frame, neighbour]
    let mut tried: HashSet<(usize, usize, usize)> = HashSet::new();
    loop {
        // The gaps next to a photo where the seedling is known, by photo.
        // Searched backwards, from the photo after [the seedling is longer
        // there: its line is only cut back to where the stem ends]; from
        // the photo before only where that can't be done: the seedling is
        // not known in any later photo [lost until the end], or the
        // search backwards stopped before reaching this photo
        let mut todo: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, t) in tracks.iter().enumerate() {
            let nf = t.frames.len();
            let known = |n: usize, f: usize| t.frames[n].is_some() && !tried.contains(&(i, f, n));
            for f in 0..nf {
                if t.frames[f].is_some() {
                    continue;
                }
                let later = (f + 1..nf).find(|&k| t.frames[k].is_some());
                let stopped = later.is_none_or(|k| tried.contains(&(i, k - 1, k)));
                let pick = if f + 1 < nf && known(f + 1, f) {
                    Some(f + 1)
                } else if f > 0 && stopped && known(f - 1, f) {
                    Some(f - 1)
                } else {
                    None
                };
                if let Some(n) = pick {
                    todo.entry(f).or_default().push((i, n));
                }
            }
        }
        if todo.is_empty() {
            break;
        }
        for (f, gaps) in todo {
            let g = destripe(&load(f)?, 2001, 8);
            let found: Vec<Option<Detection>> = gaps
                .par_iter()
                .map(|&(i, n)| {
                    let prior = tracks[i].frames[n].as_ref()?;
                    let c = rel[i] * frame_c.get(f).copied().unwrap_or(f64::NAN);
                    search(&g, prior, c, usual[i], p, max_shift)
                })
                .collect();
            for ((i, n), d) in gaps.into_iter().zip(found) {
                // Not on another seedling's line in this photo
                match d {
                    Some(d) if !taken(tracks, i, f, &d, max_shift) => {
                        tracks[i].frames[f] = Some(d);
                        filled.push((i, f));
                    }
                    _ => {
                        tried.insert((i, f, n));
                    }
                }
            }
        }
    }
    filled.sort_unstable();
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark photo with a bright vertical stem [8 px wide] at column `col`,
    /// rows `top` to `bottom`, and a little noise.
    fn photo(col: f64, top: usize, bottom: usize) -> Gray {
        let (w, h) = (300, 600);
        let mut g = Gray::new(w, h);
        let mut seed = 12345u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let noise = ((seed >> 16) % 100) as f32 / 100.0;
                let on = (top..=bottom).contains(&y) && (x as f64 - col).abs() <= 4.0;
                g.d[y * w + x] = 10.0 + noise + if on { 40.0 } else { 0.0 };
            }
        }
        g
    }

    fn line(col: f64, top: usize, bottom: usize) -> Detection {
        let path: Vec<[f64; 2]> = (top..=bottom).map(|r| [r as f64, col]).collect();
        let n = path.len();
        let mut d = measure(path, 0, vec![8.0; n], vec![40.0; n]);
        d.c = 40.0;
        d
    }

    fn params() -> PlateParams {
        PlateParams {
            pix_per_mm: 30.0,
            ..Default::default()
        }
    }

    #[test]
    fn finds_a_moved_and_grown_stem() {
        // Detected at col 140, rows 200..500; in this photo at col 152,
        // grown 20 px at the apex
        let g = photo(152.0, 180, 500);
        let d = search(&g, &line(140.0, 200, 500), 40.0, 300.0, &params(), 20.0).expect("found");
        assert!(d.guided);
        let cols: Vec<f64> = d.path.iter().map(|q| q[1]).collect();
        assert!(
            (nanmedian(&cols) - 152.0).abs() < 2.0,
            "col {}",
            nanmedian(&cols)
        );
        assert!((d.path[0][0] - 180.0).abs() < 8.0, "apex {:?}", d.path[0]);
        assert!((d.path[d.path.len() - 1][0] - 500.0).abs() < 8.0);
    }

    #[test]
    fn nothing_where_the_stem_cant_be_seen() {
        let g = photo(152.0, 0, 0);
        assert!(search(&g, &line(140.0, 200, 500), 40.0, 300.0, &params(), 20.0).is_none());
    }

    #[test]
    fn completes_a_line_from_part_of_the_stem() {
        // Only the upper half was detected next door [rows 200..350]; the
        // stem runs to row 500, as the seedling's usual line
        let g = photo(150.0, 200, 500);
        let d = search(&g, &line(140.0, 200, 350), 40.0, 300.0, &params(), 20.0).expect("found");
        assert!((d.path[0][0] - 200.0).abs() < 8.0, "apex {:?}", d.path[0]);
        let base = d.path[d.path.len() - 1];
        assert!((base[0] - 500.0).abs() < 8.0, "base {base:?}");
    }

    #[test]
    fn nothing_beyond_the_largest_shift() {
        let g = photo(200.0, 200, 500);
        assert!(search(&g, &line(140.0, 200, 500), 40.0, 300.0, &params(), 20.0).is_none());
    }

    #[test]
    fn fills_a_gap_of_two_photos_step_by_step() {
        let photos = [
            photo(140.0, 200, 500),
            photo(146.0, 196, 500),
            photo(152.0, 192, 500),
            photo(158.0, 188, 500),
        ];
        let mut t = vec![Track {
            number: 1,
            frames: vec![
                Some(line(140.0, 200, 500)),
                None,
                None,
                Some(line(158.0, 188, 500)),
            ],
        }];
        let load = |f: usize| Ok(photos[f].clone());
        let filled = fill(&mut t, &load, &[40.0; 4], &params(), 20.0).unwrap();
        assert_eq!(filled, vec![(0, 1), (0, 2)]);
        assert!(t[0].frames.iter().all(|d| d.is_some()));
        assert!(t[0].frames[1].as_ref().unwrap().guided);
    }

    #[test]
    fn forwards_only_where_backwards_stops() {
        // Photo 2 shows no stem: backwards from photo 3 stops there, so
        // photo 1 is searched forwards from photo 0; the end of the series
        // [photo 5] only forwards
        let photos = [
            photo(140.0, 200, 500),
            photo(146.0, 196, 500),
            photo(152.0, 0, 0),
            photo(158.0, 188, 500),
            photo(160.0, 186, 500),
            photo(162.0, 184, 500),
        ];
        let mut t = vec![Track {
            number: 1,
            frames: vec![
                Some(line(140.0, 200, 500)),
                None,
                None,
                Some(line(158.0, 188, 500)),
                Some(line(160.0, 186, 500)),
                None,
            ],
        }];
        let load = |f: usize| Ok(photos[f].clone());
        let filled = fill(&mut t, &load, &[40.0; 6], &params(), 20.0).unwrap();
        assert_eq!(filled, vec![(0, 1), (0, 5)]);
        assert!(t[0].frames[2].is_none());
        // The gap left gets a suggested line, from the photo after
        let placed = suggest(&mut t, &load, &params(), 20.0).unwrap();
        assert_eq!(placed, vec![(0, 2)]);
        let d = t[0].frames[2].as_ref().unwrap();
        assert_eq!(d.suggestion, Some(State::Open));
        assert!(!d.suggestion.unwrap().counts());
        let cols: Vec<f64> = d.path.iter().map(|q| q[1]).collect();
        assert!((nanmedian(&cols) - 158.0).abs() < 3.0, "col {}", nanmedian(&cols));
    }

    #[test]
    fn completes_lines_found_only_in_part() {
        // The stem runs from row 200 to 500 in every photo; the detection
        // found only its upper part in photo 1 and its middle in photo 4
        let photos: Vec<Gray> = (0..5).map(|_| photo(150.0, 200, 500)).collect();
        let mut t = vec![Track {
            number: 1,
            frames: vec![
                Some(line(150.0, 200, 500)),
                Some(line(150.0, 200, 330)),
                Some(line(150.0, 200, 500)),
                Some(line(150.0, 200, 500)),
                Some(line(150.0, 280, 400)),
            ],
        }];
        let load = |f: usize| Ok(photos[f].clone());
        let done = complete(&mut t, &load, &[40.0; 5], &params(), 20.0).unwrap();
        assert_eq!(done, vec![(0, 1), (0, 4)]);
        for f in [1, 4] {
            let d = t[0].frames[f].as_ref().unwrap();
            assert!(d.guided);
            let (a, b) = (d.path[0], d.path[d.path.len() - 1]);
            assert!((a[0] - 200.0).abs() < 8.0, "photo {f}: apex {a:?}");
            assert!((b[0] - 500.0).abs() < 8.0, "photo {f}: base {b:?}");
        }
    }

    #[test]
    fn a_part_stays_where_no_more_stem_is_seen() {
        // Photo 1 shows only the upper part of the stem
        let photos = [
            photo(150.0, 200, 500),
            photo(150.0, 200, 330),
            photo(150.0, 200, 500),
            photo(150.0, 200, 500),
        ];
        let mut t = vec![Track {
            number: 1,
            frames: vec![
                Some(line(150.0, 200, 500)),
                Some(line(150.0, 200, 330)),
                Some(line(150.0, 200, 500)),
                Some(line(150.0, 200, 500)),
            ],
        }];
        let load = |f: usize| Ok(photos[f].clone());
        let done = complete(&mut t, &load, &[40.0; 4], &params(), 20.0).unwrap();
        assert!(done.is_empty());
        let d = t[0].frames[1].as_ref().unwrap();
        assert!(!d.guided);
        assert_eq!(d.path.len(), 131);
    }

    #[test]
    fn keeps_the_end_the_detection_found() {
        // The search ran 15 px [0.5 mm] past the apex the detection found:
        // cut back there; the base it added stays
        let g = photo(150.0, 200, 500);
        let had = line(150.0, 200, 330);
        let d = keep_ends(&g, line(150.0, 185, 500), &had, &params());
        assert_eq!(d.path[0][0], 200.0);
        assert_eq!(d.path[d.path.len() - 1][0], 500.0);
        assert!(d.guided);
        // 100 px [3.3 mm] past it: a missing piece, kept
        let d = keep_ends(&g, line(150.0, 100, 500), &had, &params());
        assert_eq!(d.path[0][0], 100.0);
    }

    #[test]
    fn stops_before_the_seedling_below() {
        // Completed down to row 450, over the line of a seedling starting
        // at row 330 below it: cut back to 0.5 mm [15 px] above that one
        let g = photo(150.0, 100, 550);
        let t = vec![
            Track {
                number: 1,
                frames: vec![Some(line(150.0, 100, 200))],
            },
            Track {
                number: 2,
                frames: vec![Some(line(150.0, 330, 550))],
            },
        ];
        let d = clear_of_others(&g, line(150.0, 100, 450), &t, 0, 0, 100.0, &params()).unwrap();
        assert_eq!(d.path[0][0], 100.0);
        assert_eq!(d.path[d.path.len() - 1][0], 314.0);
        // A fragment [shorter than `long`] doesn't count
        let d = clear_of_others(&g, line(150.0, 100, 450), &t, 0, 0, 300.0, &params()).unwrap();
        assert_eq!(d.path[d.path.len() - 1][0], 450.0);
    }
}
