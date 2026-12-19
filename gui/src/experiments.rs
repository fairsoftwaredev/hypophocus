//! Experiments: one folder each, with its own plate.toml, under one main
//! folder [Documents/HypoQuantyl unless HQ_EXPERIMENTS names another].

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

/// Name of the settings file in each experiment folder
pub const SETTINGS: &str = "plate.toml";
/// Results folder in each experiment folder [relative to plate.toml]
const RESULTS: &str = "results";

/// The folder that holds all experiments.
pub fn base_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("HQ_EXPERIMENTS") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents").join("HypoQuantyl")
}

/// A folder name from what the user typed: spaces become underscores;
/// only letters, digits, - and _ are allowed.
pub fn folder_name(typed: &str) -> std::result::Result<String, String> {
    let joined = typed.split_whitespace().collect::<Vec<_>>().join("_");
    if joined.is_empty() {
        return Err("Please enter a name.".into());
    }
    if let Some(c) = joined
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || *c == '_' || *c == '-'))
    {
        return Err(format!(
            "'{c}' is not allowed: use letters [a-z, A-Z], digits, - and _ only."
        ));
    }
    if joined.len() > 64 {
        return Err("Please use at most 64 characters.".into());
    }
    Ok(joined)
}

/// The experiments in `base` [folders with a plate.toml], by name.
pub fn list(base: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(base)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().join(SETTINGS).is_file())
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

/// Make a new experiment folder with a fresh plate.toml; returns its
/// folder name.
pub fn create(base: &Path, typed: &str) -> Result<String> {
    let name = folder_name(typed).map_err(anyhow::Error::msg)?;
    let dir = base.join(&name);
    if dir.exists() {
        bail!("An experiment or folder named {name} exists already.");
    }
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("could not make the folder {}", dir.display()))?;
    let mut doc: DocumentMut = hypoquantyl::plate::TEMPLATE
        .parse()
        .context("the settings template is not valid TOML")?;
    set(&mut doc, "data", "output", RESULTS);
    std::fs::write(dir.join(SETTINGS), doc.to_string())
        .with_context(|| format!("could not write {}", dir.join(SETTINGS).display()))?;
    Ok(name)
}

/// The settings the window edits.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Folder with the photos ["" : not chosen yet]
    pub images: String,
    pub extension: String,
    pub pix_per_mm: f64,
    pub hours_per_frame: f64,
}

pub fn read_settings(toml: &Path) -> Result<Settings> {
    let doc = read(toml)?;
    let s = |t: &str, k: &str| {
        doc.get(t)
            .and_then(|t| t.get(k))
            .and_then(Item::as_str)
            .map(str::to_string)
    };
    let f = |t: &str, k: &str| {
        doc.get(t)
            .and_then(|t| t.get(k))
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
    };
    Ok(Settings {
        images: s("data", "images").unwrap_or_default(),
        extension: s("data", "extension").unwrap_or_else(|| "tif".into()),
        pix_per_mm: f("detection", "pix_per_mm").unwrap_or(30.0),
        hours_per_frame: f("data", "hours_per_frame").unwrap_or(1.0),
    })
}

/// Write the settings into plate.toml, keeping everything else in it
/// [comments included].
pub fn write_settings(toml: &Path, st: &Settings) -> Result<()> {
    let mut doc = read(toml)?;
    set(&mut doc, "data", "images", st.images.as_str());
    set(&mut doc, "data", "extension", st.extension.as_str());
    set(&mut doc, "data", "hours_per_frame", st.hours_per_frame);
    set(&mut doc, "detection", "pix_per_mm", st.pix_per_mm);
    std::fs::write(toml, doc.to_string())
        .with_context(|| format!("could not write {}", toml.display()))
}

/// `select`, `exclude`, `[groups]` and `[group_colours]` of plate.toml.
pub fn read_picked(toml: &Path) -> Result<crate::seedlings::Picked> {
    let doc = read(toml)?;
    let nums = |a: Option<&toml_edit::Array>| -> Vec<usize> {
        a.map(|a| {
            a.iter()
                .filter_map(|v| v.as_integer())
                .filter(|&n| n >= 1)
                .map(|n| n as usize)
                .collect()
        })
        .unwrap_or_default()
    };
    let arr = |k: &str| {
        doc.get("data")
            .and_then(|t| t.get(k))
            .and_then(Item::as_array)
    };
    let groups = doc
        .get("groups")
        .and_then(Item::as_table_like)
        .map(|t| {
            t.iter()
                .map(|(name, v)| (name.to_string(), nums(v.as_array())))
                .collect()
        })
        .unwrap_or_default();
    let colours = doc
        .get("group_colours")
        .and_then(Item::as_table_like)
        .map(|t| {
            t.iter()
                .filter_map(|(name, v)| {
                    let c = hypoquantyl::plot::parse_hex(v.as_str()?)?;
                    Some((name.to_string(), c))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(crate::seedlings::Picked {
        include: nums(arr("select")),
        exclude: nums(arr("exclude")),
        groups,
        colours,
    })
}

/// Write `select`, `exclude`, `[groups]` and `[group_colours]` into
/// plate.toml, keeping
/// everything else in it [comments included].
pub fn write_picked(toml: &Path, p: &crate::seedlings::Picked) -> Result<()> {
    let mut doc = read(toml)?;
    let array = |v: &[usize]| -> Value {
        Value::Array(v.iter().map(|&n| n as i64).collect::<toml_edit::Array>())
    };
    set(&mut doc, "data", "select", array(&p.include));
    set(&mut doc, "data", "exclude", array(&p.exclude));
    if !doc.get("groups").is_some_and(Item::is_table) {
        doc["groups"] = toml_edit::table();
    }
    let t = doc["groups"].as_table_mut().unwrap();
    // The comment above the first group stays above the first group
    let first = t
        .iter()
        .next()
        .map(|(k, _)| k.to_string())
        .and_then(|k| t.key(&k).map(|k| k.leaf_decor().clone()));
    t.clear();
    for (name, v) in &p.groups {
        t.insert(name, Item::Value(array(v)));
    }
    if let (Some(decor), Some((mut k, _))) = (first, t.iter_mut().next()) {
        *k.leaf_decor_mut() = decor;
    }
    // Colours of the groups there are, in their order
    let colours: Vec<(&String, [u8; 3])> = p
        .groups
        .iter()
        .filter_map(|(name, _)| Some((name, *p.colours.get(name)?)))
        .collect();
    if colours.is_empty() {
        // Kept empty, with its comments, if it is there
        if let Some(t) = doc.get_mut("group_colours").and_then(Item::as_table_mut) {
            t.clear();
        }
    } else {
        if !doc.get("group_colours").is_some_and(Item::is_table) {
            let mut t = toml_edit::Table::new();
            t.decor_mut()
                .set_prefix("\n# colours of the groups in the graphs, the timelapse and the app\n");
            doc["group_colours"] = Item::Table(t);
        }
        let t = doc["group_colours"].as_table_mut().unwrap();
        t.clear();
        for (name, c) in colours {
            t.insert(name, toml_edit::value(hypoquantyl::plot::hex(c)));
        }
    }
    std::fs::write(toml, doc.to_string())
        .with_context(|| format!("could not write {}", toml.display()))
}

fn read(toml: &Path) -> Result<DocumentMut> {
    let s = std::fs::read_to_string(toml)
        .with_context(|| format!("could not read {}", toml.display()))?;
    s.parse::<DocumentMut>()
        .with_context(|| format!("{} is not valid TOML", toml.display()))
}

/// Set `table.key`, keeping the comment after the old value.
fn set(doc: &mut DocumentMut, table: &str, key: &str, v: impl Into<Value>) {
    if doc.get(table).is_none() {
        doc[table] = toml_edit::table();
    }
    let item = &mut doc[table][key];
    let mut nv: Value = v.into();
    if let Some(old) = item.as_value() {
        *nv.decor_mut() = old.decor().clone();
    }
    *item = Item::Value(nv);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names() {
        assert_eq!(
            folder_name("  Doro  phot1 run 2 ").unwrap(),
            "Doro_phot1_run_2"
        );
        assert_eq!(folder_name("cry1-2024_03").unwrap(), "cry1-2024_03");
        assert!(folder_name("   ").is_err());
        assert!(folder_name("a/b").is_err());
        assert!(folder_name("Sätze").is_err());
    }

    #[test]
    fn create_and_edit_keeps_comments() {
        let base = std::env::temp_dir().join(format!("hq-gui-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let name = create(&base, "my experiment").unwrap();
        assert_eq!(name, "my_experiment");
        assert_eq!(list(&base), vec!["my_experiment".to_string()]);
        assert!(create(&base, "my experiment").is_err());
        let toml = base.join(&name).join(SETTINGS);
        let mut st = read_settings(&toml).unwrap();
        assert_eq!(st.images, "");
        st.images = "/data/plate 1".into();
        st.pix_per_mm = 31.5;
        st.hours_per_frame = 0.5;
        write_settings(&toml, &st).unwrap();
        assert_eq!(read_settings(&toml).unwrap(), st);
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(text.contains("# folder with the frames"));
        assert!(text.contains("output = \"results\""));
        // hq reads it, with the results in the experiment folder
        let cfg = hypoquantyl::plate::PlateConfig::load(&toml).unwrap();
        assert_eq!(cfg.detection.pix_per_mm, 31.5);
        assert!(cfg
            .result_dir()
            .starts_with(base.join(&name).join("results")));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn groups_round_trip_and_hq_reads_them() {
        use crate::seedlings::Picked;
        let base = std::env::temp_dir().join(format!("hq-gui-groups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let name = create(&base, "g").unwrap();
        let toml = base.join(&name).join(SETTINGS);
        assert_eq!(read_picked(&toml).unwrap(), Picked::default());
        let p = Picked {
            include: vec![],
            exclude: vec![9, 2],
            groups: vec![("Col-0".into(), vec![3, 4]), ("phot 1".into(), vec![15])],
            colours: [("phot 1".to_string(), [204, 121, 167])].into(),
        };
        write_picked(&toml, &p).unwrap();
        assert_eq!(read_picked(&toml).unwrap(), p);
        let cfg = hypoquantyl::plate::PlateConfig::load(&toml).unwrap();
        assert_eq!(cfg.group_colour("phot 1"), [204, 121, 167]);
        assert_eq!(
            cfg.group_colour("Col-0"),
            hypoquantyl::plot::SERIES_COLOURS[0]
        );
        // Again, fewer groups: the others go
        let q = Picked {
            groups: vec![("phot 1".into(), vec![15, 16])],
            colours: Default::default(),
            ..p.clone()
        };
        write_picked(&toml, &q).unwrap();
        assert_eq!(read_picked(&toml).unwrap(), q);
        let cfg = hypoquantyl::plate::PlateConfig::load(&toml).unwrap();
        assert!(cfg.group_colours.is_empty(), "no colours: none left");
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(
            text.contains("seedling numbers to analyse"),
            "comments kept"
        );
        let cfg = hypoquantyl::plate::PlateConfig::load(&toml).unwrap();
        assert_eq!(cfg.data.exclude, vec![9, 2]);
        assert_eq!(cfg.groups.of(16), Some("phot 1"));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
