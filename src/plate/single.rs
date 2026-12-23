//! The results of an experiment of one photo, e.g. the last one, for the
//! final bending: there is no time, so instead of curves over time a dot
//! per seedling and the curvature along the stem. Growth, change since the
//! first photo and fitted curves need more photos and are left out.
//!
//! - `raw_data/bending_per_seedling.csv`: a row per seedling with its tip
//!   angle and the length of its midline
//! - `raw_data/bending_groups.csv`: with groups: mean, standard error,
//!   standard deviation and number of seedlings of each
//! - `plots/tip_angle.png`: a dot per seedling, a column per group
//! - `plots/curvature.png`: mean curvature over the distance from the
//!   apex, a line per group

use super::output::{clean, use_name, write};
use super::{PlateConfig, PlateResult};
use crate::bending::{mean_sem, Bending};
use crate::plot::{dot_figure, line_figure, Dots, LinePanel, Series};
use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

/// The columns of the figures: each group [or all analysed seedlings] with
/// its colour and its analysed seedlings [index into the tracks].
fn columns(cfg: &PlateConfig, r: &PlateResult, b: &Bending) -> Vec<(String, [u8; 3], Vec<usize>)> {
    if cfg.groups.0.is_empty() {
        let blue = crate::plot::SERIES_COLOURS[0];
        return vec![("all seedlings".into(), blue, b.averaged.clone())];
    }
    (cfg.groups.0.iter())
        .map(|(name, numbers)| {
            let of = |i: &usize| numbers.contains(&r.tracks[*i].number);
            let members = b.averaged.iter().copied().filter(of).collect();
            (name.clone(), cfg.group_colour(name), members)
        })
        .collect()
}

pub(super) fn write_all(cfg: &PlateConfig, r: &PlateResult, raw: &Path, plots: &Path) -> Result<()> {
    let Some(b) = &r.bending else { return Ok(()) };
    let side = if b.params.sign().unwrap_or(1.0) > 0.0 {
        "right"
    } else {
        "left"
    };
    let columns = columns(cfg, r, b);
    let grouped = !cfg.groups.0.is_empty();
    if b.tip_angle.is_some() {
        let angle = |i: usize| b.seedlings[i].tip_angle[0];
        let mut s = String::from("seedling,group,use,tip_angle_deg,length_mm\n");
        for (i, (t, u)) in r.tracks.iter().zip(&r.uses).enumerate() {
            let Some(d) = &t.frames[0] else { continue };
            writeln!(
                s,
                "{},{},{},{:.4},{:.4}",
                t.number,
                cfg.groups.of(t.number).map(clean).unwrap_or_default(),
                use_name(u),
                angle(i),
                super::detect::arc_len(&d.path) / cfg.detection.pix_per_mm
            )
            .unwrap();
        }
        write(&raw.join("bending_per_seedling.csv"), &s)?;

        let mut s = String::from("group,mean_deg,sem_deg,sd_deg,n\n");
        let mut dots = Vec::new();
        for (name, colour, members) in &columns {
            let v: Vec<f64> = members.iter().map(|&i| angle(i)).collect();
            let (mean, sem, n) = mean_sem(v.iter().copied());
            writeln!(
                s,
                "{},{mean:.4},{sem:.4},{:.4},{n}",
                clean(name),
                sem * n.sqrt()
            )
            .unwrap();
            dots.push(Dots {
                name: name.clone(),
                colour: *colour,
                values: (members.iter().zip(v))
                    .map(|(&i, v)| (r.tracks[i].number.to_string(), v))
                    .collect(),
                mean,
                sem,
            });
        }
        if grouped {
            write(&raw.join("bending_groups.csv"), &s)?;
        }
        dot_figure(
            &format!("Tip angle (deg, 0 = upright, + = {side})\nmean +- standard error"),
            "angle (deg)",
            cfg.plot.tip_angle_range,
            &dots,
            &plots.join("tip_angle.png"),
        )?;
    }
    if b.curvature.is_some() {
        let dist = b.distance_mm();
        // Mean and standard error at each distance, a line per group
        let curves: Vec<(String, [u8; 3], Vec<f64>, Vec<f64>)> = (columns.iter())
            .filter(|c| !c.2.is_empty())
            .map(|(name, colour, members)| {
                let of = |k: usize| {
                    let maps = members.iter().filter_map(|&i| b.seedlings[i].curvature.as_ref());
                    mean_sem(maps.map(|m| m.get(k, 0)))
                };
                let (m, e) = (0..dist.len()).map(of).map(|v| (v.0, v.1)).unzip();
                (format!("{name} (n = {})", members.len()), *colour, m, e)
            })
            .collect();
        let none = vec![f64::NAN; dist.len()];
        line_figure(
            &[LinePanel {
                title: format!("Curvature (deg / mm, + = {side})\nmean +- standard error"),
                ylabel: "deg / mm".into(),
                hours: &dist,
                mean: &none,
                sem: &none,
                others: Vec::new(),
                range: [0.0, 0.0],
                xlabel: "distance from the apex (mm)".into(),
                fit: None,
                series: (curves.iter())
                    .map(|(name, colour, mean, sem)| Series {
                        name: name.clone(),
                        mean,
                        sem,
                        colour: *colour,
                    })
                    .collect(),
                colour: None,
            }],
            None,
            &plots.join("curvature.png"),
        )?;
    }
    Ok(())
}
