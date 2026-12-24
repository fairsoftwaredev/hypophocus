//! Files `hypophocus run` writes. Into the folder of the settings file
//! [`configuration/` in the app], next to `settings.toml` and
//! `cut_corrections.json`:
//!
//! - `cuts.json`: every cut point per seedling and frame [super::cuts]
//! - `midlines.json`: every seedling's midline per frame [x, y pixels,
//!   base to apex]
//!
//! Into the results folder [`data.output`]:
//!
//! - `raw_data/`: every table, and `results.json` [settings and all
//!   numbers]
//!   - `seedlings.csv`: each seedling's number, use and reason, frames
//!     found, window of its growth measurement
//!   - `lengths.csv`: length of the detected midline per frame [mm; the
//!     stem as found, not always the whole hypocotyl]
//!   - growth: `velocity.csv`, `regr.csv` [a row per distance from the
//!     apex: mean, standard error, count, then each analysed seedling],
//!     `regr_map.csv` [a row per distance, a column per time window];
//!     with groups `regr_map_<group>.csv`
//!   - bending: `tip_angle.csv`, `tip_angle_relative.csv`,
//!     `curvature.csv`, `curvature_sem.csv`; with groups
//!     `curvature_<group>.csv`, `curvature_<group>_sem.csv`
//!   - fits: `fits.csv` [a row per analysed seedling], `velocity_fit.csv`,
//!     `regr_fit.csv`, `tip_angle_fit.csv` [the fitted curves]; with groups
//!     `groups.csv`, `groups_velocity.csv`, `groups_regr.csv`,
//!     `groups_tip_angle.csv`
//! - `plots/`: `overview.png` [first and last frame with every seedling's
//!   midline, number and cut points: red: analysed, orange: growth left
//!   out automatically [tip angle and curvature still analysed], brown: a
//!   fragment, left out, grey: left out by `select` / `exclude`; dashed:
//!   not found in that frame, drawn from the nearest frame; white dot:
//!   automatic cut, cyan: corrected by hand; with groups each seedling in
//!   its group's colour, red: analysed, in no group], `growth.png`,
//!   `regr_map.png`, `tip_angle.png`, `curvature.png`, with groups
//!   `group_<name>.png`, `groups_overlay.png` [all groups in one
//!   figure], `regr_map_groups.png` and `curvature_groups.png` [a map per
//!   group, on one colour scale]; `previews/` [`previews = true`: the overview for every
//!   frame]
//!   - `fits/`: a figure per seedling: its data and fits
//! - an experiment of one photo gets other tables and figures for its
//!   bending instead of those over time [super::single]
//! - `timelapse/`: an animated GIF per seedling and per group: `plain/`,
//!   `midline/`, `curvature/` [super::timelapse; `plot.timelapse`]

use super::fit::{
    bending_curve, bending_summary, growth_curve, growth_summary, BendingSummary, Fit,
    GrowthSummary,
};
use super::regr::mean_sem;
use super::{PlateConfig, PlateResult, Use};
use crate::bending::Series;
use crate::matrix::Mat;
use crate::plot::{figure, line_figure, Axes, Colors, LinePanel, Panel, Picture};
use anyhow::{Context, Result};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub(super) const RED: [u8; 3] = [235, 40, 40];
pub(super) const ORANGE: [u8; 3] = [255, 150, 0];
const GREY: [u8; 3] = [140, 140, 140];
pub(super) const BROWN: [u8; 3] = [150, 85, 40];
pub(super) const YELLOW: [u8; 3] = [255, 230, 0];
pub(super) const WHITE: [u8; 3] = [255, 255, 255];
pub(super) const CYAN: [u8; 3] = [0, 220, 255];

pub(super) fn colour(u: &Use) -> [u8; 3] {
    match u {
        Use::Used => RED,
        Use::Flagged(_) => ORANGE,
        Use::Dropped(_) => BROWN,
        Use::NotSelected => GREY,
    }
}

/// The colour of seedling `n` in the overview and the timelapse: its group's; in no group:
/// how it is used. Once there are groups, one in no group is red also
/// where its growth is left out, as in the app: orange may be a group's.
pub(super) fn overview_colour(cfg: &PlateConfig, u: &Use, n: usize) -> [u8; 3] {
    match (cfg.groups.of(n), u) {
        (Some(g), Use::Used) => cfg.group_colour(g),
        (None, Use::Flagged(_)) if has_groups(cfg) => RED,
        _ => colour(u),
    }
}

/// A midline on a photo, dashed with `dash`. Dark colours [the seventh
/// group's is black] get a white edge, to be seen on it.
pub(super) fn midline(
    pic: &mut Picture,
    pts: &[[f64; 2]],
    width: f64,
    c: [u8; 3],
    dash: Option<f64>,
) {
    let mut draw = |w: f64, c: [u8; 3]| match dash {
        Some(d) => pic.dashed(pts, w, c, d),
        None => pic.polyline(pts, w, c),
    };
    if c.iter().all(|&v| v < 70) {
        draw(width + 2.0, WHITE);
    }
    draw(width, c);
}

fn has_groups(cfg: &PlateConfig) -> bool {
    cfg.groups.0.iter().any(|(_, v)| !v.is_empty())
}

/// How a seedling is used, as the tables call it.
pub(super) fn use_name(u: &Use) -> &'static str {
    match u {
        Use::Used => "used",
        Use::Flagged(_) => "bending only",
        Use::Dropped(_) => "left out",
        Use::NotSelected => "not selected",
    }
}

fn frame_name(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(super) fn write(path: &Path, s: &str) -> Result<()> {
    std::fs::write(path, s).with_context(|| format!("could not write {}", path.display()))
}

/// Draw one frame's midlines and numbers at (x0, 0) of the picture. A
/// seedling not found in this frame is drawn dashed, with its midline from
/// the nearest frame it was found in.
fn draw_frame(
    pic: &mut Picture,
    cfg: &PlateConfig,
    r: &PlateResult,
    f: usize,
    x0: f64,
    fw: f64,
) {
    let hpf = cfg.data.hours_per_frame;
    let nf = r.frames.len();
    // The title, smaller where the frame is narrow; the numbers below it
    let mut title = frame_name(&r.frames[f]);
    if nf > 1 {
        write!(title, "  (hour {})", crate::plot::label(f as f64 * hpf)).unwrap();
    }
    let margin = (fw * 0.04).clamp(6.0, 20.0);
    let mut size = 30.0;
    while size > 12.0 && pic.text_width(&title, size) > fw - 2.0 * margin {
        size -= 1.0;
    }
    let below_title = 8.0 + pic.cap_height(size) + 8.0;
    for (t, u) in r.tracks.iter().zip(&r.uses) {
        let found = t.frames[f].as_ref();
        let near = found.or_else(|| {
            (1..nf).find_map(|k| {
                let before = f.checked_sub(k).and_then(|i| t.frames[i].as_ref());
                before.or_else(|| t.frames.get(f + k).and_then(|d| d.as_ref()))
            })
        });
        if let Some(d) = near {
            let pts: Vec<[f64; 2]> = d
                .path
                .iter()
                .map(|q| [x0 + q[1] / 2.0, q[0] / 2.0])
                .collect();
            let c = overview_colour(cfg, u, t.number);
            midline(pic, &pts, 3.0, c, found.is_none().then_some(8.0));
            if found.is_some() {
                for c in [d.top_cut, d.bottom_cut].iter().flatten() {
                    let at = |q: [f64; 2]| (x0 + q[1] / 2.0, q[0] / 2.0);
                    if c.carried_from.is_some() {
                        pic.ring(at(c.at), 5.0, 2.5, CYAN);
                    } else if c.corrected {
                        if let Some(a) = c.auto {
                            pic.ring(at(a), 5.0, 1.5, WHITE);
                        }
                        pic.dot(at(c.at), 6.0, CYAN);
                    } else {
                        pic.dot(at(c.at), 4.0, WHITE);
                    }
                }
            }
            pic.label(
                &t.number.to_string(),
                pts[0][0] + 6.0,
                (pts[0][1] - 34.0).max(below_title),
                26.0,
                YELLOW,
            );
        }
    }
    pic.label(&title, x0 + margin, 8.0, size, WHITE);
}

/// The overview's legend: its parts, each kept on one line where it fits
/// [else wrapped at spaces], in lines at most `width` wide at `size`.
fn legend_lines(pic: &Picture, parts: &[&str], size: f32, width: f64) -> Vec<String> {
    const SEP: &str = "    ";
    let fits = |s: &str| pic.text_width(s, size) <= width;
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for part in parts {
        let joined = if line.is_empty() {
            part.to_string()
        } else {
            format!("{line}{SEP}{part}")
        };
        if fits(&joined) {
            line = joined;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if fits(part) {
            line = part.to_string();
            continue;
        }
        // Too long for a line of its own: word by word
        for word in part.split(' ') {
            let joined = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if fits(&joined) || line.is_empty() {
                line = joined;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        lines.push(std::mem::take(&mut line));
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The groups' names, each after a square of its colour, in rows at most
/// `width` wide: where each starts, its name and colour.
fn legend_groups(
    pic: &Picture,
    groups: &[(String, [u8; 3])],
    size: f32,
    width: f64,
) -> Vec<Vec<(f64, String, [u8; 3])>> {
    let gap = pic.text_width("    ", size);
    let mut rows = vec![Vec::new()];
    let mut x = 0.0;
    for (name, c) in groups {
        let w = square_width(pic, size) + pic.text_width(name, size);
        if x > 0.0 && x + w > width {
            rows.push(Vec::new());
            x = 0.0;
        }
        rows.last_mut().unwrap().push((x, name.clone(), *c));
        x += w + gap;
    }
    rows
}

/// A legend's square with the space after it.
fn square_width(pic: &Picture, size: f32) -> f64 {
    (pic.cap_height(size) + 4.0).round() + 8.0
}

fn write_previews(cfg: &PlateConfig, r: &PlateResult, plots: &Path) -> Result<()> {
    let nf = r.frames.len();
    let get = |f: usize| r.previews.iter().find(|p| p.0 == f);
    if let (Some(a), Some(b)) = (get(0), get(nf - 1)) {
        // One photo: only once
        let two = nf > 1;
        let gap = 20;
        let w = if two { a.1 + gap + b.1 } else { a.1 };
        let h = a.2.max(b.2);
        // The legend in as many lines as the width needs [smaller text in
        // a narrow picture], each group of marks starting a new line
        let size = (w as f32 / 45.0).clamp(15.0, 28.0);
        let margin = (w as f64 * 0.03).clamp(8.0, 20.0);
        let probe = Picture::new(1, 1)?;
        let width = w as f64 - 2.0 * margin;
        let mut lines = Vec::new();
        let mut groups = Vec::new();
        let used = if has_groups(cfg) {
            let g: Vec<(String, [u8; 3])> = (cfg.groups.0.iter())
                .filter(|(_, v)| !v.is_empty())
                .map(|(name, _)| (name.clone(), cfg.group_colour(name)))
                .collect();
            groups = legend_groups(&probe, &g, size, width);
            &["red: analysed, in no group"][..]
        } else {
            &[
                "red: analysed",
                "orange: growth left out [see seedlings.csv], tip angle analysed",
            ][..]
        };
        let other = [
            used,
            &[
                "brown: fragment, left out",
                "grey: left out by select / exclude",
                "dashed: not found in this frame [midline of the nearest frame]",
            ][..],
        ]
        .concat();
        for group in [
            &other[..],
            &[
                "white dot: cut point found automatically [top: below the cotyledons, bottom: root-shoot junction]",
                "cyan dot: corrected by hand [white ring: the automatic one]",
                "cyan ring: carried over from a correction in a neighbouring photo [see cuts.json]",
            ][..],
        ] {
            // One photo: without what needs others
            let other_photos = ["orange:", "dashed:", "cyan ring:"];
            let mut group = group.to_vec();
            group.retain(|s| two || !other_photos.iter().any(|o| s.starts_with(o)));
            lines.extend(legend_lines(&probe, &group, size, width));
        }
        let step = (size * 1.43).round() as usize;
        let mut pic = Picture::new(w, h + 10 + (groups.len() + lines.len()) * step)?;
        pic.grey(0, 0, a.1, a.2, &a.3);
        draw_frame(&mut pic, cfg, r, 0, 0.0, a.1 as f64);
        if two {
            pic.grey(a.1 + gap, 0, b.1, b.2, &b.3);
            draw_frame(&mut pic, cfg, r, nf - 1, (a.1 + gap) as f64, b.1 as f64);
        }
        let side = square_width(&probe, size) as usize - 8;
        for (k, row) in groups.iter().enumerate() {
            let y = h + 8 + k * step;
            for (x, name, c) in row {
                let x = margin + x;
                super::timelapse::square(&mut pic, x as usize, y - 2, side, *c);
                pic.label(name, x + side as f64 + 8.0, y as f64, size, WHITE);
            }
        }
        for (k, line) in lines.iter().enumerate() {
            let y = h + 8 + (groups.len() + k) * step;
            pic.label(line, margin, y as f64, size, WHITE);
        }
        pic.save(&plots.join("overview.png"))?;
    }
    if cfg.data.previews {
        let pd = plots.join("previews");
        std::fs::create_dir_all(&pd)?;
        r.previews
            .par_iter()
            .try_for_each(|(f, w, h, px)| -> Result<()> {
                let mut pic = Picture::new(*w, *h)?;
                pic.grey(0, 0, *w, *h, px);
                draw_frame(&mut pic, cfg, r, *f, 0.0, *w as f64);
                pic.save(&pd.join(format!("{}.png", frame_name(&r.frames[*f]))))
            })?;
    }
    Ok(())
}

/// Rows of distance with mean, sem, n and each seedling's column.
fn write_profile_csv(
    path: &Path,
    dist: &[f64],
    mean: &[f64],
    sem: &[f64],
    n: &[f64],
    per: &[(usize, &[f64])],
) -> Result<()> {
    let mut s = String::from("distance_mm,mean,sem,n");
    for (k, _) in per {
        write!(s, ",seedling_{k}").unwrap();
    }
    s.push('\n');
    for i in 0..dist.len() {
        write!(s, "{:.4},{:.6e},{:.6e},{}", dist[i], mean[i], sem[i], n[i]).unwrap();
        for (_, v) in per {
            write!(s, ",{:.6e}", v[i]).unwrap();
        }
        s.push('\n');
    }
    write(path, &s)
}

/// Folder in the results folder the files of a run are written to first.
const UNFINISHED: &str = ".unfinished";

/// Write every file; returns the results folder. The results replace those
/// of the last run only once all are written; what that run wrote and this
/// one did not [e.g. of a group renamed since] is deleted.
pub fn write_all(cfg: &PlateConfig, r: &PlateResult) -> Result<PathBuf> {
    let dir = cfg.result_dir();
    let new = dir.join(UNFINISHED);
    if new.exists() {
        // Left by a run that was stopped
        std::fs::remove_dir_all(&new)
            .with_context(|| format!("could not delete {}", new.display()))?;
    }
    let done = write_results(cfg, r, &new).and_then(|()| replace_results(&dir, &new));
    let _ = std::fs::remove_dir_all(&new);
    done?;
    write_midlines(cfg, r)?;
    write_cuts(r, &cfg.config_dir())?;
    Ok(dir)
}

/// Every file below `dir` [its path from there, with `/`] and its size.
fn files_in(dir: &Path) -> Result<std::collections::BTreeMap<String, u64>> {
    let mut out = std::collections::BTreeMap::new();
    let mut folders = vec![String::new()];
    while let Some(at) = folders.pop() {
        let here = dir.join(&at);
        let list = std::fs::read_dir(&here)
            .with_context(|| format!("could not open the folder {}", here.display()))?;
        for x in list {
            let x = x?;
            let name = format!("{at}{}", x.file_name().to_string_lossy());
            let meta = x.metadata()?;
            if meta.is_dir() {
                folders.push(name + "/");
            } else {
                out.insert(name, meta.len());
            }
        }
    }
    Ok(out)
}

/// Move the results in `new` into the results folder `dir`, and delete
/// what the last run wrote there and this one did not. Only files that run
/// listed [`files` in results.json], of the size it wrote them: nothing of
/// the user's, and nothing changed since.
fn replace_results(dir: &Path, new: &Path) -> Result<()> {
    let list = dir.join("raw_data").join("results.json");
    let before: std::collections::BTreeMap<String, u64> = std::fs::read(&list)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| serde_json::from_value(v.get("files")?.clone()).ok())
        .unwrap_or_default();
    let now = files_in(new)?;
    // Letters of another case may be the same file
    let kept: std::collections::HashSet<String> = now.keys().map(|k| k.to_lowercase()).collect();
    for name in now.keys() {
        let to = dir.join(name);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)
                .with_context(|| format!("could not make the folder {}", d.display()))?;
        }
        std::fs::rename(new.join(name), &to)
            .with_context(|| format!("could not write {} [open in another program?]", to.display()))?;
    }
    for (name, size) in &before {
        let inside = Path::new(name)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        let old = dir.join(name);
        let same = std::fs::symlink_metadata(&old).is_ok_and(|m| m.is_file() && m.len() == *size);
        if !inside || !same || kept.contains(&name.to_lowercase()) {
            continue;
        }
        if std::fs::remove_file(&old).is_ok() {
            // Its folder too, once empty [else this does nothing]
            if let Some(d) = old.parent().filter(|d| *d != dir) {
                let _ = std::fs::remove_dir(d);
            }
        }
    }
    Ok(())
}

/// The results folder's files, into `dir`.
fn write_results(cfg: &PlateConfig, r: &PlateResult, dir: &Path) -> Result<()> {
    let (raw, plots) = (dir.join("raw_data"), dir.join("plots"));
    for d in [&raw, &plots, &cfg.config_dir()] {
        std::fs::create_dir_all(d)
            .with_context(|| format!("could not make the folder {}", d.display()))?;
    }
    let ppm = cfg.detection.pix_per_mm;
    let hpf = cfg.data.hours_per_frame;
    let nf = r.frames.len();
    // One photo: no growth and nothing over time [super::single]
    let series_of_photos = nf > 1;
    let hours: Vec<f64> = (0..nf).map(|f| f as f64 * hpf).collect();
    let numbers: Vec<usize> = r.tracks.iter().map(|t| t.number).collect();
    let used: Vec<usize> = (0..r.tracks.len())
        .filter(|&i| r.uses[i] == Use::Used)
        .collect();

    write_previews(cfg, r, &plots)?;
    super::timelapse::write(cfg, r, dir)?;

    // Seedlings and lengths
    let mut s = String::from(
        "seedling,group,use,reason,frames_found,apex_x_first,apex_y_first,apex_x_last,apex_y_last,window_hours,frames_guided,tip_angle_jumps\n",
    );
    let mut seeds = Vec::new();
    for (i, ((t, u), g)) in r.tracks.iter().zip(&r.uses).zip(&r.growth).enumerate() {
        // Where its tip angle jumps, e.g. "46 deg from hour 12 to 13"
        let jumps: Vec<String> = (r.bending.iter().filter(|_| u.bending()))
            .flat_map(|b| crate::bending::jumps(&b.seedlings[i].tip_angle, hpf))
            .map(|(f, g, d)| {
                let h = |f: usize| crate::plot::label(f as f64 * hpf);
                format!("{:.0} deg from hour {} to {}", d.abs(), h(f), h(g))
            })
            .collect();
        // Time between the frames compared for its growth [hours]
        let win = g.as_ref().map(|g| g.window as f64 * hpf);
        let first = t.frames.iter().flatten().next().unwrap();
        let guided = t.frames.iter().flatten().filter(|d| d.guided).count();
        let last = t.frames.iter().rev().flatten().next().unwrap();
        let use_s = use_name(u);
        let why = match u {
            Use::Flagged(w) | Use::Dropped(w) => w.clone(),
            Use::Used | Use::NotSelected => String::new(),
        };
        writeln!(
            s,
            "{},{},{},{},{},{:.1},{:.1},{:.1},{:.1},{},{},{}",
            t.number,
            cfg.groups.of(t.number).map(clean).unwrap_or_default(),
            use_s,
            csv_text(&why),
            t.found(),
            first.path[0][1],
            first.path[0][0],
            last.path[0][1],
            last.path[0][0],
            win.map(|w| format!("{w}")).unwrap_or_default(),
            guided,
            jumps.join("; ")
        )
        .unwrap();
        seeds.push(json!({
            "number": t.number, "group": cfg.groups.of(t.number), "use": use_s, "reason": why, "frames_found": t.found(),
            "frames_guided": guided, "window_hours": win, "tip_angle_jumps": jumps,
        }));
    }
    write(&raw.join("seedlings.csv"), &s)?;
    let mut s = String::from("frame,hours");
    for n in &numbers {
        write!(s, ",seedling_{n}_mm").unwrap();
    }
    s.push('\n');
    for f in 0..nf {
        write!(s, "{},{:.4}", f + 1, hours[f]).unwrap();
        for t in &r.tracks {
            match &t.frames[f] {
                Some(d) => write!(s, ",{:.4}", super::detect::arc_len(&d.path) / ppm).unwrap(),
                None => s.push_str(",NaN"),
            }
        }
        s.push('\n');
    }
    write(&raw.join("lengths.csv"), &s)?;

    let mut res = json!({
        "about": "HypoPhocus: hypocotyls on a whole plate. Seedling numbers as in overview.png. Points are [x, y] pixels of the frames.",
        "settings": cfg,
        "frames": r.frames.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect::<Vec<_>>(),
        "hours": hours,
        "to_check": r.notes,
        "detections_per_frame": r.counts.iter().map(|c| json!({"found": c.0, "kept": c.1})).collect::<Vec<_>>(),
        "seedlings": seeds,
        "used": used.iter().map(|&i| numbers[i]).collect::<Vec<_>>(),
        "used_for_bending": (0..r.tracks.len()).filter(|&i| r.uses[i].bending()).map(|i| numbers[i]).collect::<Vec<_>>(),
    });

    // Growth
    if cfg.growth.regr && series_of_photos {
        let dist: Vec<f64> = r.distances_px.iter().map(|d| d / ppm).collect();
        let vel: Vec<(usize, &[f64])> = used
            .iter()
            .filter_map(|&i| {
                r.growth[i]
                    .as_ref()?
                    .velocity
                    .as_deref()
                    .map(|v| (numbers[i], v))
            })
            .collect();
        let rg: Vec<(usize, &[f64])> = used
            .iter()
            .filter_map(|&i| {
                r.growth[i]
                    .as_ref()?
                    .regr
                    .as_deref()
                    .map(|v| (numbers[i], v))
            })
            .collect();
        let rows =
            |p: &[(usize, &[f64])]| -> Vec<Vec<f64>> { p.iter().map(|x| x.1.to_vec()).collect() };
        let (vrows, rrows) = (rows(&vel), rows(&rg));
        let vr: Vec<&[f64]> = vrows.iter().map(|v| &v[..]).collect();
        let rr: Vec<&[f64]> = rrows.iter().map(|v| &v[..]).collect();
        let (vm, vs, vn) = super::regr::mean_sem(&vr);
        let (rm, rs, rn) = super::regr::mean_sem(&rr);
        if !dist.is_empty() && !vr.is_empty() {
            write_profile_csv(&raw.join("velocity.csv"), &dist, &vm, &vs, &vn, &vel)?;
            write_profile_csv(&raw.join("regr.csv"), &dist, &rm, &rs, &rn, &rg)?;
            let n = vr.len();
            line_figure(
                &[
                    LinePanel {
                        title: format!("Velocity away from the apex (mm / h)\n{n} seedlings"),
                        ylabel: "mm / h".into(),
                        hours: &dist,
                        mean: &vm,
                        sem: &vs,
                        others: vr.clone(),
                        range: [0.0, 0.0],
                        xlabel: "distance from the apex (mm)".into(),
                        fit: None,
                        series: Vec::new(),
                        colour: None,
                    },
                    LinePanel {
                        title: format!("REGR (% / h)\n{n} seedlings"),
                        ylabel: "% / h".into(),
                        hours: &dist,
                        mean: &rm,
                        sem: &rs,
                        others: rr.clone(),
                        range: [0.0, 0.0],
                        xlabel: "distance from the apex (mm)".into(),
                        fit: None,
                        series: Vec::new(),
                        colour: None,
                    },
                ],
                None,
                &plots.join("growth.png"),
            )?;
            // REGR over time: windows x distances, mean over the seedlings
            let nw = r
                .growth
                .iter()
                .flatten()
                .map(|g| g.regr_t.len())
                .max()
                .unwrap_or(0);
            if nw > 0 {
                let mut map = Mat::zeros(dist.len(), nw);
                for w in 0..nw {
                    let rows: Vec<&[f64]> = used
                        .iter()
                        .filter_map(|&i| r.growth[i].as_ref()?.regr_t.get(w).map(|v| &v[..]))
                        .collect();
                    let (m, _, _) = super::regr::mean_sem(&rows);
                    for (d, v) in m.iter().enumerate() {
                        map.data[w * dist.len() + d] = *v;
                    }
                }
                let first_h = 0.5 * r.window as f64 * hpf;
                let wh: Vec<f64> = (0..nw).map(|w| first_h + w as f64 * hpf).collect();
                write_map_csv(&raw.join("regr_map.csv"), &map, &dist, &wh)?;
                figure(
                    &[Panel {
                        map: &map,
                        title: format!(
                            "REGR (% / h), {} h windows\ndistance from {:.2} mm",
                            crate::plot::label(r.window as f64 * hpf),
                            dist[0]
                        ),
                        range: cfg.plot.regr_range,
                        nticks: 4,
                        colors: Colors::Jet,
                    }],
                    &Axes {
                        length_mm: dist[dist.len() - 1] - dist[0],
                        hours_per_column: hpf,
                        first_column_hours: first_h,
                        mark_column: 0,
                    },
                    &plots.join("regr_map.png"),
                )?;
                res["growth_map"] = json!({"hours": wh, "regr": (0..nw).map(|w| map.data[w*dist.len()..(w+1)*dist.len()].to_vec()).collect::<Vec<_>>()});
                // The same map per group, side by side on one colour scale
                if !cfg.groups.0.is_empty() {
                    let mut maps: Vec<(String, usize, Mat)> = Vec::new();
                    for (name, nums) in &cfg.groups.0 {
                        let members: Vec<usize> = used
                            .iter()
                            .copied()
                            .filter(|&i| nums.contains(&numbers[i]))
                            .collect();
                        let mut gm = Mat::zeros(dist.len(), nw);
                        gm.data.fill(f64::NAN);
                        for w in 0..nw {
                            let rows: Vec<&[f64]> = members
                                .iter()
                                .filter_map(|&i| {
                                    r.growth[i].as_ref()?.regr_t.get(w).map(|v| &v[..])
                                })
                                .collect();
                            let (m, _, _) = super::regr::mean_sem(&rows);
                            for (d, v) in m.iter().enumerate() {
                                gm.data[w * dist.len() + d] = *v;
                            }
                        }
                        write_map_csv(
                            &raw.join(format!("regr_map_{}.csv", clean(name))),
                            &gm,
                            &dist,
                            &wh,
                        )?;
                        maps.push((name.clone(), members.len(), gm));
                    }
                    let panels: Vec<Panel> = maps
                        .iter()
                        .map(|(name, n, m)| Panel {
                            map: m,
                            title: format!("{name}: REGR (% / h)\n{n} seedlings"),
                            range: cfg.plot.regr_range,
                            nticks: 4,
                            colors: Colors::Jet,
                        })
                        .collect();
                    figure(
                        &panels,
                        &Axes {
                            length_mm: dist[dist.len() - 1] - dist[0],
                            hours_per_column: hpf,
                            first_column_hours: first_h,
                            mark_column: 0,
                        },
                        &plots.join("regr_map_groups.png"),
                    )?;
                }
            }
        }
        res["growth"] = json!({
            "about": "velocity [mm / h] away from the apex and REGR [% / h] at each distance [mm] from the apex; mean over the used seedlings",
            "distance_mm": dist,
            "velocity": {"mean": vm, "sem": vs, "n": vn},
            "regr": {"mean": rm, "sem": rs, "n": rn},
            "window_hours": r.window as f64 * hpf,
            "per_seedling": r.tracks.iter().zip(&r.growth).map(|(t, g)| json!({
                "number": t.number,
                "flag": g.as_ref().map(|g| g.flag.clone()),
                "velocity": g.as_ref().and_then(|g| g.velocity.clone()),
                "regr": g.as_ref().and_then(|g| g.regr.clone()),
            })).collect::<Vec<_>>(),
        });
    }

    // Bending
    if let Some(b) = &r.bending {
        let side = if b.params.sign().unwrap_or(1.0) > 0.0 {
            "right"
        } else {
            "left"
        };
        let mut bj = json!({"params": b.params, "averaged": b.averaged.iter().map(|&i| numbers[i]).collect::<Vec<_>>()});
        let series = |sr: &Series| json!({"mean": sr.mean, "sem": sr.sem, "n": sr.n});
        if let (Some(abs), Some(rel)) = (&b.tip_angle, &b.tip_angle_relative) {
            let per = |rel: bool| -> Vec<(usize, &[f64])> {
                numbers
                    .iter()
                    .zip(&b.seedlings)
                    .map(|(&n, s)| {
                        (
                            n,
                            if rel {
                                &s.tip_angle_relative[..]
                            } else {
                                &s.tip_angle[..]
                            },
                        )
                    })
                    .collect()
            };
            write_angle_csv(&raw.join("tip_angle.csv"), abs, &per(false), hpf)?;
            if series_of_photos {
                write_angle_csv(&raw.join("tip_angle_relative.csv"), rel, &per(true), hpf)?;
            }
            let others = |rel: bool| -> Vec<&[f64]> {
                b.averaged
                    .iter()
                    .map(|&i| {
                        if rel {
                            &b.seedlings[i].tip_angle_relative[..]
                        } else {
                            &b.seedlings[i].tip_angle[..]
                        }
                    })
                    .collect()
            };
            if series_of_photos {
                line_figure(
                    &[
                        LinePanel {
                            title: format!(
                                "Tip angle (deg, + = {side})\n{} seedlings",
                                b.averaged.len()
                            ),
                            ylabel: "angle (deg)".into(),
                            hours: &hours,
                            mean: &abs.mean,
                            sem: &abs.sem,
                            others: others(false),
                            range: cfg.plot.tip_angle_range,
                            xlabel: String::new(),
                            fit: None,
                            series: Vec::new(),
                            colour: None,
                        },
                        LinePanel {
                            title: "Change since the first frame (deg)".into(),
                            ylabel: "angle (deg)".into(),
                            hours: &hours,
                            mean: &rel.mean,
                            sem: &rel.sem,
                            others: others(true),
                            range: cfg.plot.tip_angle_range,
                            xlabel: String::new(),
                            fit: None,
                            series: Vec::new(),
                            colour: None,
                        },
                    ],
                    None,
                    &plots.join("tip_angle.png"),
                )?;
            }
            bj["tip_angle"] = series(abs);
            bj["tip_angle_relative"] = series(rel);
            bj["tip_angle_per_seedling"] = json!(b.seedlings.iter().zip(&numbers).map(|(s, n)| json!({"number": n, "tip_angle": s.tip_angle, "tip_angle_relative": s.tip_angle_relative})).collect::<Vec<_>>());
        }
        if let (Some(k), Some(ke)) = (&b.curvature, &b.curvature_sem) {
            let dist = b.distance_mm();
            write_map_csv(&raw.join("curvature.csv"), k, &dist, &hours)?;
            write_map_csv(&raw.join("curvature_sem.csv"), ke, &dist, &hours)?;
            if series_of_photos {
                figure(
                    &[Panel {
                        map: k,
                        title: format!(
                            "Curvature (deg / mm, + = {side})\n{} seedlings",
                            b.averaged.len()
                        ),
                        range: cfg.plot.curvature_range,
                        nticks: 5,
                        colors: Colors::Diverging,
                    }],
                    &Axes {
                        length_mm: b.curvature_length_mm,
                        hours_per_column: hpf,
                        first_column_hours: 0.0,
                        mark_column: 0,
                    },
                    &plots.join("curvature.png"),
                )?;
            }
            bj["curvature"] = json!({"distance_mm": dist, "mean": k, "sem": ke});
            // The same map per group, side by side on one colour scale
            if !cfg.groups.0.is_empty() {
                let mut maps: Vec<(String, usize, Mat)> = Vec::new();
                for (name, nums) in &cfg.groups.0 {
                    let members: Vec<&Mat> = b
                        .averaged
                        .iter()
                        .filter(|&&i| nums.contains(&numbers[i]))
                        .filter_map(|&i| b.seedlings[i].curvature.as_ref())
                        .collect();
                    let (m, e) = map_mean_sem(&members, k.rows, k.cols);
                    let n = clean(name);
                    write_map_csv(&raw.join(format!("curvature_{n}.csv")), &m, &dist, &hours)?;
                    write_map_csv(&raw.join(format!("curvature_{n}_sem.csv")), &e, &dist, &hours)?;
                    maps.push((name.clone(), members.len(), m));
                }
                if series_of_photos {
                    let panels: Vec<Panel> = maps
                        .iter()
                        .map(|(name, n, m)| Panel {
                            map: m,
                            title: format!("{name}: curvature (deg / mm, + = {side})\n{n} seedlings"),
                            range: cfg.plot.curvature_range,
                            nticks: 5,
                            colors: Colors::Diverging,
                        })
                        .collect();
                    figure(
                        &panels,
                        &Axes {
                            length_mm: b.curvature_length_mm,
                            hours_per_column: hpf,
                            first_column_hours: 0.0,
                            mark_column: 0,
                        },
                        &plots.join("curvature_groups.png"),
                    )?;
                }
            }
        }
        res["bending"] = bj;
    }
    if series_of_photos {
        write_fits(cfg, r, &raw, &plots, &mut res)?;
    } else {
        super::single::write_all(cfg, r, &raw, &plots)?;
    }
    // What to delete when a later run does not write it again
    res["files"] = json!(files_in(dir)?);
    write(&raw.join("results.json"), &serde_json::to_string(&res)?)
}

/// `midlines.json`, beside the settings.
fn write_midlines(cfg: &PlateConfig, r: &PlateResult) -> Result<()> {
    // Midlines of every seedling and frame [x, y; base to apex; 0.1 pixel]
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    let mids: Vec<Value> = r
        .tracks
        .iter()
        .zip(&r.uses)
        .map(|(t, u)| {
            json!({
                "name": format!("seedling_{}", t.number),
                "exclude": !u.bending(),
                "midlines": t.frames.iter().map(|d| d.as_ref().map_or(Vec::new(), |d| {
                    d.path.iter().rev().map(|q| [r1(q[1]), r1(q[0])]).collect::<Vec<_>>()
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    write(
        &cfg.config_dir().join("midlines.json"),
        &serde_json::to_string(&json!({
            "params": cfg.bending,
            "pix_per_mm": cfg.detection.pix_per_mm,
            "seedlings": mids,
        }))?,
    )
}

/// Every cut point of every seedling and frame [super::cuts]: where it was
/// cut, where the automatic detection would have cut, and whether it was
/// corrected by hand.
fn write_cuts(r: &PlateResult, dir: &Path) -> Result<()> {
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    let xy = |q: [f64; 2]| json!({ "x": r1(q[1]), "y": r1(q[0]) });
    let point = |c: &Option<super::detect::CutPoint>| match c {
        None => Value::Null,
        Some(c) => json!({
            "x": r1(c.at[1]),
            "y": r1(c.at[0]),
            "source": if c.carried_from.is_some() { "carried" } else if c.retraced { "retraced" } else if c.corrected { "corrected" } else { "auto" },
            "auto": c.auto.map_or(Value::Null, xy),
            "from": c.carried_from.map_or(Value::Null, |f| Value::from(frame_name(&r.frames[f]))),
        }),
    };
    // Readable layout: a line per frame
    let mut s = String::from("{\n");
    let head = json!({
        "version": 1,
        "about": "Cut points per seedling and frame [x, y full-size pixels]. top: below the cotyledons, bottom: at the root-shoot junction; null: not cut [a frame of null: seedling not found]. guided: the midline was found by the guided search [along the seedling's line in a neighbouring photo, where the detection missed it]. suggestion: a suggested line, where the guided search found no stem [the line from the neighbouring photo, moved to where it fits best]: open [not decided yet, left out of the analysis], accepted or fixed [a cut point corrected; both counted] or ignored [left out]; decisions are kept in cut_corrections.json. source: auto, corrected [from cut_corrections.json], retraced [corrected, and the midline re-traced to a point off the detected line] or carried [carried over from the correction in photo `from`, until the automatic cut comes within 1 mm again; the midline re-traced to it where needed]; auto: where the automatic detection would have cut. uncut: the whole midline before cutting [x, y, base to apex; with any re-traced piece]. unguided: only where the midline was pulled through guide points [`guides` in cut_corrections.json]: the same before that. images: the photos, in the order of `frames`. corrections: what was in cut_corrections.json at this run. Written by every run; corrections go into cut_corrections.json, which runs only read.",
        "corrections_file": super::cuts::CORRECTIONS,
        "images": r.frames.iter().map(|f| frame_name(f)).collect::<Vec<_>>(),
        "corrections": r.corrections,
    });
    for (k, v) in head.as_object().unwrap() {
        writeln!(s, "  {}: {},", serde_json::to_string(k)?, v).unwrap();
    }
    s.push_str("  \"seedlings\": [\n");
    for (i, t) in r.tracks.iter().enumerate() {
        writeln!(s, "    {{\"seedling\": {}, \"frames\": [", t.number).unwrap();
        let nf = t.frames.len();
        for (f, (d, name)) in t.frames.iter().zip(&r.frames).enumerate() {
            let xys = |p: &Vec<[f64; 2]>| {
                p.iter().rev().map(|q| [r1(q[1]), r1(q[0])]).collect::<Vec<_>>()
            };
            let line = |d: &super::detect::Detection, uncut: Option<&Vec<[f64; 2]>>| {
                let mut v = json!({
                    "image": frame_name(name),
                    "guided": d.guided,
                    "top": point(&d.top_cut),
                    "bottom": point(&d.bottom_cut),
                    "uncut": uncut.map_or(Vec::new(), xys),
                });
                if let Some(p) = r.unguided.get(&(i, f)) {
                    v["unguided"] = json!(xys(p));
                }
                if let Some(st) = d.suggestion {
                    v["suggestion"] = Value::from(st.name());
                }
                v
            };
            let v = match d {
                Some(d) => line(d, r.uncut[i][f].as_ref()),
                None => r
                    .suggestions
                    .iter()
                    .find(|s| s.track == i && s.frame == f)
                    .map_or(Value::Null, |s| line(&s.line, Some(&s.uncut))),
            };
            let sep = if f + 1 < nf { "," } else { "" };
            writeln!(s, "      {v}{sep}").unwrap();
        }
        let sep = if i + 1 < r.tracks.len() { "," } else { "" };
        writeln!(s, "    ]}}{sep}").unwrap();
    }
    s.push_str("  ]\n}\n");
    write(&dir.join(super::cuts::CUTS), &s)
}

/// A map: a row per distance from the apex, a column per time [hours].
/// Mean and standard error of maps of `rows` x `cols`, cell by cell, as
/// for the whole plate [NaN cells left out].
fn map_mean_sem(maps: &[&Mat], rows: usize, cols: usize) -> (Mat, Mat) {
    let (mut m, mut e) = (Mat::zeros(rows, cols), Mat::zeros(rows, cols));
    for c in 0..cols {
        for r in 0..rows {
            let (u, se, _) = crate::bending::mean_sem(maps.iter().map(|x| x.get(r, c)));
            m.set(r, c, u);
            e.set(r, c, se);
        }
    }
    (m, e)
}

fn write_map_csv(path: &Path, m: &Mat, dist: &[f64], hours: &[f64]) -> Result<()> {
    let mut s = String::from("distance_mm");
    for h in hours {
        write!(s, ",{h:.4}").unwrap();
    }
    s.push('\n');
    for r in 0..m.rows {
        write!(s, "{:.6}", dist[r]).unwrap();
        for c in 0..m.cols {
            write!(s, ",{:.8e}", m.get(r, c)).unwrap();
        }
        s.push('\n');
    }
    std::fs::write(path, s).with_context(|| format!("could not write {}", path.display()))
}

/// Tip angles per frame: mean, standard error, count, then each seedling.
fn write_angle_csv(
    path: &Path,
    sr: &Series,
    per: &[(usize, &[f64])],
    hours_per_frame: f64,
) -> Result<()> {
    let mut s = String::from("frame,hours,mean_deg,sem_deg,n");
    for (num, _) in per {
        write!(s, ",seedling_{num}_deg").unwrap();
    }
    s.push('\n');
    for f in 0..sr.mean.len() {
        write!(
            s,
            "{},{:.4},{:.6},{:.6},{}",
            f + 1,
            f as f64 * hours_per_frame,
            sr.mean[f],
            sr.sem[f],
            sr.n[f]
        )
        .unwrap();
        for (_, v) in per {
            write!(s, ",{:.6}", v.get(f).copied().unwrap_or(f64::NAN)).unwrap();
        }
        s.push('\n');
    }
    std::fs::write(path, s).with_context(|| format!("could not write {}", path.display()))
}

/// Make a name safe for a file name or a CSV column.
/// A text field for a CSV file: in quotes [inner quotes doubled] when it
/// holds a comma, a quote or a line break, as spreadsheets expect.
fn csv_text(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub(super) fn clean(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "group".into()
    } else {
        s
    }
}

const GROWTH_COLS: &str =
    "vmax_mm_h,k_per_mm,x0_mm,n,regr_peak_pct_h,regr_peak_at_mm,growth_zone_95_mm,growth_r2";
const BENDING_COLS: &str = "bottom_deg,hillslope_per_h,top_deg,ec50_h,bending_r2,ec50_in_recording,amplitude_deg,max_rate_deg_h,t_10_90_h";

fn growth_vals(s: Option<&GrowthSummary>) -> [f64; 8] {
    s.map_or([f64::NAN; 8], |s| {
        [
            s.vmax,
            s.k,
            s.x0,
            s.n,
            s.regr_peak,
            s.regr_peak_at,
            s.zone_95,
            s.r2,
        ]
    })
}

/// The bending parameters; `ec50_in_recording` as 1 or 0 [in groups.csv
/// the mean: the share of seedlings whose EC50 lies within the hours].
fn bending_vals(s: Option<&BendingSummary>) -> [f64; 9] {
    s.map_or([f64::NAN; 9], |s| {
        [
            s.bottom,
            s.hillslope,
            s.top,
            s.ec50,
            s.r2,
            if s.ec50_in_recording { 1.0 } else { 0.0 },
            s.amplitude,
            s.max_rate,
            s.t_10_90,
        ]
    })
}

fn push_vals(s: &mut String, v: &[f64]) {
    for x in v {
        write!(s, ",{x:.6}").unwrap();
    }
}

/// Mean and standard error of each column over the rows [finite values].
fn col_mean_sem<const N: usize>(rows: &[[f64; N]]) -> ([f64; N], [f64; N]) {
    let r: Vec<&[f64]> = rows.iter().map(|r| &r[..]).collect();
    if r.is_empty() {
        return ([f64::NAN; N], [f64::NAN; N]);
    }
    let (m, e, _) = mean_sem(&r);
    (std::array::from_fn(|i| m[i]), std::array::from_fn(|i| e[i]))
}

/// Fitted REGR [% / h] of a growth curve at the distances.
fn regr_curve(p: &[f64; 4], dist: &[f64]) -> Vec<f64> {
    let h = 1e-4;
    dist.iter()
        .map(|&x| (growth_curve(x + h, p) - growth_curve(x - h, p)) / (2.0 * h) * 100.0)
        .collect()
}

/// Fits per seedling and per group: tables, curves, figures and the `fits`
/// part of results.json.
fn write_fits(
    cfg: &PlateConfig,
    r: &PlateResult,
    raw: &Path,
    plots: &Path,
    res: &mut Value,
) -> Result<()> {
    let f = &r.fits;
    if !cfg.fit.velocity && !cfg.fit.tip_angle {
        return Ok(());
    }
    let ppm = cfg.detection.pix_per_mm;
    let hpf = cfg.data.hours_per_frame;
    let nf = r.frames.len();
    let hours: Vec<f64> = (0..nf).map(|k| k as f64 * hpf).collect();
    let dist: Vec<f64> = r.distances_px.iter().map(|d| d / ppm).collect();
    let max_mm = cfg.growth.max_mm;
    // Every analysed seedling [its growth fit is None when its growth was
    // left out]
    let used: Vec<usize> = (0..r.tracks.len())
        .filter(|&i| r.uses[i].bending())
        .collect();
    let num = |i: usize| r.tracks[i].number;
    let vel = |i: usize| -> Option<&[f64]> { r.growth[i].as_ref()?.velocity.as_deref() };
    let rg = |i: usize| -> Option<&[f64]> { r.growth[i].as_ref()?.regr.as_deref() };
    let ang = |i: usize| -> Option<&[f64]> {
        let b = r.bending.as_ref()?;
        b.tip_angle.as_ref()?;
        Some(&b.seedlings[i].tip_angle[..])
    };
    let from_mm = dist.first().copied().unwrap_or(0.0);
    let gs = |x: &Option<Fit>| x.as_ref().map(|x| growth_summary(x, from_mm, max_mm));
    let bs = |x: &Option<Fit>| x.as_ref().map(bending_summary);

    // fits.csv: a row per analysed seedling
    let mut s = format!("seedling,group,{GROWTH_COLS},{BENDING_COLS}\n");
    let mut js = Vec::new();
    for &i in &used {
        let (g, b) = (gs(&f.growth[i]), bs(&f.bending[i]));
        write!(
            s,
            "{},{}",
            num(i),
            cfg.groups.of(num(i)).map(clean).unwrap_or_default()
        )
        .unwrap();
        push_vals(&mut s, &growth_vals(g.as_ref()));
        push_vals(&mut s, &bending_vals(b.as_ref()));
        s.push('\n');
        js.push(json!({"seedling": num(i), "group": cfg.groups.of(num(i)), "growth": g, "bending": b,
            "growth_params": f.growth[i].as_ref().map(|x| x.params), "bending_params": f.bending[i].as_ref().map(|x| x.params)}));
    }
    write(&raw.join("fits.csv"), &s)?;

    // Fitted curves of each seedling and group
    let fitted_g: Vec<(String, [f64; 4])> = used
        .iter()
        .filter_map(|&i| {
            f.growth[i]
                .as_ref()
                .map(|x| (format!("seedling_{}", num(i)), x.params))
        })
        .chain(f.groups.iter().filter_map(|g| {
            g.growth
                .as_ref()
                .map(|x| (format!("group_{}", clean(&g.name)), x.params))
        }))
        .collect();
    let fitted_b: Vec<(String, [f64; 4])> = used
        .iter()
        .filter_map(|&i| {
            f.bending[i]
                .as_ref()
                .map(|x| (format!("seedling_{}", num(i)), x.params))
        })
        .chain(f.groups.iter().filter_map(|g| {
            g.bending
                .as_ref()
                .map(|x| (format!("group_{}", clean(&g.name)), x.params))
        }))
        .collect();
    if !fitted_g.is_empty() {
        for (file, regr) in [("velocity_fit.csv", false), ("regr_fit.csv", true)] {
            let mut s = String::from("distance_mm");
            for (n, _) in &fitted_g {
                write!(s, ",{n}").unwrap();
            }
            s.push('\n');
            let cols: Vec<Vec<f64>> = fitted_g
                .iter()
                .map(|(_, p)| {
                    if regr {
                        regr_curve(p, &dist)
                    } else {
                        dist.iter().map(|&x| growth_curve(x, p)).collect()
                    }
                })
                .collect();
            for (k, x) in dist.iter().enumerate() {
                write!(s, "{x:.4}").unwrap();
                for c in &cols {
                    write!(s, ",{:.6e}", c[k]).unwrap();
                }
                s.push('\n');
            }
            write(&raw.join(file), &s)?;
        }
    }
    if !fitted_b.is_empty() {
        let mut s = String::from("frame,hours");
        for (n, _) in &fitted_b {
            write!(s, ",{n}").unwrap();
        }
        s.push('\n');
        for (k, t) in hours.iter().enumerate() {
            write!(s, "{},{t:.4}", k + 1).unwrap();
            for (_, p) in &fitted_b {
                write!(s, ",{:.6}", bending_curve(*t, p)).unwrap();
            }
            s.push('\n');
        }
        write(&raw.join("tip_angle_fit.csv"), &s)?;
    }

    // One figure per analysed seedling: its data and fits
    let fd = plots.join("fits");
    std::fs::create_dir_all(&fd)?;
    for &i in &used {
        let gfit: Option<Vec<f64>> = f.growth[i]
            .as_ref()
            .map(|x| dist.iter().map(|&d| growth_curve(d, &x.params)).collect());
        let bfit: Option<Vec<f64>> = f.bending[i]
            .as_ref()
            .map(|x| hours.iter().map(|&t| bending_curve(t, &x.params)).collect());
        let zd = vec![0.0; dist.len()];
        let zh = vec![0.0; nf];
        let mut panels = Vec::new();
        if let (Some(v), Some(gf)) = (vel(i), gfit.as_deref()) {
            let x = f.growth[i].as_ref().unwrap();
            panels.push(LinePanel {
                title: format!("Seedling {}: velocity (mm / h)\nfit R2 {:.2}", num(i), x.r2),
                ylabel: "mm / h".into(),
                hours: &dist,
                mean: v,
                sem: &zd,
                others: Vec::new(),
                range: [0.0, 0.0],
                xlabel: "distance from the apex (mm)".into(),
                fit: Some(gf),
                series: Vec::new(),
                colour: None,
            });
        }
        if let (Some(a), Some(bf)) = (ang(i), bfit.as_deref()) {
            let x = f.bending[i].as_ref().unwrap();
            panels.push(LinePanel {
                title: format!("Seedling {}: tip angle (deg)\nfit R2 {:.2}", num(i), x.r2),
                ylabel: "angle (deg)".into(),
                hours: &hours,
                mean: a,
                sem: &zh,
                others: Vec::new(),
                range: cfg.plot.tip_angle_range,
                xlabel: String::new(),
                fit: Some(bf),
                series: Vec::new(),
                colour: None,
            });
        }
        if !panels.is_empty() {
            line_figure(&panels, None, &fd.join(format!("seedling_{}.png", num(i))))?;
        }
    }

    // Groups
    if f.groups.is_empty() {
        res["fits"] = json!({"seedlings": js});
        return Ok(());
    }
    let mut s = format!("group,kind,seedlings_n,seedlings,{GROWTH_COLS},{BENDING_COLS},growth_n,bending_n\n");
    let mut jg = Vec::new();
    let mut cv = String::from("distance_mm");
    let mut cr = String::from("distance_mm");
    let mut ca = String::from("frame,hours");
    let mut cvd: Vec<Vec<f64>> = Vec::new();
    let mut crd: Vec<Vec<f64>> = Vec::new();
    let mut cad: Vec<Vec<f64>> = Vec::new();
    // Each group's mean curves [name; velocity, REGR, tip angle: mean, sem
    // and seedlings] for the overlay
    type Curves = [(Vec<f64>, Vec<f64>, usize); 3];
    let mut overlay: Vec<(String, Curves)> = Vec::new();
    for g in &f.groups {
        let name = clean(&g.name);
        let list: Vec<String> = g.members.iter().map(|&i| num(i).to_string()).collect();
        let rows_g: Vec<[f64; 8]> = g
            .members
            .iter()
            .filter_map(|&i| gs(&f.growth[i]))
            .map(|x| growth_vals(Some(&x)))
            .collect();
        let rows_b: Vec<[f64; 9]> = g
            .members
            .iter()
            .filter_map(|&i| bs(&f.bending[i]))
            .map(|x| bending_vals(Some(&x)))
            .collect();
        let (gm, ge) = col_mean_sem(&rows_g);
        let (bm, be) = col_mean_sem(&rows_b);
        let (pg, pb) = (gs(&g.growth), bs(&g.bending));
        // How many of the seedlings are behind each row's numbers
        let count = |of: &dyn Fn(usize) -> bool| g.members.iter().filter(|&&i| of(i)).count();
        let curves = (count(&|i| vel(i).is_some()), count(&|i| ang(i).is_some()));
        let fits = (rows_g.len(), rows_b.len());
        for (kind, gv, bv, n) in [
            (
                "fit of the mean curve",
                growth_vals(pg.as_ref()),
                bending_vals(pb.as_ref()),
                curves,
            ),
            ("mean of the seedling fits", gm, bm, fits),
            ("sem of the seedling fits", ge, be, fits),
        ] {
            write!(s, "{name},{kind},{},{}", g.members.len(), list.join(" ")).unwrap();
            push_vals(&mut s, &gv);
            push_vals(&mut s, &bv);
            writeln!(s, ",{},{}", n.0, n.1).unwrap();
        }
        jg.push(json!({"name": g.name, "seedlings": g.members.iter().map(|&i| num(i)).collect::<Vec<_>>(),
            "growth": pg, "bending": pb, "growth_params": g.growth.as_ref().map(|x| x.params),
            "bending_params": g.bending.as_ref().map(|x| x.params),
            "growth_mean_of_seedlings": gm.to_vec(), "growth_sem_of_seedlings": ge.to_vec(),
            "bending_mean_of_seedlings": bm.to_vec(), "bending_sem_of_seedlings": be.to_vec()}));

        // Mean curves of the group with its fit
        let mv: Vec<&[f64]> = g.members.iter().filter_map(|&i| vel(i)).collect();
        let mr: Vec<&[f64]> = g.members.iter().filter_map(|&i| rg(i)).collect();
        let ma: Vec<&[f64]> = g.members.iter().filter_map(|&i| ang(i)).collect();
        let nan_d = vec![f64::NAN; dist.len()];
        let nan_h = vec![f64::NAN; nf];
        let ms = |rows: &[&[f64]], nan: &[f64]| {
            if rows.is_empty() {
                (nan.to_vec(), nan.to_vec(), vec![0.0; nan.len()])
            } else {
                mean_sem(rows)
            }
        };
        let (vm, ve, vn) = ms(&mv, &nan_d);
        let (rm, re, rn) = ms(&mr, &nan_d);
        let (am, ae, an) = ms(&ma, &nan_h);
        let vfit: Vec<f64> = g.growth.as_ref().map_or(nan_d.clone(), |x| {
            dist.iter().map(|&d| growth_curve(d, &x.params)).collect()
        });
        let rfit: Vec<f64> = g
            .growth
            .as_ref()
            .map_or(nan_d.clone(), |x| regr_curve(&x.params, &dist));
        let afit: Vec<f64> = g.bending.as_ref().map_or(nan_h.clone(), |x| {
            hours.iter().map(|&t| bending_curve(t, &x.params)).collect()
        });
        write!(cv, ",{name}_mean,{name}_sem,{name}_n,{name}_fit").unwrap();
        write!(cr, ",{name}_mean,{name}_sem,{name}_n,{name}_fit").unwrap();
        write!(ca, ",{name}_mean,{name}_sem,{name}_n,{name}_fit").unwrap();
        overlay.push((
            g.name.clone(),
            [
                (vm.clone(), ve.clone(), mv.len()),
                (rm.clone(), re.clone(), mr.len()),
                (am.clone(), ae.clone(), ma.len()),
            ],
        ));
        cvd.extend([vm.clone(), ve.clone(), vn, vfit.clone()]);
        crd.extend([rm.clone(), re.clone(), rn, rfit.clone()]);
        cad.extend([am.clone(), ae.clone(), an, afit.clone()]);

        let mut panels = Vec::new();
        if !mv.is_empty() {
            panels.push(LinePanel {
                title: format!("{}: velocity (mm / h)\n{} seedlings", g.name, mv.len()),
                ylabel: "mm / h".into(),
                hours: &dist,
                mean: &vm,
                sem: &ve,
                others: mv.clone(),
                range: [0.0, 0.0],
                xlabel: "distance from the apex (mm)".into(),
                fit: g.growth.is_some().then_some(&vfit[..]),
                series: Vec::new(),
                colour: Some(cfg.group_colour(&g.name)),
            });
        }
        if !mr.is_empty() {
            panels.push(LinePanel {
                title: format!("{}: REGR (% / h)\n{} seedlings", g.name, mr.len()),
                ylabel: "% / h".into(),
                hours: &dist,
                mean: &rm,
                sem: &re,
                others: mr.clone(),
                range: [0.0, 0.0],
                xlabel: "distance from the apex (mm)".into(),
                fit: g.growth.is_some().then_some(&rfit[..]),
                series: Vec::new(),
                colour: Some(cfg.group_colour(&g.name)),
            });
        }
        if !ma.is_empty() {
            panels.push(LinePanel {
                title: format!("{}: tip angle (deg)\n{} seedlings", g.name, ma.len()),
                ylabel: "angle (deg)".into(),
                hours: &hours,
                mean: &am,
                sem: &ae,
                others: ma.clone(),
                range: cfg.plot.tip_angle_range,
                xlabel: String::new(),
                fit: g.bending.is_some().then_some(&afit[..]),
                series: Vec::new(),
                colour: Some(cfg.group_colour(&g.name)),
            });
        }
        if !panels.is_empty() {
            line_figure(&panels, None, &plots.join(format!("group_{name}.png")))?;
        }
    }
    write(&raw.join("groups.csv"), &s)?;

    // All groups in one figure: mean +- sem of each, a colour per group
    let series = |k: usize| -> Vec<crate::plot::Series> {
        overlay
            .iter()
            .filter(|(_, c)| c[k].2 > 0)
            .map(|(name, c)| crate::plot::Series {
                name: format!("{name} (n = {})", c[k].2),
                mean: &c[k].0,
                sem: &c[k].1,
                colour: cfg.group_colour(name),
            })
            .collect()
    };
    let none_d = vec![f64::NAN; dist.len()];
    let none_h = vec![f64::NAN; nf];
    let mut panels = Vec::new();
    for (k, title, ylabel, x, empty, range, xlabel) in [
        (
            0,
            "velocity (mm / h)",
            "mm / h",
            &dist,
            &none_d,
            [0.0, 0.0],
            "distance from the apex (mm)",
        ),
        (
            1,
            "REGR (% / h)",
            "% / h",
            &dist,
            &none_d,
            [0.0, 0.0],
            "distance from the apex (mm)",
        ),
        (
            2,
            "tip angle (deg)",
            "angle (deg)",
            &hours,
            &none_h,
            cfg.plot.tip_angle_range,
            "",
        ),
    ] {
        let sr = series(k);
        if sr.is_empty() {
            continue;
        }
        panels.push(LinePanel {
            title: format!("Groups: {title}\nmean +- standard error"),
            ylabel: ylabel.into(),
            hours: x,
            mean: empty,
            sem: empty,
            others: Vec::new(),
            range,
            xlabel: xlabel.into(),
            fit: None,
            series: sr,
            colour: None,
        });
    }
    if !panels.is_empty() {
        line_figure(&panels, None, &plots.join("groups_overlay.png"))?;
    }
    let table = |head: String, x: Vec<String>, cols: &[Vec<f64>]| {
        let mut s = head;
        s.push('\n');
        for (k, xv) in x.iter().enumerate() {
            s.push_str(xv);
            for c in cols {
                write!(s, ",{:.6e}", c[k]).unwrap();
            }
            s.push('\n');
        }
        s
    };
    let xd: Vec<String> = dist.iter().map(|x| format!("{x:.4}")).collect();
    let xh: Vec<String> = hours
        .iter()
        .enumerate()
        .map(|(k, t)| format!("{},{t:.4}", k + 1))
        .collect();
    if cfg.growth.regr {
        write(
            &raw.join("groups_velocity.csv"),
            &table(cv, xd.clone(), &cvd),
        )?;
        write(&raw.join("groups_regr.csv"), &table(cr, xd, &crd))?;
    }
    if r.bending.as_ref().is_some_and(|b| b.tip_angle.is_some()) {
        write(&raw.join("groups_tip_angle.csv"), &table(ca, xh, &cad))?;
    }
    res["fits"] = json!({"seedlings": js, "groups": jg,
        "about": "growth: v(x) = vmax (1 + exp(-k (x - x0)))^(-1/n), x mm from the apex, v mm / h. bending: angle(t) = a0 + amp / (1 + exp(-(t - t_half) / width)), t hours, degrees [bending_params: a0, amp, t_half, width]; reported as Prism's four-parameter logistic Y = bottom + (top - bottom) / (1 + 10^((ec50 - X) * hillslope)), X hours: bottom = a0, top = a0 + amp, ec50 = t_half, hillslope = 1 / (width ln 10). *_params: the fitted parameters in that order."});
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_colours_by_group() {
        let flagged = Use::Flagged("few matches".into());
        let c = PlateConfig::parse("[groups]\nA = [1, 2]\nB = [3]\n").unwrap();
        assert_eq!(overview_colour(&c, &Use::Used, 1), c.group_colour("A"));
        assert_eq!(overview_colour(&c, &Use::Used, 3), c.group_colour("B"));
        assert_eq!(overview_colour(&c, &Use::Used, 4), RED);
        assert_eq!(overview_colour(&c, &flagged, 4), RED);
        assert_eq!(overview_colour(&c, &Use::Dropped("".into()), 4), BROWN);
        assert_eq!(overview_colour(&c, &Use::NotSelected, 4), GREY);
        // Without groups: how each is used
        let c = PlateConfig::default();
        assert_eq!(overview_colour(&c, &Use::Used, 1), RED);
        assert_eq!(overview_colour(&c, &flagged, 1), ORANGE);
    }

    #[test]
    fn legend_groups_wrap() {
        let pic = Picture::new(1, 1).unwrap();
        let g: Vec<(String, [u8; 3])> =
            (0..9).map(|i| (format!("genotype {i}"), RED)).collect();
        let rows = legend_groups(&pic, &g, 15.0, 400.0);
        assert!(rows.len() > 1);
        assert_eq!(rows.iter().map(Vec::len).sum::<usize>(), 9);
        for r in &rows {
            let (x, name, _) = r.last().unwrap();
            let end = x + square_width(&pic, 15.0) + pic.text_width(name, 15.0);
            assert!(r[0].0 == 0.0 && end <= 400.0);
        }
    }

    #[test]
    fn csv_text_quotes_only_when_needed() {
        assert_eq!(csv_text(""), "");
        assert_eq!(csv_text("few matches; no growth"), "few matches; no growth");
        assert_eq!(
            csv_text("fragment [4.2 mm, typical 15.2 mm]"),
            "\"fragment [4.2 mm, typical 15.2 mm]\""
        );
        assert_eq!(csv_text("a \"b\""), "\"a \"\"b\"\"\"");
    }
}
