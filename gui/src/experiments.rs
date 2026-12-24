//! Experiments. Each lives in its photo folder: `configuration/` holds
//! its settings [`settings.toml`, with the experiment's name], the cut
//! corrections and what the app reads back [`cuts.json`, `midlines.json`];
//! `results/` the results. So a photo folder can be copied or shared as a
//! whole. The app only remembers which experiments were opened, its
//! appearance and the memory for the photos, in `experiments.toml` in its
//! own folder [Documents/HypoPhocus unless HYPOPHOCUS_EXPERIMENTS names
//! another; on Windows the Documents folder the system names, e.g. one
//! moved to OneDrive].

use anyhow::{bail, Context, Result};
use hypophocus::files::{replace, set_aside};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

/// Name of the settings file
pub const SETTINGS: &str = "settings.toml";
/// Folder of the settings in the photo folder
pub const CONFIGURATION: &str = "configuration";
/// The list of experiments opened, in the app's folder
const LIST: &str = "experiments.toml";
/// Memory for the photos, unless something else is chosen [GB]
pub const PHOTO_MEMORY: f64 = 1.0;

/// The app's own folder.
pub fn base_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("HYPOPHOCUS_EXPERIMENTS") {
        return PathBuf::from(d);
    }
    documents().join("HypoPhocus")
}

/// The user's Documents folder. On Windows the system says where it is
/// [it follows a Documents folder moved to OneDrive or by IT]; elsewhere,
/// and if Windows does not answer, the Documents folder in the home folder.
fn documents() -> PathBuf {
    known_documents().unwrap_or_else(|| {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Documents")
    })
}

#[cfg(windows)]
fn known_documents() -> Option<PathBuf> {
    dirs::document_dir()
}

#[cfg(not(windows))]
fn known_documents() -> Option<PathBuf> {
    None
}

/// The settings file of the experiment in photo folder `photos`.
pub fn settings_file(photos: &Path) -> PathBuf {
    photos.join(CONFIGURATION).join(SETTINGS)
}

/// An experiment in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    /// Its settings file
    pub toml: PathBuf,
    /// The settings file is there [not moved or deleted]
    pub found: bool,
}

/// The name of the experiment of settings file `toml`: as written in it,
/// else the photo folder's name.
pub fn name_of(toml: &Path) -> String {
    let written = std::fs::read_to_string(toml)
        .ok()
        .and_then(|s| s.parse::<DocumentMut>().ok())
        .and_then(|d| {
            d.get("experiment")
                .and_then(|t| t.get("name"))
                .and_then(Item::as_str)
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty());
    written.unwrap_or_else(|| {
        let dir = toml.parent().unwrap_or(Path::new(""));
        let dir = if dir.file_name().is_some_and(|n| n == CONFIGURATION) {
            dir.parent().unwrap_or(dir)
        } else {
            dir
        };
        dir.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "experiment".into())
    })
}

/// The app's own file; None: there is none yet. An error when it can't be
/// read or makes no sense.
fn load_app_file(base: &Path) -> Result<Option<DocumentMut>> {
    let f = base.join(LIST);
    match std::fs::read_to_string(&f) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("could not read {}", f.display())),
        Ok(s) => {
            let doc = s.parse::<DocumentMut>();
            Ok(Some(doc.with_context(|| format!("{} is damaged", f.display()))?))
        }
    }
}

fn read_app_file(base: &Path) -> Option<DocumentMut> {
    load_app_file(base).ok().flatten()
}

/// A damaged list of experiments is renamed, to be kept, and a new one
/// started: what to tell the user, if so.
pub fn check_list(base: &Path) -> Option<String> {
    load_app_file(base).err()?;
    Some(match set_aside(&base.join(LIST)) {
        Ok(kept) => format!(
            "The list of your experiments was damaged and starts empty. The experiments \
             themselves are not lost: add each again with Open experiment... The old list \
             is kept as {}",
            kept.display()
        ),
        Err(e) => format!("The list of your experiments can't be read: {e:#}"),
    })
}

/// Light, dark or like the system, as chosen in the app [saved with the
/// list of experiments].
pub fn read_appearance(base: &Path) -> egui::ThemePreference {
    let saved =
        read_app_file(base).and_then(|d| d.get("appearance")?.as_str().map(str::to_string));
    crate::look::CHOICES
        .into_iter()
        .find(|c| saved.as_deref() == Some(c.2))
        .map_or(egui::ThemePreference::System, |c| c.0)
}

pub fn write_appearance(base: &Path, a: egui::ThemePreference) -> Result<()> {
    write_app_file(base, &read_list(base), a, read_photo_memory(base))
}

/// How much memory the photos may take between and during runs [GB], as
/// chosen in the app. Of this computer, not of an experiment: a photo
/// folder may be opened on another one.
pub fn read_photo_memory(base: &Path) -> f64 {
    read_app_file(base)
        .and_then(|d| {
            let v = d.get("photo_memory_gb")?;
            v.as_float().or(v.as_integer().map(|i| i as f64))
        })
        .filter(|gb| (0.0..=1024.0).contains(gb))
        .unwrap_or(PHOTO_MEMORY)
}

pub fn write_photo_memory(base: &Path, gb: f64) -> Result<()> {
    write_app_file(base, &read_list(base), read_appearance(base), gb)
}

fn read_list(base: &Path) -> Vec<PathBuf> {
    read_app_file(base)
        .and_then(|d| {
            d.get("experiments").and_then(Item::as_array).map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .map(PathBuf::from)
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn write_list(base: &Path, v: &[PathBuf]) -> Result<()> {
    write_app_file(base, v, read_appearance(base), read_photo_memory(base))
}

fn write_app_file(
    base: &Path,
    v: &[PathBuf],
    appearance: egui::ThemePreference,
    photo_memory: f64,
) -> Result<()> {
    std::fs::create_dir_all(base)
        .with_context(|| format!("could not make the folder {}", base.display()))?;
    let f = base.join(LIST);
    // Never over a list that could not be read
    if load_app_file(base).is_err() {
        set_aside(&f)?;
    }
    let mut doc = DocumentMut::new();
    let a: toml_edit::Array = v.iter().map(|p| p.display().to_string()).collect();
    doc["experiments"] = toml_edit::value(a);
    doc.decor_mut().set_prefix(
        "# Settings files of the experiments opened in the app [each in\n\
         # <photo folder>/configuration/settings.toml], the app's appearance\n\
         # [system, light or dark], and how much memory the photos may take\n\
         # [GB; only changes how fast a run is]\n",
    );
    if let Some(c) = crate::look::CHOICES.iter().find(|c| c.0 == appearance) {
        doc["appearance"] = toml_edit::value(c.2);
    }
    doc["photo_memory_gb"] = toml_edit::value(photo_memory);
    replace(&f, &doc.to_string())
}

/// The experiments opened before, by name.
pub fn list(base: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = read_list(base)
        .into_iter()
        .map(|toml| Entry {
            name: name_of(&toml),
            found: toml.is_file(),
            toml,
        })
        .collect();
    v.sort_by_key(|e| e.name.to_lowercase());
    v
}

/// Add settings file `toml` to the list [once].
fn remember(base: &Path, toml: &Path) -> Result<()> {
    let mut v = read_list(base);
    if !v.iter().any(|p| p == toml) {
        v.push(toml.to_path_buf());
        write_list(base, &v)?;
    }
    Ok(())
}

/// Take settings file `toml` off the list [the files stay].
pub fn forget(base: &Path, toml: &Path) -> Result<()> {
    let v: Vec<PathBuf> = read_list(base).into_iter().filter(|p| p != toml).collect();
    write_list(base, &v)
}

/// A name for an experiment from what the user typed [spaces at the ends
/// dropped].
pub fn check_name(typed: &str) -> std::result::Result<String, String> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Please enter a name.".into());
    }
    if name.chars().count() > 64 {
        return Err("Please use at most 64 characters.".into());
    }
    Ok(name)
}

/// The extension of the photos in `dir`, if any are there.
fn photo_extension(dir: &Path) -> Option<String> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut exts: Vec<String> = rd
        .filter_map(|x| x.ok())
        .filter(|x| !x.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|x| {
            x.path()
                .extension()
                .map(|s| s.to_string_lossy().to_lowercase())
        })
        .filter(|x| ["tif", "tiff", "png", "jpg", "jpeg", "bmp"].contains(&x.as_str()))
        .collect();
    exts.sort();
    // The most common one
    let mut best: Option<(usize, String)> = None;
    for e in &exts {
        let n = exts.iter().filter(|x| *x == e).count();
        if best.as_ref().map_or(true, |b| n > b.0) {
            best = Some((n, e.clone()));
        }
    }
    best.map(|b| b.1)
}

/// A new experiment called `typed` for the photos in `photos`: its
/// settings in `photos`/configuration, remembered in the list. Returns
/// the settings file.
pub fn create(base: &Path, typed: &str, photos: &Path) -> Result<PathBuf> {
    let name = check_name(typed).map_err(anyhow::Error::msg)?;
    if list(base)
        .iter()
        .any(|e| e.name.to_lowercase() == name.to_lowercase())
    {
        bail!("There is an experiment named {name} already.");
    }
    let toml = settings_file(photos);
    if toml.exists() {
        bail!(
            "This photo folder has an experiment already [{}]: open it with \"Open experiment...\".",
            name_of(&toml)
        );
    }
    let ext = photo_extension(photos)
        .with_context(|| format!("There are no photos in {}.", photos.display()))?;
    let dir = toml.parent().unwrap();
    std::fs::create_dir_all(dir)
        .with_context(|| format!("could not make the folder {}", dir.display()))?;
    let mut doc: DocumentMut = hypophocus::plate::TEMPLATE
        .parse()
        .context("the settings template is not valid TOML")?;
    set(&mut doc, "experiment", "name", name.as_str());
    set(&mut doc, "data", "extension", ext.as_str());
    std::fs::write(&toml, doc.to_string())
        .with_context(|| format!("could not write {}", toml.display()))?;
    remember(base, &toml)?;
    Ok(toml)
}

/// An experiment made before or elsewhere [e.g. a photo folder copied
/// from someone else]: `picked` is its photo folder, its configuration
/// folder or a folder with a settings.toml. Remembered in the list; returns
/// the settings file.
pub fn open_existing(base: &Path, picked: &Path) -> Result<PathBuf> {
    let toml = [settings_file(picked), picked.join(SETTINGS)]
        .into_iter()
        .find(|t| t.is_file())
        .with_context(|| {
            format!(
                "There is no experiment in {}: choose the photo folder of one [it has a folder named {CONFIGURATION}], or make a new one.",
                picked.display()
            )
        })?;
    let toml = toml.canonicalize().unwrap_or(toml);
    hypophocus::plate::PlateConfig::load(&toml)?;
    remember(base, &toml)?;
    Ok(toml)
}

/// The settings the window edits.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Folder with the photos [relative: to the settings file]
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

/// Write the settings into settings.toml, keeping everything else in it
/// [comments included].
pub fn write_settings(toml: &Path, st: &Settings) -> Result<()> {
    let mut doc = read(toml)?;
    set(&mut doc, "data", "images", st.images.as_str());
    set(&mut doc, "data", "extension", st.extension.as_str());
    set(&mut doc, "data", "hours_per_frame", st.hours_per_frame);
    set(&mut doc, "detection", "pix_per_mm", st.pix_per_mm);
    replace(toml, &doc.to_string())
}

/// Every setting as `hypophocus run` would read it from settings.toml
/// [paths as written there].
pub fn read_config(toml: &Path) -> Result<serde_json::Value> {
    let s = std::fs::read_to_string(toml)
        .with_context(|| format!("could not read {}", toml.display()))?;
    Ok(serde_json::to_value(hypophocus::plate::PlateConfig::parse(&s)?)?)
}

/// Settings [table and key, new value: a yes/no, number, text or a list
/// of numbers] written into settings.toml, keeping everything else in it.
/// Nothing is written when `hypophocus run` would not take the result.
pub fn write_values(
    toml: &Path,
    values: &[((&'static str, &'static str), serde_json::Value)],
) -> Result<()> {
    fn value(v: &serde_json::Value) -> Result<Value> {
        Ok(match v {
            serde_json::Value::Bool(b) => (*b).into(),
            serde_json::Value::String(s) => s.as_str().into(),
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(i) => i.into(),
                None => n.as_f64().context("not a number")?.into(),
            },
            serde_json::Value::Array(a) => {
                Value::Array(a.iter().map(value).collect::<Result<toml_edit::Array>>()?)
            }
            _ => bail!("not a value for a setting: {v}"),
        })
    }
    let mut doc = read(toml)?;
    for ((table, key), v) in values {
        set(&mut doc, table, key, value(v)?);
    }
    let text = doc.to_string();
    hypophocus::plate::PlateConfig::parse(&text)?;
    replace(toml, &text)
}

/// `select`, `exclude`, `[groups]` and `[group_colours]` of settings.toml.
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
                    let c = hypophocus::plot::parse_hex(v.as_str()?)?;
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
/// settings.toml, keeping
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
            t.insert(name, toml_edit::value(hypophocus::plot::hex(c)));
        }
    }
    replace(toml, &doc.to_string())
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

    /// A photo folder with two small photos, in a fresh temporary folder.
    pub(crate) fn photos(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("hypophocus-app-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let photos = root.join("plate 1");
        std::fs::create_dir_all(&photos).unwrap();
        for i in 0..2 {
            std::fs::write(photos.join(format!("p{i}.TIF")), b"").unwrap();
        }
        (root.join("app"), photos)
    }

    #[test]
    fn names() {
        assert_eq!(
            check_name("  Doro  phot1 run 2 ").unwrap(),
            "Doro phot1 run 2"
        );
        assert_eq!(check_name("Sätze/2").unwrap(), "Sätze/2");
        assert!(check_name("   ").is_err());
    }

    #[test]
    fn create_open_and_share() {
        let (base, photos) = photos("create");
        assert!(list(&base).is_empty());
        let toml = create(&base, " my  experiment ", &photos).unwrap();
        assert_eq!(toml, photos.join("configuration").join("settings.toml"));
        let l = list(&base);
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].name.as_str(), l[0].found), ("my experiment", true));
        assert!(
            create(&base, "My Experiment", &photos).is_err(),
            "name taken"
        );
        assert!(create(&base, "other", &photos).is_err(), "folder taken");
        // Settings: edited with the comments kept, the photos in ..
        let mut st = read_settings(&toml).unwrap();
        assert_eq!((st.images.as_str(), st.extension.as_str()), ("..", "tif"));
        st.pix_per_mm = 31.5;
        st.hours_per_frame = 0.5;
        write_settings(&toml, &st).unwrap();
        assert_eq!(read_settings(&toml).unwrap(), st);
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(text.contains("# folder with the frames"));
        let cfg = hypophocus::plate::PlateConfig::load(&toml).unwrap();
        assert_eq!(cfg.detection.pix_per_mm, 31.5);
        assert_eq!(cfg.experiment.name, "my experiment");
        assert_eq!(cfg.result_dir(), photos.join("configuration/../results"));
        // Shared: the photo folder copied elsewhere, opened in another app
        let copy = base.parent().unwrap().join("copied");
        std::fs::create_dir_all(copy.join("configuration")).unwrap();
        std::fs::copy(&toml, copy.join("configuration/settings.toml")).unwrap();
        let other = base.parent().unwrap().join("other app");
        assert!(open_existing(&other, &base).is_err(), "no experiment there");
        let t2 = open_existing(&other, &copy).unwrap();
        assert_eq!(list(&other)[0].name, "my experiment");
        assert_eq!(
            open_existing(&other, &copy.join("configuration")).unwrap(),
            t2
        );
        assert_eq!(list(&other).len(), 1, "listed once");
        // Moved away: listed as not found, and taken off the list
        std::fs::remove_dir_all(&copy).unwrap();
        assert!(!list(&other)[0].found);
        forget(&other, &t2).unwrap();
        assert!(list(&other).is_empty());
        std::fs::remove_dir_all(base.parent().unwrap()).unwrap();
    }

    #[test]
    fn groups_round_trip_and_hq_reads_them() {
        use crate::seedlings::Picked;
        let (base, photos) = photos("groups");
        let toml = create(&base, "g", &photos).unwrap();
        assert_eq!(read_picked(&toml).unwrap(), Picked::default());
        let p = Picked {
            include: vec![],
            exclude: vec![9, 2],
            groups: vec![("Col-0".into(), vec![3, 4]), ("phot 1".into(), vec![15])],
            colours: [("phot 1".to_string(), [204, 121, 167])].into(),
        };
        write_picked(&toml, &p).unwrap();
        assert_eq!(read_picked(&toml).unwrap(), p);
        let cfg = hypophocus::plate::PlateConfig::load(&toml).unwrap();
        assert_eq!(cfg.group_colour("phot 1"), [204, 121, 167]);
        assert_eq!(
            cfg.group_colour("Col-0"),
            hypophocus::plot::SERIES_COLOURS[0]
        );
        // Again, fewer groups: the others go
        let q = Picked {
            groups: vec![("phot 1".into(), vec![15, 16])],
            colours: Default::default(),
            ..p.clone()
        };
        write_picked(&toml, &q).unwrap();
        assert_eq!(read_picked(&toml).unwrap(), q);
        let cfg = hypophocus::plate::PlateConfig::load(&toml).unwrap();
        assert!(cfg.group_colours.is_empty(), "no colours: none left");
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(
            text.contains("seedling numbers to analyse"),
            "comments kept"
        );
        let cfg = hypophocus::plate::PlateConfig::load(&toml).unwrap();
        assert_eq!(cfg.data.exclude, vec![9, 2]);
        assert_eq!(cfg.groups.of(16), Some("phot 1"));
        std::fs::remove_dir_all(base.parent().unwrap()).unwrap();
    }
}
