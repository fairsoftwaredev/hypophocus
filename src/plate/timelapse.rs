//! `timelapse/` in the output folder: an animated GIF per seedling
//! [`seedling_<n>.gif`] and per group [`group_<name>.gif`, up to 3
//! seedlings a row], with the seedling number and hour
//! [`plot.timelapse_labels`]. In a folder each:
//! - `plain/`: the plants only;
//! - `midline/`, if asked for [`plot.timelapse_midlines`]: with the
//!   analysed midline and cut points;
//! - `curvature/`, if asked for [`plot.timelapse_curvature`]: with the
//!   midline as a line `plot.timelapse_curvature_mm` wide in the colours of
//!   the curvature maps, and with labels their scale.

use super::output::{midline, overview_colour, BROWN, CYAN, ORANGE, RED, WHITE, YELLOW};
use super::{Clip, PlateConfig, PlateResult};
use crate::bending::curvature_along;
use crate::plot::{diverging, Picture};
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::path::Path;

/// Time each photo is shown [1/100 s]; the last one longer.
const DELAY: u16 = 25;
const LAST_DELAY: u16 = 150;
/// Seedlings in a row of a group's timelapse.
const PER_ROW: usize = 3;
/// Highest group timelapse [pixels; scaled down beyond].
const GROUP_HEIGHT: usize = 1200;
/// The same with the curvature, whose colours get lost in a small picture.
const GROUP_HEIGHT_CURVATURE: usize = 2400;
/// Grey levels in the palette; the rest are the drawing colours.
const GREYS: usize = 128;
const ACCENTS: [[u8; 3]; 5] = [RED, ORANGE, BROWN, YELLOW, CYAN];

/// An RGB picture: width, height, pixels row by row.
type Rgb = (usize, usize, Vec<[u8; 3]>);

/// What is drawn on the plants.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Midline,
    Curvature,
}

impl Kind {
    fn folder(self) -> &'static str {
        match self {
            Kind::Plain => "plain",
            Kind::Midline => "midline",
            Kind::Curvature => "curvature",
        }
    }

    /// Those to write.
    fn wanted(cfg: &PlateConfig) -> Vec<Kind> {
        let mut v = vec![Kind::Plain];
        if cfg.plot.timelapse_midlines {
            v.push(Kind::Midline);
        }
        if cfg.plot.timelapse_curvature && cfg.bending.curvature {
            v.push(Kind::Curvature);
        }
        v
    }
}

/// The colour of curvature `v`, as in the maps.
fn curvature_colour(v: f64, [lo, hi]: [f64; 2]) -> [u8; 3] {
    diverging((v - lo) / (hi - lo))
}

/// Seedling `k` in frame `f` on its clip, with what `kind` draws,
/// `title` on top [none: empty] after a square of its
/// group's colour [`swatch`].
fn seedling_frame(
    cfg: &PlateConfig,
    r: &PlateResult,
    k: usize,
    c: &Clip,
    f: usize,
    title: &str,
    fit: &str,
    swatch: Option<[u8; 3]>,
    kind: Kind,
) -> Result<Rgb> {
    let mut pic = Picture::new(c.w, c.h)?;
    if !c.frames[f].is_empty() {
        pic.grey(0, 0, c.w, c.h, &c.frames[f]);
    }
    let at = |q: [f64; 2]| ((q[1] - c.x0) * c.scale, (q[0] - c.y0) * c.scale);
    match r.tracks[k].frames[f].as_ref() {
        _ if kind == Kind::Plain => {}
        Some(d) if kind == Kind::Curvature => {
            let ppm = cfg.detection.pix_per_mm;
            let base_up: Vec<[f64; 2]> = d.path.iter().rev().map(|q| [q[1], q[0]]).collect();
            // None: too short to have a curvature
            let line = curvature_along(&base_up, &cfg.bending, ppm).unwrap_or_default();
            let pts: Vec<([f64; 2], [u8; 3])> = line
                .iter()
                .map(|&([x, y], v)| {
                    let (x, y) = at([y, x]);
                    ([x, y], curvature_colour(v, cfg.plot.curvature_range))
                })
                .collect();
            // Wide enough to see its colours
            let width = (cfg.plot.timelapse_curvature_mm * ppm * c.scale).max(2.0);
            pic.band(&pts, width, 1.0);
        }
        Some(d) => {
            let pts: Vec<[f64; 2]> = d
                .path
                .iter()
                .map(|&q| {
                    let (x, y) = at(q);
                    [x, y]
                })
                .collect();
            let c = overview_colour(cfg, &r.uses[k], r.tracks[k].number);
            midline(&mut pic, &pts, 2.0, c, None);
            for cut in [d.top_cut, d.bottom_cut].iter().flatten() {
                if cut.carried_from.is_some() {
                    pic.ring(at(cut.at), 3.5, 1.5, CYAN);
                } else if cut.corrected {
                    pic.dot(at(cut.at), 3.5, CYAN);
                } else {
                    pic.dot(at(cut.at), 2.5, WHITE);
                }
            }
        }
        None => pic.label("not found", 6.0, c.h as f64 - 24.0, 16.0, WHITE),
    }
    if !title.is_empty() {
        heading(&mut pic, title, fit, swatch, 18.0, YELLOW);
    }
    let (w, h) = pic.size();
    Ok((w, h, pic.pixels().to_vec()))
}

/// Smallest text of a heading before it goes on two lines.
const MIN_TEXT: f32 = 12.0;

/// `text` at the top left, after a square of colour `swatch` as high as
/// the letters with their rim. Smaller where the picture is narrow [down
/// to MIN_TEXT], and then on two lines, split at the last double space
/// [e.g. "14" and "hour 14"]; sized for `fit` [the longest of the
/// headings of a GIF, so that they all look the same]. The height it
/// takes [to its rim's bottom].
fn heading(
    pic: &mut Picture,
    text: &str,
    fit: &str,
    swatch: Option<[u8; 3]>,
    size: f32,
    c: [u8; 3],
) -> usize {
    const TOP: f64 = 4.0;
    let w = pic.size().0 as f64;
    let room = |pic: &Picture, size: f32| {
        let x = match swatch {
            Some(_) => 6.0 + pic.cap_height(size).round() + 4.0 + 8.0,
            None => 6.0,
        };
        (x, w - x - 4.0)
    };
    let mut size = size;
    while size > MIN_TEXT && pic.text_width(fit, size) > room(pic, size).1 {
        size -= 1.0;
    }
    let lines: Vec<&str> = match text.rsplit_once("  ") {
        Some((a, b)) if pic.text_width(fit, size) > room(pic, size).1 => {
            vec![a.trim(), b.trim()]
        }
        _ => vec![text],
    };
    let cap = pic.cap_height(size);
    let (x, _) = room(pic, size);
    if let Some(sc) = swatch {
        // Over the letters and their rim of 2 pixels
        let side = cap.round() as usize + 4;
        square(pic, 6, (TOP - 2.0) as usize, side, sc);
    }
    for (i, l) in lines.iter().enumerate() {
        pic.label(l, x, TOP + i as f64 * (cap + 8.0), size, c);
    }
    (TOP + lines.len() as f64 * (cap + 8.0) - 6.0).ceil() as usize
}

/// A square of colour `c` with a white rim [seen on black too].
pub(super) fn square(pic: &mut Picture, x: usize, y: usize, size: usize, c: [u8; 3]) {
    pic.rect(x, y, size, size, WHITE);
    pic.rect(x + 1, y + 1, size - 2, size - 2, c);
}

/// The drawing colours of a GIF: the usual ones, a group's colour
/// [`extra`], white.
fn accents(extra: Option<[u8; 3]>) -> Vec<[u8; 3]> {
    let mut v = ACCENTS.to_vec();
    v.extend(extra);
    v.push(WHITE);
    v
}

/// The palette index of a pixel: a grey level, or the nearest drawing
/// colour [`acc`, white aside] where it is coloured.
fn index(p: [u8; 3], acc: &[[u8; 3]]) -> u8 {
    let (mx, mn) = (p.iter().max().unwrap(), p.iter().min().unwrap());
    if mx - mn < 40 {
        let v = (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
        return ((v * (GREYS as u32 - 1) + 127) / 255) as u8;
    }
    let d = |c: [u8; 3]| {
        (0..3)
            .map(|i| (p[i] as i32 - c[i] as i32).pow(2))
            .sum::<i32>()
    };
    let k = (0..acc.len() - 1).min_by_key(|&k| d(acc[k])).unwrap();
    (GREYS + k) as u8
}

/// The drawing colours of a curvature GIF: its scale, also darker for the
/// edge of the line, and the text's, a group's colour and white.
fn curvature_accents(extra: Option<[u8; 3]>) -> Vec<[u8; 3]> {
    const STEPS: usize = 31;
    let dark = |c: [u8; 3], f: f64| c.map(|v| (v as f64 * f).round() as u8);
    let scale = (0..STEPS).map(|i| diverging(i as f64 / (STEPS - 1) as f64));
    let mut v: Vec<[u8; 3]> = (scale.chain([YELLOW]))
        .flat_map(|c| [1.0, 0.65, 0.35].map(|f| dark(c, f)))
        .collect();
    v.extend(extra);
    v.push(WHITE);
    v
}

/// The palette index of a pixel of a curvature GIF, whose pale colours
/// count: the nearest of all, grey ones as in the others.
fn nearest(p: [u8; 3], pal: &[u8]) -> u8 {
    if p[0] == p[1] && p[1] == p[2] {
        return index(p, &[]);
    }
    let d = |c: &[u8]| {
        (0..3)
            .map(|i| (p[i] as i32 - c[i] as i32).pow(2))
            .sum::<i32>()
    };
    let k = pal.chunks(3).enumerate().min_by_key(|(_, c)| d(c));
    k.map_or(0, |(k, _)| k as u8)
}

fn palette(acc: &[[u8; 3]]) -> Vec<u8> {
    let mut pal = Vec::with_capacity(3 * (GREYS + acc.len()));
    for i in 0..GREYS {
        let v = (i * 255 / (GREYS - 1)) as u8;
        pal.extend_from_slice(&[v, v, v]);
    }
    for c in acc {
        pal.extend_from_slice(c);
    }
    pal
}

/// Write the frames as a GIF, `extra`: a group's colour in them.
fn save_gif(path: &Path, frames: &[Rgb], extra: Option<[u8; 3]>, kind: Kind) -> Result<()> {
    let (w, h) = (frames[0].0, frames[0].1);
    let file = std::io::BufWriter::new(
        std::fs::File::create(path)
            .with_context(|| format!("could not write {}", path.display()))?,
    );
    let curved = kind == Kind::Curvature;
    let acc = if curved {
        curvature_accents(extra)
    } else {
        accents(extra)
    };
    let pal = palette(&acc);
    let mut enc = gif::Encoder::new(file, w as u16, h as u16, &pal)?;
    enc.set_repeat(gif::Repeat::Infinite)?;
    for (i, (fw, fh, px)) in frames.iter().enumerate() {
        let buf: Vec<u8> = if curved {
            px.iter().map(|&p| nearest(p, &pal)).collect()
        } else {
            px.iter().map(|&p| index(p, &acc)).collect()
        };
        let mut fr = gif::Frame::from_indexed_pixels(*fw as u16, *fh as u16, buf, None);
        fr.delay = if i + 1 == frames.len() {
            LAST_DELAY
        } else {
            DELAY
        };
        enc.write_frame(&fr)?;
    }
    Ok(())
}

/// Smaller by a whole factor: each pixel the mean of `k` x `k`.
fn shrink((w, h, px): Rgb, k: usize) -> Rgb {
    if k <= 1 {
        return (w, h, px);
    }
    let (nw, nh) = (w / k, h / k);
    let mut out = vec![[0u8; 3]; nw * nh];
    for y in 0..nh {
        for x in 0..nw {
            let mut s = [0u32; 3];
            for dy in 0..k {
                for dx in 0..k {
                    let p = px[(y * k + dy) * w + x * k + dx];
                    (0..3).for_each(|i| s[i] += p[i] as u32);
                }
            }
            let n = (k * k) as u32;
            out[y * nw + x] = [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8];
        }
    }
    (nw, nh, out)
}

/// The picture with the scale of the curvature colours on its right.
fn with_scale((w, h, px): Rgb, range: [f64; 2]) -> Result<Rgb> {
    const SIZE: f32 = 14.0;
    const BAR: usize = 12;
    const UNIT: &str = "deg/mm";
    let [lo, hi] = range;
    let mut marks = vec![(hi, 0.0), (lo, 1.0)];
    if lo < 0.0 && hi > 0.0 {
        marks.push((0.0, hi / (hi - lo)));
    }
    let name = |v: f64| {
        let s = crate::plot::label(v);
        if v > 0.0 {
            format!("+{s}")
        } else {
            s
        }
    };
    let probe = Picture::new(1, 1)?;
    let cap = probe.cap_height(SIZE);
    let widest = marks
        .iter()
        .map(|m| BAR as f64 + 6.0 + probe.text_width(&name(m.0), SIZE))
        .fold(probe.text_width(UNIT, SIZE), f64::max);
    let side = widest.ceil() as usize + 14;
    let mut pic = Picture::new(side, h)?;
    let (x, y) = (8usize, 12usize);
    let bar = h.saturating_sub(y + 34).clamp(1, 160);
    for i in 0..bar {
        let t = 1.0 - i as f64 / (bar - 1).max(1) as f64;
        if y + i < h {
            pic.rect(x, y + i, BAR, 1, diverging(t));
        }
    }
    for (i, &(v, t)) in marks.iter().enumerate() {
        let my = t * (bar - 1) as f64;
        // 0 only where it does not cover the ends
        if i == 2 && my.min(bar as f64 - my) < cap + 6.0 {
            continue;
        }
        let tx = (x + BAR) as f64 + 6.0;
        pic.label(&name(v), tx, y as f64 + my - cap / 2.0, SIZE, WHITE);
    }
    pic.label(UNIT, x as f64, (y + bar) as f64 + 12.0, SIZE, WHITE);
    let mut out = Vec::with_capacity((w + side) * h);
    for r in 0..h {
        out.extend_from_slice(&px[r * w..(r + 1) * w]);
        out.extend_from_slice(&pic.pixels()[r * side..(r + 1) * side]);
    }
    Ok((w + side, h, out))
}

/// File name part of a group name: letters, digits, '-' and '_'.
fn file_part(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn write(cfg: &PlateConfig, r: &PlateResult, dir: &Path) -> Result<()> {
    if !r.clips.iter().any(|c| c.is_some()) {
        return Ok(());
    }
    for kind in Kind::wanted(cfg) {
        let td = dir.join("timelapse").join(kind.folder());
        std::fs::create_dir_all(&td)?;
        write_kind(cfg, r, &td, kind)?;
    }
    Ok(())
}

fn write_kind(cfg: &PlateConfig, r: &PlateResult, td: &Path, kind: Kind) -> Result<()> {
    let hpf = cfg.data.hours_per_frame;
    let nf = r.frames.len();
    let hour = |f: usize| crate::plot::label(f as f64 * hpf);
    let labels = cfg.plot.timelapse_labels;
    let finish = |p: Rgb| {
        if labels && kind == Kind::Curvature {
            with_scale(p, cfg.plot.curvature_range)
        } else {
            Ok(p)
        }
    };
    let digits = r
        .tracks
        .iter()
        .map(|t| t.number)
        .max()
        .unwrap_or(1)
        .to_string()
        .len();
    // Seedlings, left out automatically ones only when in a group
    let wanted: Vec<usize> = (0..r.tracks.len())
        .filter(|&k| r.clips[k].is_some())
        .filter(|&k| {
            !matches!(r.uses[k], super::Use::Dropped(_))
                || cfg.groups.of(r.tracks[k].number).is_some()
        })
        .collect();
    wanted.par_iter().try_for_each(|&k| -> Result<()> {
        let c = r.clips[k].as_ref().unwrap();
        let n = r.tracks[k].number;
        let swatch = cfg.groups.of(n).map(|g| cfg.group_colour(g));
        let fit = format!("{n}  hour {}", hour(nf - 1));
        let frames = (0..nf)
            .map(|f| {
                let title = if labels {
                    format!("{n}  hour {}", hour(f))
                } else {
                    String::new()
                };
                finish(seedling_frame(
                    cfg, r, k, c, f, &title, &fit, swatch, kind,
                )?)
            })
            .collect::<Result<Vec<_>>>()?;
        save_gif(
            &td.join(format!("seedling_{n:0digits$}.gif")),
            &frames,
            swatch,
            kind,
        )
    })?;
    // Groups: the seedlings side by side, up to PER_ROW a row
    for (name, members) in &cfg.groups.0 {
        let gc = cfg.group_colour(name);
        let ks: Vec<usize> = members
            .iter()
            .filter_map(|&n| r.tracks.iter().position(|t| t.number == n))
            .filter(|&k| r.clips[k].is_some())
            .collect();
        if ks.is_empty() {
            continue;
        }
        let gap = 4;
        let cw = ks
            .iter()
            .map(|&k| r.clips[k].as_ref().unwrap().w)
            .max()
            .unwrap();
        let ch = ks
            .iter()
            .map(|&k| r.clips[k].as_ref().unwrap().h)
            .max()
            .unwrap();
        let cols = ks.len().min(PER_ROW);
        let rows = ks.len().div_ceil(PER_ROW);
        let w = cols * cw + (cols - 1) * gap;
        // The group's name and hour on top: as high as it takes with the
        // longest hour [the last], at least 28
        let header = |f: usize| format!("{name}   hour {}", hour(f));
        let head = if labels {
            let mut probe = Picture::new(w, 120)?;
            heading(
                &mut probe,
                &header(nf - 1),
                &header(nf - 1),
                Some(gc),
                20.0,
                WHITE,
            )
            .max(24)
                + 4
        } else {
            0
        };
        let h = head + rows * ch + (rows - 1) * gap;
        let k_shrink = h.div_ceil(match kind {
            Kind::Curvature => GROUP_HEIGHT_CURVATURE,
            _ => GROUP_HEIGHT,
        });
        let frames = (0..nf)
            .into_par_iter()
            .map(|f| -> Result<Rgb> {
                let mut px = vec![[0u8; 3]; w * h];
                for (i, &k) in ks.iter().enumerate() {
                    let c = r.clips[k].as_ref().unwrap();
                    let title = if labels {
                        r.tracks[k].number.to_string()
                    } else {
                        String::new()
                    };
                    let (tw, th, tp) =
                        seedling_frame(cfg, r, k, c, f, &title, &title, None, kind)?;
                    let x0 = (i % PER_ROW) * (cw + gap) + (cw - tw) / 2;
                    let y0 = head + (i / PER_ROW) * (ch + gap) + (ch - th) / 2;
                    for y in 0..th {
                        px[(y0 + y) * w + x0..(y0 + y) * w + x0 + tw]
                            .copy_from_slice(&tp[y * tw..(y + 1) * tw]);
                    }
                }
                if labels {
                    let mut pic = Picture::new(w, head)?;
                    heading(&mut pic, &header(f), &header(nf - 1), Some(gc), 20.0, WHITE);
                    px[..w * head].copy_from_slice(pic.pixels());
                }
                finish(shrink((w, h, px), k_shrink))
            })
            .collect::<Result<Vec<_>>>()?;
        save_gif(
            &td.join(format!("group_{}.gif", file_part(name))),
            &frames,
            Some(gc),
            kind,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_and_index() {
        let acc = accents(None);
        assert!(palette(&acc).len() <= 3 * 256);
        assert_eq!(index([0, 0, 0], &acc), 0);
        assert_eq!(index([255, 255, 255], &acc), (GREYS - 1) as u8);
        assert_eq!(index([230, 50, 45], &acc), GREYS as u8, "red");
        assert_eq!(index([10, 210, 250], &acc), (GREYS + 4) as u8, "cyan");
        // A group's colour is kept as it is
        let acc = accents(Some([204, 121, 167]));
        let i = index([204, 121, 167], &acc) as usize - GREYS;
        assert_eq!(acc[i], [204, 121, 167]);
        assert_eq!(*acc.last().unwrap(), WHITE);
        let (w, h, px) = shrink(
            (
                4,
                2,
                vec![
                    [100, 0, 0],
                    [200, 0, 0],
                    [0; 3],
                    [0; 3],
                    [100, 0, 0],
                    [200, 0, 0],
                    [0; 3],
                    [0; 3],
                ],
            ),
            2,
        );
        assert_eq!((w, h), (2, 1));
        assert_eq!(px[0], [150, 0, 0]);
        assert_eq!(file_part("Col 0/a"), "Col_0_a");
    }

    #[test]
    fn which_gifs() {
        let names = |s: &str| {
            let c = PlateConfig::parse(s).unwrap();
            Kind::wanted(&c).iter().map(|k| k.folder()).collect::<Vec<_>>()
        };
        assert_eq!(names(""), ["plain"]);
        let both = "[plot]\ntimelapse_midlines = true\ntimelapse_curvature = true\n";
        assert_eq!(names(both), ["plain", "midline", "curvature"]);
        // Not where the curvature is not measured
        assert_eq!(
            names(&format!("{both}[bending]\ncurvature = false\n")),
            ["plain", "midline"]
        );
        for w in ["0.0", "-1.0", "nan", "inf"] {
            let s = format!("[plot]\ntimelapse_curvature_mm = {w}\n");
            assert!(PlateConfig::parse(&s).is_err(), "{w}");
        }
    }

    #[test]
    fn curvature_colours_are_kept() {
        let pal = palette(&curvature_accents(Some([204, 121, 167])));
        assert!(pal.len() <= 3 * 256);
        let kept = |c: [u8; 3]| {
            let i = 3 * nearest(c, &pal) as usize;
            (0..3).map(|k| c[k].abs_diff(pal[i + k])).max().unwrap()
        };
        // Also the pale ones, which the other GIFs would make grey
        for i in 0..=100 {
            let c = curvature_colour(-60.0 + 1.2 * i as f64, [-60.0, 60.0]);
            assert!(kept(c) <= 9, "{i}: {c:?} {}", kept(c));
        }
        assert_eq!(kept([204, 121, 167]), 0);
        assert_eq!(kept(YELLOW), 0);
        assert!(kept([77, 77, 77]) <= 1);
    }

    #[test]
    fn scale_on_the_right() {
        let grey = |w: usize, h: usize| (w, h, vec![[50u8; 3]; w * h]);
        for h in [20, 60, 360] {
            for range in [[-60.0, 60.0], [0.0, 60.0], [-1.0, 100.0]] {
                let (w, h2, px) = with_scale(grey(30, h), range).unwrap();
                assert!(h2 == h && w > 60 && px.len() == w * h);
                assert_eq!(px[29], [50; 3]);
            }
        }
        // Strongest positive curvature on top
        let (w, _, px) = with_scale(grey(30, 360), [-60.0, 60.0]).unwrap();
        assert_eq!(px[12 * w + 30 + 10], diverging(1.0));
        assert_eq!(px[171 * w + 30 + 10], diverging(0.0));
    }

    #[test]
    fn headings_fit_narrow_clips() {
        let t = "14  hour 23";
        // Wide: one line, the square as high as the letters with their rim
        let mut pic = Picture::new(300, 60).unwrap();
        let one = heading(&mut pic, t, t, Some([0, 158, 115]), 18.0, YELLOW);
        let cap = pic.cap_height(18.0);
        let px = pic.pixels();
        let green: Vec<usize> = (0..60)
            .filter(|&y| px[y * 300 + 10] == [0, 158, 115])
            .collect();
        let (top, bottom) = (green[0] as f64 - 1.0, *green.last().unwrap() as f64 + 2.0);
        assert!((top - 2.0).abs() < 1.0 && (bottom - (4.0 + cap + 2.0)).abs() <= 1.5);
        // Narrower: smaller; too narrow for that: two lines, nothing cut
        let mut pic = Picture::new(110, 60).unwrap();
        let smaller = heading(&mut pic, t, t, Some([0, 158, 115]), 18.0, YELLOW);
        assert!(smaller < one, "one line, smaller: {smaller} {one}");
        let mut pic = Picture::new(60, 60).unwrap();
        let two = heading(&mut pic, t, t, Some([0, 158, 115]), 18.0, YELLOW);
        assert!(two > one + 8, "{one} {two}");
        assert!(pic.text_width("hour 23", MIN_TEXT) <= 60.0 - 6.0 - 4.0);
    }
}
