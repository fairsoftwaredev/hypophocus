//! Following each hypocotyl through the frames, and numbering them.
//!
//! Frame by frame, kept detections are matched to the tracks so far by the
//! Hungarian method; the cost of a pair is the median distance between the
//! two midlines [upper 70 %, both ways]. Pairs further apart than
//! `max_shift_px` start new tracks. Tracks found in fewer than
//! `min_frames` of the frames are dropped. The rest are numbered in rows
//! from the top, left to right in each row, so the same images and
//! settings always give the same numbers.

use super::cuts::{nearest, End};
use super::detect::{arc_len, CutPoint, Detection};
use super::filters::nanmedian;

/// One seedling through the frames: its detection in each frame [None
/// where it was not found].
#[derive(Clone, Debug)]
pub struct Track {
    pub number: usize,
    pub frames: Vec<Option<Detection>>,
}

/// A cut point set by hand for a seedling [number], frame and end [row,
/// col], if any.
pub type Manual<'a> = dyn Fn(usize, usize, End) -> Option<[f64; 2]> + 'a;

/// A correction that could not be used: seedling number, frame, end, why.
pub type Skipped = (usize, usize, End, &'static str);

/// Where a correction cuts `d`: its point of `d.path` nearest to `p`, or
/// why it can't be used.
fn corrected(d: &Detection, p: [f64; 2], ppm: f64) -> Result<usize, &'static str> {
    match nearest(&d.path, p, 0) {
        Some((i, dist)) if dist <= ppm => Ok(i),
        _ => Err("too far from the midline [it lies on another seedling, or the line could not be re-traced to it]"),
    }
}

/// In how many frames an automatic cut must have been seen to be used: one
/// in `part` of those the seedling was found in, and at least 3 [or all of
/// them in an experiment of one or two photos].
fn enough_seen(t: &Track, part: usize) -> usize {
    3.min(t.frames.len()).max(t.counted() / part)
}

/// End every midline of a seedling where its hypocotyl meets the root.
/// The seed coat stays where it is on the agar, so the junction is the
/// median of where it was seen; each frame's midline is cut at its point
/// nearest to that [or at the frame's own junction when the line has moved
/// away from it]. Seedlings whose junction was seen in too few frames keep
/// their whole lines. A correction by hand replaces the cut in its frame
/// [also with `auto` off].
pub fn cut_at_junctions(
    tracks: &mut [Track],
    ppm: f64,
    auto: bool,
    manual: &Manual,
    skipped: &mut Vec<Skipped>,
) {
    for t in tracks {
        let seen: Vec<[f64; 2]> = t
            .frames
            .iter()
            .flatten()
            .filter(|d| !uncounted(d))
            .filter_map(|d| d.junction.map(|j| d.path[j]))
            .collect();
        let med = if auto && seen.len() >= enough_seen(t, 4) {
            Some([
                nanmedian(&seen.iter().map(|q| q[0]).collect::<Vec<_>>()),
                nanmedian(&seen.iter().map(|q| q[1]).collect::<Vec<_>>()),
            ])
        } else {
            None
        };
        for (f, slot) in t.frames.iter_mut().enumerate() {
            let Some(d) = slot else { continue };
            let n = d.path.len();
            // Automatic
            let k_auto = med.and_then(|med| {
                let from = d.ext + (n - d.ext) / 3;
                match nearest(&d.path, med, from) {
                    Some((i, dist)) if dist <= ppm => Some(i),
                    _ => d.junction,
                }
            });
            if auto {
                d.junction = k_auto;
            }
            let k_auto = k_auto.filter(|&k| k + 1 >= d.ext + 10 && k + 1 < n);
            // By hand
            let mut k = k_auto;
            let mut by_hand = false;
            if let Some(p) = manual(t.number, f, End::Bottom) {
                match corrected(d, p, ppm) {
                    Ok(i) if i + 1 >= d.ext + 10 => {
                        k = Some(i);
                        by_hand = true;
                    }
                    Ok(_) => skipped.push((t.number, f, End::Bottom, "too close to the apex")),
                    Err(why) => skipped.push((t.number, f, End::Bottom, why)),
                }
            }
            let Some(k) = k else { continue };
            d.bottom_cut = Some(CutPoint {
                at: d.path[k],
                auto: k_auto.map(|i| d.path[i]),
                corrected: by_hand,
                retraced: false,
                carried_from: None,
            });
            if k + 1 < n {
                d.path.truncate(k + 1);
                d.width.truncate(k + 1);
                d.contrast.truncate(k + 1);
                d.length = arc_len(&d.path);
            }
        }
    }
}

/// Start every midline of a seedling below its cotyledons: where they were
/// seen in that frame, or else so that as much hypocotyl is left as in the
/// frames around it [the median within 3 frames, or of all frames when none
/// is that close; measured from the base, which is fixed at the root-shoot
/// junction, because where the line's top starts varies from frame to
/// frame]. Seedlings whose cotyledons were seen in too few frames keep
/// their whole tops. A correction by hand replaces the cut in its frame
/// [also with `auto` off].
pub fn cut_at_cotyledons(
    tracks: &mut [Track],
    ppm: f64,
    auto: bool,
    manual: &Manual,
    skipped: &mut Vec<Skipped>,
) {
    const HALF_WINDOW: usize = 3;
    for t in tracks {
        let seen: Vec<Option<f64>> = t
            .frames
            .iter()
            .map(|d| {
                d.as_ref().filter(|d| !uncounted(d)).and_then(|d| {
                    d.cotyledons
                        .map(|k| arc_len(&d.path[k.min(d.path.len() - 1)..]))
                })
            })
            .collect();
        let all: Vec<f64> = seen.iter().flatten().copied().collect();
        let enough = auto && all.len() >= enough_seen(t, 3);
        let overall = if enough { nanmedian(&all) } else { f64::NAN };
        let nf = t.frames.len();
        for (f, slot) in t.frames.iter_mut().enumerate() {
            let Some(d) = slot else { continue };
            // Automatic
            let k_auto = if !enough {
                None
            } else {
                Some(match d.cotyledons {
                    // Seen in this frame: cut there
                    Some(k) => k,
                    None => {
                        let near: Vec<f64> = seen
                            [f.saturating_sub(HALF_WINDOW)..(f + HALF_WINDOW + 1).min(nf)]
                            .iter()
                            .flatten()
                            .copied()
                            .collect();
                        let keep = if near.is_empty() {
                            overall
                        } else {
                            nanmedian(&near)
                        };
                        // First point with at most `keep` of the line below it
                        let cut = d.length - keep;
                        let mut acc = 0.0;
                        let mut k = 0;
                        while k + 1 < d.path.len() && acc < cut {
                            let (a, b) = (d.path[k], d.path[k + 1]);
                            acc += ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                            k += 1;
                        }
                        k
                    }
                })
            }
            .filter(|&k| k > 0 && d.path.len() >= k + 10);
            if auto {
                d.cotyledons = None;
            }
            // By hand
            let mut k = k_auto;
            let mut by_hand = false;
            if let Some(p) = manual(t.number, f, End::Top) {
                match corrected(d, p, ppm) {
                    Ok(i) if d.path.len() >= i + 10 => {
                        k = Some(i);
                        by_hand = true;
                    }
                    Ok(_) => skipped.push((t.number, f, End::Top, "too close to the base")),
                    Err(why) => skipped.push((t.number, f, End::Top, why)),
                }
            }
            let Some(k) = k else { continue };
            d.top_cut = Some(CutPoint {
                at: d.path[k],
                auto: k_auto.map(|i| d.path[i]),
                corrected: by_hand,
                retraced: false,
                carried_from: None,
            });
            if k == 0 {
                continue;
            }
            d.path.drain(..k);
            d.width.drain(..k);
            d.contrast.drain(..k);
            d.ext = d.ext.saturating_sub(k);
            d.junction = d.junction.and_then(|j| j.checked_sub(k));
            d.length = arc_len(&d.path);
            d.cotyledons = Some(0);
        }
    }
}

/// A suggested line that does not count [open or ignored, see guided.rs]:
/// it is cut like the others, but plays no part in where the others are cut.
fn uncounted(d: &Detection) -> bool {
    d.suggestion.is_some_and(|s| !s.counts())
}

impl Track {
    pub fn found(&self) -> usize {
        self.frames.iter().filter(|f| f.is_some()).count()
    }

    /// Frames with a line that counts [not an open or ignored suggestion].
    fn counted(&self) -> usize {
        self.frames.iter().flatten().filter(|d| !uncounted(d)).count()
    }

    fn last(&self) -> &Detection {
        self.frames.iter().rev().flatten().next().unwrap()
    }

    /// Median apex position over the frames [row, col].
    pub fn apex(&self) -> [f64; 2] {
        let r: Vec<f64> = self.frames.iter().flatten().map(|d| d.path[0][0]).collect();
        let c: Vec<f64> = self.frames.iter().flatten().map(|d| d.path[0][1]).collect();
        [super::filters::nanmedian(&r), super::filters::nanmedian(&c)]
    }
}

/// Median of the distances from the first 70 % of `q` to the nearest
/// point of `p` [points every pixel or so: a plain search is fast enough].
pub(crate) fn one_way(p: &[[f64; 2]], q: &[[f64; 2]]) -> f64 {
    let k = ((0.7 * q.len() as f64) as usize).max(5).min(q.len());
    let d: Vec<f64> = q[..k]
        .iter()
        .map(|a| {
            p.iter()
                .map(|b| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2))
                .fold(f64::INFINITY, f64::min)
                .sqrt()
        })
        .collect();
    super::filters::nanmedian(&d)
}

pub fn path_distance(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    0.5 * (one_way(a, b) + one_way(b, a))
}

/// Minimum-cost assignment of rows to columns [Hungarian method, rows <=
/// columns after padding]; returns the column of each row.
pub fn hungarian(cost: &[Vec<f64>]) -> Vec<usize> {
    let n = cost.len();
    if n == 0 {
        return Vec::new();
    }
    let m = cost[0].len();
    let sz = n.max(m);
    // padded rows and columns cost the same, so they change nothing
    let c = |i: usize, j: usize| if i < n && j < m { cost[i][j] } else { 1e6 };
    // Potentials method [e-maxx], 1-based
    let inf = f64::INFINITY;
    let mut u = vec![0.0; sz + 1];
    let mut v = vec![0.0; sz + 1];
    let mut p = vec![0usize; sz + 1];
    let mut way = vec![0usize; sz + 1];
    for i in 1..=sz {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; sz + 1];
        let mut used = vec![false; sz + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = inf;
            let mut j1 = 0;
            for j in 1..=sz {
                if !used[j] {
                    let cur = c(i0 - 1, j - 1) - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=sz {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut out = vec![usize::MAX; n];
    for j in 1..=sz {
        if p[j] >= 1 && p[j] <= n {
            out[p[j] - 1] = j - 1;
        }
    }
    out
}

/// Which line [column] each track [row] gets, if any: the pairs closer
/// than `max_shift` with the smallest total distance. Every pair further
/// apart counts as `max_shift`, the same as no match, so two bad pairs
/// never win over one good one [they did: a seedling lost its line, 0.2
/// px away, to a track 195 px away, and a twin track grew from it].
pub fn assign(cost: &[Vec<f64>], max_shift: f64) -> Vec<Option<usize>> {
    let capped: Vec<Vec<f64>> = cost
        .iter()
        .map(|r| r.iter().map(|&c| c.min(max_shift)).collect())
        .collect();
    hungarian(&capped)
        .into_iter()
        .enumerate()
        .map(|(i, j)| cost[i].get(j).is_some_and(|&c| c < max_shift).then_some(j))
        .collect()
}

/// Link the kept detections of all frames into numbered tracks.
pub fn track(mut frames: Vec<Vec<Detection>>, max_shift: f64, min_frames: f64) -> Vec<Track> {
    let need = needed(frames.len(), min_frames);
    for dets in &mut frames {
        dets.retain(|d| d.reject.is_empty());
    }
    let mut tracks = link(frames, max_shift);
    tracks.retain(|t| t.found() >= need);
    number(&mut tracks);
    tracks
}

/// In how many of `nf` frames a seedling must be found.
fn needed(nf: usize, min_frames: f64) -> usize {
    (min_frames * nf as f64).ceil().max(1.0) as usize
}

/// Lines that look like seedlings and are none of `tracks`: seen in enough
/// frames, at least half as long as a typical seedling, but in too many of
/// them too faint [`min_contrast`] or wider than tall. To be told about:
/// they may be seedlings.
pub fn left_out(
    frames: &[Vec<Detection>],
    tracks: &[Track],
    max_shift: f64,
    min_frames: f64,
) -> Vec<Track> {
    let maybe = |d: &&Detection| {
        d.reject.is_empty() || d.reject.split(',').all(|w| w == "contrast" || w == "horizontal")
    };
    let maybe: Vec<Vec<Detection>> = frames
        .iter()
        .map(|dets| dets.iter().filter(maybe).cloned().collect())
        .collect();
    let length = |t: &Track| {
        nanmedian(&t.frames.iter().flatten().map(|d| d.length).collect::<Vec<_>>())
    };
    let typical = nanmedian(&tracks.iter().map(length).collect::<Vec<_>>());
    let need = needed(frames.len(), min_frames);
    let mut out = link(maybe, max_shift);
    out.retain(|t| {
        // A seedling's own line in at least one frame: not another one
        let known = tracks.iter().any(|o| {
            (t.frames.iter().zip(&o.frames)).any(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => path_distance(&a.path, &b.path) < max_shift,
                _ => false,
            })
        });
        t.found() >= need && !known && !(length(t) < 0.5 * typical)
    });
    number(&mut out);
    out
}

/// The detections of each frame joined to tracks.
fn link(frames: Vec<Vec<Detection>>, max_shift: f64) -> Vec<Track> {
    let nf = frames.len();
    let mut tracks: Vec<Track> = Vec::new();
    for (f, dets) in frames.into_iter().enumerate() {
        let mut used = vec![false; dets.len()];
        if !tracks.is_empty() && !dets.is_empty() {
            let cost: Vec<Vec<f64>> = tracks
                .iter()
                .map(|t| {
                    let a = &t.last().path;
                    dets.iter()
                        .map(|d| {
                            if (a[0][1] - d.path[0][1]).abs() > 150.0
                                || (a[0][0] - d.path[0][0]).abs() > 200.0
                            {
                                1e3
                            } else {
                                path_distance(a, &d.path)
                            }
                        })
                        .collect()
                })
                .collect();
            for (i, j) in assign(&cost, max_shift).into_iter().enumerate() {
                if let Some(j) = j {
                    tracks[i].frames[f] = Some(dets[j].clone());
                    used[j] = true;
                }
            }
        }
        for (j, d) in dets.into_iter().enumerate() {
            if !used[j] {
                let mut fr = vec![None; nf];
                fr[f] = Some(d);
                tracks.push(Track {
                    number: 0,
                    frames: fr,
                });
            }
        }
    }
    tracks
}

/// Number the tracks in rows from the top, left to right in each row. A
/// new row starts where the apex height jumps by more than half the median
/// midline length.
fn number(tracks: &mut Vec<Track>) {
    if tracks.is_empty() {
        return;
    }
    let lens: Vec<f64> = tracks
        .iter()
        .flat_map(|t| t.frames.iter().flatten().map(|d| d.length))
        .collect();
    let gap = 0.5 * super::filters::nanmedian(&lens);
    let mut keyed: Vec<([f64; 2], Track)> = tracks.drain(..).map(|t| (t.apex(), t)).collect();
    keyed.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let mut row = 0usize;
    let mut rows = Vec::with_capacity(keyed.len());
    for i in 0..keyed.len() {
        if i > 0 && keyed[i].0[0] - keyed[i - 1].0[0] > gap {
            row += 1;
        }
        rows.push(row);
    }
    let mut all: Vec<(usize, f64, Track)> = keyed
        .into_iter()
        .zip(rows)
        .map(|((a, t), r)| (r, a[1], t))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for (k, (_, _, mut t)) in all.into_iter().enumerate() {
        t.number = k + 1;
        tracks.push(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_line_is_not_given_away_for_two_far_ones() {
        // track 0 is 0.2 px from line 0; track 1 only 195 px from it;
        // line 1 is far from both
        let cost = vec![vec![0.2, 268.0], vec![195.0, 1e3]];
        assert_eq!(assign(&cost, 20.0), vec![Some(0), None]);
        // more tracks than lines, and more lines than tracks
        let cost = vec![vec![3.0], vec![1e3], vec![0.5]];
        assert_eq!(assign(&cost, 20.0), vec![None, None, Some(0)]);
        let cost = vec![vec![25.0, 4.0, 1e3]];
        assert_eq!(assign(&cost, 20.0), vec![Some(1)]);
    }

    /// A track of `nf` frames, each a straight vertical line of 100
    /// points [apex first, a point per pixel] with no cut found.
    fn straight(nf: usize) -> Track {
        let path: Vec<[f64; 2]> = (0..100).map(|i| [i as f64, 50.0]).collect();
        let d = Detection {
            length: arc_len(&path),
            width: vec![5.0; 100],
            contrast: vec![1.0; 100],
            path,
            ext: 0,
            c: 1.0,
            w: 5.0,
            xres: 0.0,
            dx: 0.0,
            dy: 99.0,
            bg: 0.0,
            border: false,
            junction: None,
            cotyledons: None,
            top_cut: None,
            bottom_cut: None,
            reject: String::new(),
            guided: false,
            suggestion: None,
        };
        Track {
            number: 1,
            frames: vec![Some(d); nf],
        }
    }

    #[test]
    fn corrections_cut_only_their_frame() {
        let mut t = vec![straight(3)];
        // frame 1: top at row 20, bottom at row 80 [3 px off the line];
        // frame 2: a point far from the line
        let manual = |n: usize, f: usize, e: End| match (n, f, e) {
            (1, 1, End::Top) => Some([20.0, 52.0]),
            (1, 1, End::Bottom) => Some([80.0, 47.0]),
            (1, 2, End::Top) => Some([50.0, 90.0]),
            _ => None,
        };
        let mut skipped = Vec::new();
        cut_at_junctions(&mut t, 30.0, true, &manual, &mut skipped);
        cut_at_cotyledons(&mut t, 30.0, true, &manual, &mut skipped);
        let f = &t[0].frames;
        // untouched frames keep the whole line
        assert_eq!(f[0].as_ref().unwrap().path.len(), 100);
        assert!(f[0].as_ref().unwrap().top_cut.is_none());
        // the corrected frame: rows 20 to 80
        let d = f[1].as_ref().unwrap();
        assert_eq!(d.path.first().unwrap()[0], 20.0);
        assert_eq!(d.path.last().unwrap()[0], 80.0);
        let top = d.top_cut.unwrap();
        assert!(top.corrected && top.auto.is_none() && top.at == [20.0, 50.0]);
        assert!(d.bottom_cut.unwrap().corrected);
        // the far point is skipped
        assert_eq!(skipped.len(), 1);
        assert_eq!((skipped[0].0, skipped[0].1, skipped[0].2), (1, 2, End::Top));
        assert_eq!(f[2].as_ref().unwrap().path.len(), 100);
    }

    #[test]
    fn corrections_apply_with_automatic_cuts_off() {
        let mut t = vec![straight(1)];
        let manual = |_: usize, _: usize, e: End| (e == End::Top).then_some([30.0, 50.0]);
        let mut skipped = Vec::new();
        cut_at_junctions(&mut t, 30.0, false, &manual, &mut skipped);
        cut_at_cotyledons(&mut t, 30.0, false, &manual, &mut skipped);
        let d = t[0].frames[0].as_ref().unwrap();
        assert_eq!(d.path.len(), 70);
        assert!(d.bottom_cut.is_none());
        assert!(skipped.is_empty());
    }

    #[test]
    fn hungarian_small() {
        let c = vec![
            vec![4.0, 1.0, 3.0],
            vec![2.0, 0.0, 5.0],
            vec![3.0, 2.0, 2.0],
        ];
        assert_eq!(hungarian(&c), vec![1, 0, 2]);
        // more columns than rows
        let c = vec![vec![5.0, 1.0, 9.0]];
        assert_eq!(hungarian(&c), vec![1]);
        // more rows than columns: one row unassigned
        let c = vec![vec![1.0], vec![0.5]];
        let a = hungarian(&c);
        assert_eq!(a[1], 0);
        assert!(a[0] >= 1);
    }
}
