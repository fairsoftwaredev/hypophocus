//! Cut points: where each midline was cut, and corrections by hand.
//!
//! Every run writes `cuts.json` to the output folder: for each seedling and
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
//! A point further than 1 mm from the seedling's midline is ignored with a
//! warning [e.g. after a change of settings has renumbered the seedlings].

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// File name of the corrections, in the output folder
pub const CORRECTIONS: &str = "cut_corrections.json";
/// File name of the cut points a run used, in the output folder
pub const CUTS: &str = "cuts.json";

/// Which end of the midline a cut is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

/// The contents of `cut_corrections.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corrections {
    pub version: u32,
    pub corrections: Vec<Correction>,
}

impl Default for Corrections {
    fn default() -> Self {
        Corrections {
            version: 1,
            corrections: Vec::new(),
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
        std::fs::write(path, s + "\n")
            .with_context(|| format!("could not write {}", path.display()))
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
    /// all of them]; returns how many were removed.
    pub fn remove(
        &mut self,
        image: Option<&str>,
        seedling: Option<usize>,
        cut: Option<End>,
    ) -> usize {
        let image = image.map(image_name);
        let before = self.corrections.len();
        self.corrections.retain(|c| {
            let hit = image.as_ref().map_or(true, |i| *i == c.image)
                && seedling.map_or(true, |s| s == c.seedling)
                && cut.map_or(true, |e| e == c.cut);
            !hit
        });
        before - self.corrections.len()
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

#[cfg(test)]
mod tests {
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
        assert_eq!(k.remove(Some("A.tif"), None, None), 2);
        assert_eq!(k.corrections, vec![c("B", 1, End::Top, 4.0)]);
        // all
        assert_eq!(k.remove(None, None, None), 1);
        assert!(k.corrections.is_empty());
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
}
