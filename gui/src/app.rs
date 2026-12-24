//! The window: experiments in the sidebar, the open experiment's photos
//! with midlines and cut points in the middle.

use crate::data::{Cuts, Loader, Textures};
use crate::experiments::{self, Settings};
use crate::look;
use crate::seedlings::{self, Fields, Level, Picked};
use crate::settings;
use crate::viewer::{self, View};
use hypophocus::plate::cuts::{Correction, Corrections, Decision, End, CORRECTIONS, CUTS};
use hypophocus::plate::{list_frames, Memory, PlateConfig};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

pub struct App {
    pub base: PathBuf,
    pub experiments: Vec<experiments::Entry>,
    new_name: String,
    new_error: Option<String>,
    /// An experiment in the list whose settings file is gone
    missing: Option<experiments::Entry>,
    pub exp: Option<Experiment>,
    /// Other experiments whose analysis still runs, or failed
    background: Vec<Experiment>,
    /// The list of experiments was damaged: what became of it
    list_note: Option<String>,
    /// Asks before deleting all corrections
    confirm_clear_all: bool,
    /// The "How to correct" window
    pub help: crate::help::Help,
    /// Height of the analysis at the bottom of the sidebar [last frame]
    analysis_height: f32,
    /// Light, dark or like the system
    appearance: egui::ThemePreference,
    /// How much memory the photos may take [GB]
    photo_memory: f64,
    /// ... changed in its menu, not saved yet
    photo_memory_changed: bool,
    /// How much memory this computer has [GB], if known
    pub ram: Option<f64>,
    /// Whether a value or text was being typed in the last frame
    typing: bool,
}

/// Where a suggested line stands [the guided search found no stem in that
/// photo, see hypophocus::plate::guided], with the decisions made since
/// the last run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggestion {
    /// Not decided yet: left out of the analysis
    Open,
    /// Accepted: counted
    Accepted,
    /// A cut point corrected: counted
    Fixed,
    /// The seedling is not in this photo: no data point there
    Ignored,
    /// The seedling is left out [Leave out, or not among Only these]:
    /// nothing to check
    LeftOut,
}

/// Messages from the analysis thread.
enum RunMsg {
    Log(String),
    Done(Result<(), String>),
}

pub struct Experiment {
    pub name: String,
    /// Its settings file [in <photo folder>/configuration]
    pub toml: PathBuf,
    /// The photo folder [data.images, from the settings file's folder]
    pub photos: PathBuf,
    pub settings: Settings,
    pub settings_error: Option<String>,
    /// Every setting in settings.toml, for the settings screen [None: it
    /// can't be read]
    pub config: Option<serde_json::Value>,
    /// ... and as they were in the last run
    pub last_run: Option<serde_json::Value>,
    /// What the last run found worth a look [`to_check` in results.json]
    pub to_check: Vec<String>,
    /// The settings screen, while it is open in place of the photo
    pub settings_screen: Option<settings::Screen>,
    pub frames: Vec<PathBuf>,
    pub frames_error: Option<String>,
    /// Results folder [<photo folder>/results]
    pub result_dir: Option<PathBuf>,
    pub cuts: Option<Cuts>,
    pub corrections: Corrections,
    /// The corrections file can't be read
    pub corrections_error: Option<String>,
    /// What became of the corrections file: not saved, or kept under
    /// another name
    pub corrections_note: Option<String>,
    /// Corrections or settings changed since the last analysis
    pub unanalysed: bool,
    /// Seedlings and groups as saved in settings.toml
    pub picked: Picked,
    /// ... and as typed in the sidebar
    pub fields: Fields,
    /// A group's colour changed, to be saved once its menu is closed
    pub colour_changed: bool,
    /// Group row whose name field gets the keyboard [after Add group]
    pub focus_group: Option<usize>,
    pub frame: usize,
    /// Index into cuts.seedlings
    pub seedling: Option<usize>,
    pub view: Option<View>,
    pub textures: Textures,
    loader: Option<Loader>,
    pub photo_error: Option<String>,
    run: Option<Receiver<RunMsg>>,
    /// The last analysis ended with an error
    failed: bool,
    /// Photos and lines of the last run, for the next: empty during a run
    memory: Arc<Mutex<Memory>>,
    /// Most memory for those photos [bytes]
    photo_memory: usize,
    /// What each photo takes of it [bytes]; None: not asked for yet
    photo_bytes: Option<Vec<usize>>,
    /// When the analysis was started
    started: Option<std::time::Instant>,
    pub log: Vec<String>,
    pub drag: Option<viewer::Drag>,
    /// A suggested line pointed at [not the selected seedling's], whose box
    /// is shown: its seedling index, and where the pointer keeps it open
    /// [the line and the box, screen]
    pub hover_suggestion: Option<(usize, egui::Rect)>,
    /// Where the photo was drawn last [screen]
    pub last_canvas: Option<egui::Rect>,
}

/// How the note about corrections that could not be saved begins.
const NOT_SAVED: &str = "The corrections could not be saved";

/// A photo's name without extension, as corrections and cuts.json use it.
fn name_of_photo(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Gigabytes, as shown, in bytes.
fn bytes(gb: f64) -> usize {
    (gb * (1u64 << 30) as f64) as usize
}

/// The most memory for the photos that suits a computer with `ram` [GB]: a
/// quarter of it. The rest is for the analysis and other programs.
fn suits(ram: f64) -> f64 {
    (ram / 4.0).round().max(1.0)
}

/// What `gb` for the photos means: what it is for, whether it is enough
/// for `photos` [what each photo of the experiment open takes, bytes;
/// empty: not known], and whether it suits this computer.
fn memory_hints(gb: f64, photos: &[usize], ram: Option<f64>) -> Vec<String> {
    let n = photos.len();
    // Rounded up, so that the number shown is enough
    let need = (photos.iter().sum::<usize>() as f64 / bytes(0.1) as f64).ceil() / 10.0;
    let mut left = bytes(gb);
    let fit = photos
        .iter()
        .filter(|&&b| {
            let fits = b <= left;
            left -= if fits { b } else { 0 };
            fits
        })
        .count();
    let fit = if n == 0 {
        let room = bytes(gb) / Memory::photo_bytes(4000, 3000);
        format!("{gb} GB is enough for about {room} photos of 12 megapixels.")
    } else if fit == n {
        format!(
            "{gb} GB is enough for all {n} photos of this experiment [they need about \
             {need} GB]."
        )
    } else {
        format!(
            "{gb} GB is enough for {fit} of the {n} photos of this experiment [all of \
             them need about {need} GB]. The analysis still works and gives the same \
             results, but takes longer."
        )
    };
    vec![
        "While an experiment is open, the app keeps its photos in the computer's \
         memory [RAM]. This makes it faster to run the analysis again, e.g. after \
         a correction."
            .into(),
        fit,
        match ram {
            Some(ram) if gb > suits(ram) => format!(
                "This computer has {ram} GB of RAM: with more than {} GB for the photos \
                 it can get slow. Default: {} GB.",
                suits(ram),
                experiments::PHOTO_MEMORY
            ),
            Some(ram) => format!(
                "This computer has {ram} GB of RAM: up to {} GB for the photos is fine. \
                 Default: {} GB.",
                suits(ram),
                experiments::PHOTO_MEMORY
            ),
            None => format!(
                "If the computer gets slow, choose a smaller number. Default: {} GB.",
                experiments::PHOTO_MEMORY
            ),
        },
    ]
}

impl App {
    pub fn new(base: PathBuf) -> Self {
        let list_note = experiments::check_list(&base);
        let experiments = experiments::list(&base);
        let appearance = experiments::read_appearance(&base);
        let photo_memory = experiments::read_photo_memory(&base);
        App {
            base,
            experiments,
            new_name: String::new(),
            new_error: None,
            missing: None,
            exp: None,
            background: Vec::new(),
            list_note,
            confirm_clear_all: false,
            help: Default::default(),
            analysis_height: 150.0,
            appearance,
            photo_memory,
            ram: crate::platform::ram(),
            photo_memory_changed: false,
            typing: false,
        }
    }

    /// Close the open experiment. While its analysis runs it is kept in the
    /// background, so that it can't be started a second time on the same
    /// files.
    fn close(&mut self) {
        self.confirm_clear_all = false;
        if let Some(mut e) = self.exp.take().filter(Experiment::running) {
            e.drag = None;
            e.hover_suggestion = None;
            e.settings_screen = None;
            e.textures.clear();
            e.loader = None;
            self.background.push(e);
        }
    }

    /// Open the experiment of settings file `toml`.
    pub fn open(&mut self, toml: &Path) {
        self.missing = None;
        self.close();
        let same = |a: &Path| match (a.canonicalize(), toml.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => a == toml,
        };
        let before = self.background.iter().position(|e| same(&e.toml));
        let before = before.map(|i| self.background.remove(i));
        // The log of an analysis that failed in the background
        let log = match before {
            Some(mut e) if e.running() => {
                e.set_photo_memory(bytes(self.photo_memory));
                self.exp = Some(e);
                return;
            }
            Some(e) => e.log,
            None => Vec::new(),
        };
        let mut e = Experiment {
            name: experiments::name_of(toml),
            toml: toml.to_path_buf(),
            photos: PathBuf::new(),
            settings: Settings {
                images: String::new(),
                extension: "tif".into(),
                pix_per_mm: 30.0,
                hours_per_frame: 1.0,
            },
            settings_error: None,
            config: None,
            last_run: None,
            to_check: Vec::new(),
            settings_screen: None,
            frames: Vec::new(),
            frames_error: None,
            result_dir: None,
            cuts: None,
            corrections: Corrections::default(),
            corrections_error: None,
            corrections_note: None,
            unanalysed: false,
            picked: Picked::default(),
            fields: Fields::default(),
            colour_changed: false,
            focus_group: None,
            frame: 0,
            seedling: None,
            view: None,
            textures: Textures::new(),
            loader: None,
            photo_error: None,
            run: None,
            failed: false,
            memory: Default::default(),
            photo_memory: bytes(self.photo_memory),
            photo_bytes: None,
            started: None,
            log,
            drag: None,
            hover_suggestion: None,
            last_canvas: None,
        };
        match experiments::read_settings(&e.toml) {
            Ok(s) => e.settings = s,
            Err(err) => e.settings_error = Some(format!("{err:#}")),
        }
        if let Ok(p) = experiments::read_picked(&e.toml) {
            e.fields = seedlings::fields(&p);
            e.picked = p;
        }
        e.reload();
        self.exp = Some(e);
    }
}

impl Experiment {
    /// Photos, results and corrections, read again from the files.
    pub fn reload(&mut self) {
        self.frames.clear();
        self.photo_bytes = None;
        self.frames_error = None;
        self.result_dir = None;
        self.last_run = None;
        self.to_check.clear();
        self.cuts = None;
        self.textures.clear();
        self.loader = None;
        self.photo_error = None;
        let conf = self.config_dir();
        self.photos = conf.join(&self.settings.images);
        if let Ok(p) = self.photos.canonicalize() {
            self.photos = p;
        }
        match list_frames(&self.photos, &self.settings.extension) {
            Ok(f) => self.frames = f,
            Err(err) => self.frames_error = Some(format!("{err:#}")),
        }
        self.frame = self.frame.min(self.frames.len().saturating_sub(1));
        self.load_corrections();
        let names: Vec<String> = self.frames.iter().map(|f| name_of_photo(f)).collect();
        self.cuts = Cuts::load(&conf.join(CUTS), &names).ok();
        if let Ok(cfg) = PlateConfig::load(&self.toml) {
            let dir = cfg.result_dir();
            let results = std::fs::read(dir.join("raw_data").join("results.json"));
            let results = results
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
            if let Some(mut v) = results {
                let mut take = |k| v.get_mut(k).map(serde_json::Value::take);
                self.last_run = take("settings");
                let notes = take("to_check").and_then(|n| serde_json::from_value(n).ok());
                self.to_check = notes.unwrap_or_default();
            }
            self.result_dir = Some(dir.canonicalize().unwrap_or(dir));
        }
        self.read_config();
        self.compare();
        if self
            .seedling
            .is_some_and(|s| self.cuts.as_ref().map_or(true, |c| s >= c.seedlings.len()))
        {
            self.seedling = None;
        }
    }

    /// Folder of the settings file: corrections, cuts.json.
    pub fn config_dir(&self) -> PathBuf {
        self.toml.parent().unwrap_or(Path::new(".")).to_path_buf()
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Image name of the shown photo [no extension], as corrections use it.
    pub fn image_name(&self) -> Option<String> {
        self.frames.get(self.frame).map(|p| name_of_photo(p))
    }

    pub fn hours(&self) -> f64 {
        self.frame as f64 * self.settings.hours_per_frame
    }

    /// Whether anything changed since the last analysis: the corrections,
    /// the settings or the photos are not those it ran with.
    fn compare(&mut self) {
        let conf = self.config_dir();
        let modified = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let after = |p: PathBuf| match (modified(p), modified(conf.join(CUTS))) {
            (Some(c), Some(k)) => c > k,
            _ => false,
        };
        let settings = match (&self.config, &self.last_run) {
            (Some(c), Some(l)) => settings::differs(c, l),
            // Not known [results moved or deleted]: by date
            _ => after(self.toml.clone()),
        };
        self.unanalysed = self.cuts.as_ref().is_some_and(|c| {
            let corrections = match &c.used {
                // Can't be read: told where they are shown
                _ if self.corrections_error.is_some() => false,
                Some(used) => !used.same(&self.corrections),
                None => after(conf.join(CORRECTIONS)),
            };
            settings || corrections || c.other_photos
        });
    }

    fn read_config(&mut self) {
        match experiments::read_config(&self.toml) {
            Ok(c) => self.config = Some(c),
            Err(err) => {
                self.config = None;
                self.settings_error = Some(format!("{err:#}"));
            }
        }
    }

    /// Save settings changed on the settings screen.
    pub fn save_values(
        &mut self,
        values: &[((&'static str, &'static str), serde_json::Value)],
    ) -> anyhow::Result<()> {
        experiments::write_values(&self.toml, values)?;
        self.read_config();
        self.compare();
        Ok(())
    }

    pub fn save_settings(&mut self) {
        match experiments::write_settings(&self.toml, &self.settings) {
            Ok(()) => {
                self.settings_error = None;
                self.read_config();
                self.compare();
            }
            Err(err) => self.settings_error = Some(format!("{err:#}")),
        }
    }

    /// The highest seedling number, once analysed.
    pub fn max_seedling(&self) -> Option<usize> {
        self.cuts
            .as_ref()
            .and_then(|c| c.seedlings.iter().map(|s| s.number).max())
    }

    /// What the seedling fields mean, and the notices about them.
    pub fn resolve_fields(&self) -> (Picked, Vec<seedlings::Notice>) {
        seedlings::resolve(&self.fields, self.max_seedling())
    }

    /// Save the seedling fields to settings.toml, unless something blocks.
    pub fn save_picked(&mut self) {
        let (p, notes) = self.resolve_fields();
        if notes.iter().any(|n| n.level == Level::Block) || p == self.picked {
            return;
        }
        match experiments::write_picked(&self.toml, &p) {
            Ok(()) => {
                self.picked = p;
                self.settings_error = None;
                self.read_config();
                self.compare();
            }
            Err(err) => self.settings_error = Some(format!("{err:#}")),
        }
    }

    fn load_corrections(&mut self) {
        let c = Corrections::load(&self.config_dir().join(CORRECTIONS));
        self.corrections_error = c.as_ref().err().map(|err| format!("{err:#}"));
        self.corrections = c.ok().flatten().unwrap_or_default();
    }

    /// Keep a corrections file that can't be read under another name, to
    /// start a new one. Whether that worked.
    pub fn set_corrections_aside(&mut self) -> bool {
        match hypophocus::files::set_aside(&self.config_dir().join(CORRECTIONS)) {
            Ok(kept) => {
                self.corrections_error = None;
                self.corrections_note = Some(format!(
                    "The corrections that could not be read are kept in {}",
                    kept.file_name().unwrap_or_default().to_string_lossy()
                ));
                self.compare();
                true
            }
            Err(err) => {
                self.corrections_note = Some(format!("{err:#}"));
                false
            }
        }
    }

    /// Before the corrections are changed: a file that could not be read is
    /// read once more, else kept under another name; never overwritten.
    fn ready_to_correct(&mut self) -> bool {
        if self.corrections_error.is_some() {
            self.load_corrections();
        }
        self.corrections_error.is_none() || self.set_corrections_aside()
    }

    pub fn save_corrections(&mut self) {
        let f = self.config_dir().join(CORRECTIONS);
        match self.corrections.save(&f) {
            Ok(()) => {
                // Saved after all
                if self.corrections_note.as_ref().is_some_and(|n| n.starts_with(NOT_SAVED)) {
                    self.corrections_note = None;
                }
            }
            Err(err) => self.corrections_note = Some(format!("{NOT_SAVED}: {err:#}")),
        }
        self.compare();
        // How a run before 0.1.10 used them is only known by date
        self.unanalysed |= self.cuts.as_ref().is_some_and(|c| c.used.is_none());
    }

    /// The guide points of a seedling in the shown photo, from the base up
    /// [x, y].
    pub fn guides(&self, seedling_number: usize) -> Vec<[f32; 2]> {
        let Some(image) = self.image_name() else {
            return Vec::new();
        };
        self.corrections
            .guide_points(&image, seedling_number)
            .iter()
            .map(|q| [q[1] as f32, q[0] as f32])
            .collect()
    }

    /// Set the guide points of a seedling in the shown photo [none: remove
    /// them].
    pub fn set_guides(&mut self, seedling_number: usize, points: &[[f32; 2]]) {
        let Some(image) = self.image_name() else {
            return;
        };
        if !self.ready_to_correct() {
            return;
        }
        let r1 = |v: f32| (v as f64 * 10.0).round() / 10.0;
        let points: Vec<[f64; 2]> = points.iter().map(|p| [r1(p[1]), r1(p[0])]).collect();
        self.corrections.set_guides(&image, seedling_number, &points);
        self.save_corrections();
    }

    /// Set or replace a correction for the shown photo.
    pub fn correct(&mut self, seedling_number: usize, end: End, at: [f32; 2]) {
        let Some(image) = self.image_name() else {
            return;
        };
        if !self.ready_to_correct() {
            return;
        }
        self.corrections.set(Correction {
            image,
            seedling: seedling_number,
            cut: end,
            x: (at[0] as f64 * 10.0).round() / 10.0,
            y: (at[1] as f64 * 10.0).round() / 10.0,
        });
        self.save_corrections();
    }

    pub fn uncorrect(&mut self, seedling_number: usize, end: End) {
        let Some(image) = self.image_name() else {
            return;
        };
        if self
            .corrections
            .remove(Some(&image), Some(seedling_number), Some(end))
            > 0
        {
            self.save_corrections();
        }
    }

    /// The suggested line of seedling `si` [index into the cuts] in photo
    /// `frame`, if it has one there.
    pub fn suggestion(&self, si: usize, frame: usize) -> Option<Suggestion> {
        let s = self.cuts.as_ref()?.seedlings.get(si)?;
        s.frames.get(frame)?.as_ref()?.suggestion.as_ref()?;
        if self.picked.kind(s.number) == seedlings::Kind::LeftOut {
            return Some(Suggestion::LeftOut);
        }
        let image = self
            .frames
            .get(frame)?
            .file_stem()?
            .to_string_lossy()
            .into_owned();
        Some(match self.corrections.decision(&image, s.number) {
            Some(Decision::Accept) => Suggestion::Accepted,
            Some(Decision::Ignore) => Suggestion::Ignored,
            None if self.corrections.corrected(&image, s.number) => Suggestion::Fixed,
            None => Suggestion::Open,
        })
    }

    /// The quickest way through the corrections, while it applies: the
    /// tip, its button and the photo the button shows. First the last
    /// photo [its corrections are carried back through the earlier ones],
    /// then, once analysed with them, the first photo [every photo in
    /// between then gets a point mixed from both].
    pub fn fast_track(&self) -> Option<(&'static str, &'static str, usize)> {
        if self.cuts.is_none() || self.unanalysed || self.running() || self.frames.len() < 2 {
            return None;
        }
        let name = |f: usize| -> Option<String> {
            Some(self.frames.get(f)?.file_stem()?.to_string_lossy().into_owned())
        };
        let last = name(self.frames.len() - 1)?;
        let c = &self.corrections.corrections;
        if c.is_empty() {
            Some((
                "Tip: correct the cut points in the last photo first, then Re-run analysis: your corrections are carried back through the earlier photos.",
                "Go to the last photo",
                self.frames.len() - 1,
            ))
        } else if c.iter().all(|c| c.image == last) {
            Some((
                "Next: check the first photo and correct the cut points that are wrong, then Re-run analysis: every photo in between gets a point mixed from both.",
                "Go to the first photo",
                0,
            ))
        } else {
            None
        }
    }

    /// The suggested lines not decided yet [seedling index, frame], by
    /// seedling number and frame.
    pub fn open_suggestions(&self) -> Vec<(usize, usize)> {
        let Some(cuts) = &self.cuts else {
            return Vec::new();
        };
        let mut out: Vec<(usize, usize, usize)> = cuts
            .seedlings
            .iter()
            .enumerate()
            .flat_map(|(si, s)| (0..s.frames.len()).map(move |f| (s.number, si, f)))
            .filter(|&(_, si, f)| self.suggestion(si, f) == Some(Suggestion::Open))
            .collect();
        out.sort_unstable();
        out.into_iter().map(|(_, si, f)| (si, f)).collect()
    }

    /// Whether any line of the run is a suggested one [decided or not] of
    /// a seedling not left out.
    pub fn has_suggestions(&self) -> bool {
        self.cuts.as_ref().is_some_and(|c| {
            c.seedlings.iter().enumerate().any(|(si, s)| {
                (0..s.frames.len()).any(|f| {
                    self.suggestion(si, f)
                        .is_some_and(|st| st != Suggestion::LeftOut)
                })
            })
        })
    }

    /// Decide about [None: take back the decision on] the suggested line
    /// of a seedling in the shown photo.
    pub fn decide(&mut self, seedling_number: usize, decision: Option<Decision>) {
        let Some(image) = self.image_name() else {
            return;
        };
        if !self.ready_to_correct() {
            return;
        }
        self.corrections.decide(&image, seedling_number, decision);
        self.save_corrections();
    }

    /// Show the next suggested line not decided yet, after the shown one
    /// [by seedling number and photo].
    pub fn next_suggestion(&mut self) {
        let open = self.open_suggestions();
        if open.is_empty() {
            return;
        }
        let number = |si: usize| self.cuts.as_ref().map_or(0, |c| c.seedlings[si].number);
        let here = self.seedling.map(|si| (number(si), self.frame));
        let next = open
            .iter()
            .copied()
            .find(|&(si, f)| here.is_none_or(|h| (number(si), f) > h))
            .unwrap_or(open[0]);
        viewer::show_line(self, next.0, next.1);
    }

    pub fn correction_at(&self, seedling_number: usize, end: End) -> Option<[f32; 2]> {
        let image = self.image_name()?;
        self.corrections
            .get(&image, seedling_number, end)
            .map(|q| [q[1] as f32, q[0] as f32])
    }

    /// Another limit for the photos kept: used at once, or when the run
    /// going on is finished.
    fn set_photo_memory(&mut self, bytes: usize) {
        self.photo_memory = bytes;
        self.memory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_limit(bytes);
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let toml = self.toml.clone();
        let ctx = ctx.clone();
        let memory = self.memory.clone();
        let limit = self.photo_memory;
        self.failed = false;
        self.log.clear();
        self.log.push("Analysis started...".into());
        self.started = Some(std::time::Instant::now());
        std::thread::spawn(move || {
            let tx = std::sync::Mutex::new(tx);
            let send = |m: RunMsg| {
                let _ = tx.lock().map(|t| t.send(m));
                ctx.request_repaint();
            };
            let r = (|| -> anyhow::Result<()> {
                let cfg = PlateConfig::load(&toml)?;
                // Taken out for the run: if it fails, the next one starts
                // afresh
                let held = || memory.lock().unwrap_or_else(PoisonError::into_inner);
                let mut m = std::mem::take(&mut *held());
                m.set_limit(limit);
                let res =
                    hypophocus::plate::run_again(&cfg, &|s| send(RunMsg::Log(s)), &mut m)?;
                *held() = m;
                let dir = hypophocus::plate::output::write_all(&cfg, &res)?;
                let dir = dir.canonicalize().unwrap_or(dir);
                send(RunMsg::Log(format!("Results in {}", dir.display())));
                Ok(())
            })();
            send(RunMsg::Done(r.map_err(|e| format!("{e:#}"))));
        });
        self.run = Some(rx);
    }

    /// Messages from the analysis.
    fn poll_run(&mut self) {
        if let Some(rx) = &self.run {
            let mut finished = None;
            loop {
                match rx.try_recv() {
                    Ok(RunMsg::Log(s)) => self.log.push(s),
                    Ok(RunMsg::Done(r)) => finished = Some(r),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        // Gone without a result: it crashed
                        finished.get_or_insert(Err("the analysis stopped unexpectedly".into()));
                        break;
                    }
                }
            }
            if let Some(r) = finished {
                self.run = None;
                // The limit may have been changed during the run
                self.set_photo_memory(self.photo_memory);
                let took = self.started.take().map(|t| t.elapsed()).unwrap_or_default();
                match r {
                    Ok(()) => {
                        let took = hypophocus::plate::duration(took);
                        self.log.push(format!("Analysis finished in {took}."));
                        self.unanalysed = false;
                    }
                    Err(e) => {
                        self.log.push(format!("Error: {e}"));
                        self.failed = true;
                    }
                }
                let frame = self.frame;
                self.reload();
                self.frame = frame.min(self.frames.len().saturating_sub(1));
            }
        }
    }

    /// Messages from the analysis and the photo loader.
    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_run();
        if self.loader.is_none() && !self.frames.is_empty() {
            let c = ctx.clone();
            self.loader = Some(Loader::new(move || c.request_repaint()));
        }
        if let Some(l) = &mut self.loader {
            while let Ok(r) = l.done.try_recv() {
                match r {
                    Ok(p) => {
                        l.pending.remove(&p.frame);
                        self.textures.insert(ctx, p);
                    }
                    Err(e) => {
                        l.pending.clear();
                        self.photo_error = Some(e);
                    }
                }
            }
            // The shown photo and its neighbours
            let n = self.frames.len();
            for f in [self.frame, self.frame + 1, self.frame.wrapping_sub(1)] {
                if f < n && !self.textures.map.contains_key(&f) {
                    l.request(f, &self.frames[f]);
                }
            }
            self.textures.touch(self.frame);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    /// The whole window [also used by the screenshot tests].
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.options(|o| o.theme_preference) != self.appearance {
            ctx.set_theme(self.appearance);
        }
        // Escape: no seedling selected. Checked before anything is drawn,
        // so an Escape that closes a menu [still open from the last frame]
        // or leaves a text field [egui has taken its focus away by now]
        // only does that
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && !egui::Popup::is_any_open(&ctx)
            && !self.typing;
        let dragging = self.exp.as_ref().is_some_and(|e| e.drag.is_some());
        // [the help window, where it is one of its own, only closes there]
        let close_help = esc && self.help.open && ctx.embed_viewports() && !dragging;
        if close_help {
            self.help.open = false;
        }
        if let Some(e) = self.exp.as_mut().filter(|e| esc && !close_help && e.drag.is_none()) {
            // On the settings screen: back to the photos
            if e.settings_screen.take().is_none() {
                e.seedling = None;
            }
            e.hover_suggestion = None;
        }
        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(300.0)
            // Never wider than this, whatever is inside [a field filling
            // the width must not push it wider]
            .size_range(240.0..=520.0)
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| self.sidebar(ui, &ctx));
        let on_settings = self.exp.as_ref().is_some_and(|e| e.settings_screen.is_some());
        let back = if on_settings { look::page(ui) } else { egui::Color32::from_gray(20) };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(back))
            .show(ui, |ui| {
                if !on_settings {
                    look::always_dark(ui);
                }
                match &mut self.exp {
                None => {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(if self.experiments.is_empty() {
                                "Create an experiment in the sidebar, or open one, to start."
                            } else {
                                "Choose an experiment in the sidebar."
                            })
                            .size(18.0)
                            .color(egui::Color32::from_gray(170)),
                        );
                    });
                }
                Some(e) if e.settings_screen.is_some() => settings::show(ui, e),
                Some(e) => viewer::show(ui, e),
                }
            });
        if self.exp.is_some() {
            self.help.show(&ctx);
        } else {
            self.help.open = false;
        }
        self.typing = ctx.text_edit_focused();
    }

    /// Poll the background work [the tests call this; the window calls
    /// it through logic].
    pub fn poll(&mut self, ctx: &egui::Context) {
        // Finished in the background: only an error is still to be shown
        self.background.retain_mut(|e| {
            e.poll_run();
            e.running() || e.failed
        });
        if let Some(e) = &mut self.exp {
            e.poll(ctx);
        }
    }
}

impl App {
    fn sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // The analysis stays pinned at the bottom of the sidebar, below
        // the rest, which scrolls. Drawn after the rest, so that Tab goes
        // through the sidebar from top to bottom [its height is the one
        // of the last frame]
        let full = ui.available_rect_before_wrap();
        let low = if self.exp.is_some() {
            self.analysis_height.min(full.height() * 0.7)
        } else {
            0.0
        };
        let split = full.max.y - low;
        let top = egui::Rect::from_min_max(full.min, egui::pos2(full.max.x, split));
        let bottom = egui::Rect::from_min_max(egui::pos2(full.min.x, split), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            self.sidebar_top(ui)
        });
        if let Some(e) = &mut self.exp {
            let r = ui.scope_builder(egui::UiBuilder::new().max_rect(bottom), |ui| {
                ui.separator();
                ui.add_space(4.0);
                analysis_panel(ui, ctx, e);
            });
            let h = r.response.rect.height();
            if (h - self.analysis_height).abs() > 0.5 {
                self.analysis_height = h;
                ctx.request_repaint();
            }
        }
    }

    /// Light, dark or like the system.
    fn appearance_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Appearance", |ui| {
            for (a, name, _) in look::CHOICES {
                if ui.radio(self.appearance == a, name).clicked() {
                    self.appearance = a;
                    ui.ctx().set_theme(a);
                    ui.close();
                    // Not saved: it is asked for again next time
                    let _ = experiments::write_appearance(&self.base, a);
                }
            }
        });
    }

    /// How much memory the photos may take.
    fn memory_menu(&mut self, ui: &mut egui::Ui) {
        let r = ui
            .button("Memory")
            .on_hover_text("How much of the computer's memory [RAM] the photos may use");
        let mut editing = false;
        egui::Popup::menu(&r)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(260.0);
                ui.horizontal(|ui| {
                    // Menus draw buttons and numbers without a background;
                    // this one should look like the input it is
                    let normal = ui.ctx().global_style().visuals.widgets.inactive;
                    ui.visuals_mut().widgets.inactive = normal;
                    let l = ui.label("Memory [RAM] for photos");
                    let r = ui
                        .add(
                            egui::DragValue::new(&mut self.photo_memory)
                                .speed(0.05)
                                .range(0.1..=256.0)
                                .max_decimals(1)
                                .suffix(" GB"),
                        )
                        .labelled_by(l.id);
                    self.photo_memory_changed |= r.changed();
                    editing = r.has_focus() || r.dragged();
                });
                let photos = match &mut self.exp {
                    Some(e) => e
                        .photo_bytes
                        .get_or_insert_with(|| Memory::bytes_of(&e.frames))
                        .as_slice(),
                    None => &[],
                };
                let too_much = self.ram.is_some_and(|ram| self.photo_memory > suits(ram));
                for (i, s) in memory_hints(self.photo_memory, photos, self.ram)
                    .into_iter()
                    .enumerate()
                {
                    let mut s = egui::RichText::new(s).small();
                    if i == 2 && too_much {
                        s = s.color(look::warn(ui));
                    }
                    ui.add(egui::Label::new(s).wrap());
                }
            });
        // Once the number is complete: a "1" typed on the way to "16" would
        // drop photos
        if self.photo_memory_changed && !editing {
            self.photo_memory_changed = false;
            if let Some(e) = &mut self.exp {
                e.set_photo_memory(bytes(self.photo_memory));
            }
            // Not saved: it is asked for again next time
            let _ = experiments::write_photo_memory(&self.base, self.photo_memory);
        }
    }

    fn sidebar_top(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("Experiments");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.appearance_menu(ui);
                    self.memory_menu(ui);
                });
            });
            ui.add_space(4.0);
            if let Some(note) = &self.list_note {
                let text = egui::RichText::new(note).small().color(look::warn(ui));
                ui.add(egui::Label::new(text).wrap());
            }
            if self.experiments.is_empty() {
                ui.label(egui::RichText::new("No experiments yet.").italics());
            }
            let mut open = None;
            let current = self.exp.as_ref().map(|e| e.toml.clone());
            for x in &self.experiments {
                let on = current.as_ref() == Some(&x.toml)
                    || self.missing.as_ref().is_some_and(|m| m.toml == x.toml);
                let behind = self.background.iter().find(|e| e.toml == x.toml);
                let label = if let Some(e) = behind {
                    let state = if e.running() { "analysing" } else { "analysis failed" };
                    egui::RichText::new(format!("{} [{state}]", x.name))
                } else if x.found {
                    egui::RichText::new(&x.name)
                } else {
                    egui::RichText::new(format!("{} [not found]", x.name)).weak()
                };
                if ui.selectable_label(on, label).clicked() {
                    open = Some(x.clone());
                }
            }
            if let Some(x) = open {
                if !x.found {
                    self.close();
                    self.exp = None;
                    self.missing = Some(x);
                } else if current.as_ref() != Some(&x.toml) {
                    self.open(&x.toml);
                }
            }
            if let Some(m) = self.missing.clone() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "{} is not there any more [moved, renamed or deleted?]. If it was moved: Open experiment... and choose its photo folder.",
                            m.toml.display()
                        ))
                        .small()
                        .color(look::warn(ui)),
                    )
                    .wrap(),
                );
                if ui.button("Remove from the list").clicked() {
                    let _ = experiments::forget(&self.base, &m.toml);
                    self.missing = None;
                    self.experiments = experiments::list(&self.base);
                }
            }
            ui.add_space(6.0);
            ui.label("New experiment:");
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.new_name)
                        .hint_text("name, e.g. Doro phot1")
                        .desired_width(170.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if r.changed() {
                    self.new_error = None;
                }
                if (ui.button("Create").clicked() || enter) && !self.new_name.trim().is_empty() {
                    match experiments::check_name(&self.new_name) {
                        Err(e) => self.new_error = Some(e),
                        Ok(name) => {
                            if let Some(photos) = rfd::FileDialog::new()
                                .set_title(format!("Select folder with the photos of {name}"))
                                .pick_folder()
                            {
                                match experiments::create(&self.base, &name, &photos) {
                                    Ok(toml) => {
                                        self.new_name.clear();
                                        self.new_error = None;
                                        self.experiments = experiments::list(&self.base);
                                        self.open(&toml);
                                    }
                                    Err(e) => self.new_error = Some(format!("{e:#}")),
                                }
                            }
                        }
                    }
                }
            });
            ui.small("Create asks for the folder with the photos: the settings and results are saved in it.");
            if ui
                .button("Open experiment...")
                .on_hover_text("An experiment made before or by someone else: choose its photo folder")
                .clicked()
            {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title("Select the photo folder of the experiment")
                    .pick_folder()
                {
                    match experiments::open_existing(&self.base, &dir) {
                        Ok(toml) => {
                            self.new_error = None;
                            self.experiments = experiments::list(&self.base);
                            self.open(&toml);
                        }
                        Err(e) => self.new_error = Some(format!("{e:#}")),
                    }
                }
            }
            if let Some(e) = &self.new_error {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(e).color(look::error(ui)),
                    )
                    .wrap(),
                );
            }

            let Some(e) = &mut self.exp else { return };
            ui.separator();
            ui.heading(&e.name);
            ui.add_space(4.0);
            experiment_panel(ui, e, &mut self.confirm_clear_all, &mut self.help);
        });
    }
}

fn experiment_panel(
    ui: &mut egui::Ui,
    e: &mut Experiment,
    confirm_clear_all: &mut bool,
    help: &mut crate::help::Help,
) {
    // First, not to be missed
    if let Some(err) = &e.corrections_error {
        ui.colored_label(look::error(ui), format!("Your corrections can't be read: {err}"));
        ui.small("The next correction, or this button, starts a new file. The old one is kept under another name.");
        if ui.button("Start without them").clicked() {
            e.set_corrections_aside();
        }
        ui.add_space(8.0);
    }
    if let Some(note) = &e.corrections_note {
        ui.colored_label(look::warn(ui), note);
        ui.add_space(8.0);
    }
    // Photos
    ui.label(egui::RichText::new("Photos").strong());
    ui.add(egui::Label::new(egui::RichText::new(e.photos.display().to_string()).small()).wrap());
    if let Some(err) = &e.frames_error {
        ui.colored_label(look::error(ui), err);
    } else if !e.frames.is_empty() {
        ui.small(format!(
            "{} photo{} (.{})",
            e.frames.len(),
            if e.frames.len() == 1 { "" } else { "s" },
            e.settings.extension
        ));
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Settings").strong());
    let mut changed = false;
    egui::Grid::new("settings").num_columns(2).show(ui, |ui| {
        let l = ui.label("Scale [pixels per mm]");
        changed |= ui
            .add_enabled(
                !e.running(),
                egui::DragValue::new(&mut e.settings.pix_per_mm)
                    .speed(0.1)
                    .range(1.0..=1000.0),
            )
            .labelled_by(l.id)
            .changed();
        ui.end_row();
        let l = ui.label("Hours between photos");
        changed |= ui
            .add_enabled(
                !e.running(),
                egui::DragValue::new(&mut e.settings.hours_per_frame)
                    .speed(0.05)
                    .range(0.01..=100.0),
            )
            .labelled_by(l.id)
            .changed();
        ui.end_row();
    });
    if changed {
        e.save_settings();
    }
    if let Some(err) = &e.settings_error {
        ui.colored_label(look::error(ui), err);
    }
    let open = e.settings_screen.is_some();
    let r = ui
        .add_enabled(e.config.is_some() || open, egui::Button::new("All settings...").selected(open))
        .on_hover_text(format!("Every setting explained, with examples. Saved in {}", e.toml.display()));
    if r.clicked() {
        e.settings_screen = match (&e.config, open) {
            (Some(c), false) => Some(settings::Screen::new(c)),
            _ => None,
        };
    }
    let n = e.config.as_ref().map_or(0, settings::changed);
    if n > 0 {
        let s = if n == 1 { "" } else { "s" };
        ui.label(
            egui::RichText::new(format!("{n} setting{s} not at the default"))
                .small()
                .color(look::own(ui)),
        );
    }

    ui.add_space(8.0);
    ui.separator();
    seedling_panel(ui, e);

    // Suggested lines [the guided search found no stem in these photos]
    if e.has_suggestions() {
        ui.add_space(8.0);
        ui.separator();
        let open = e.open_suggestions();
        if open.is_empty() {
            ui.label(egui::RichText::new("Suggested lines: all checked").strong());
        } else {
            ui.label(
                egui::RichText::new(format!("Suggested lines to check: {}", open.len()))
                    .strong()
                    .color(look::warn(ui)),
            );
            ui.small(
                "Not detected in these photos; left out of the analysis until you accept or fix them.",
            );
            let hpf = e.settings.hours_per_frame;
            let mut go = None;
            egui::ScrollArea::vertical()
                .max_height(150.0)
                .id_salt("suggested lines")
                .show(ui, |ui| {
                    for &(si, f) in &open {
                        let number = e.cuts.as_ref().map_or(0, |c| c.seedlings[si].number);
                        let here = e.seedling == Some(si) && e.frame == f;
                        let text = format!(
                            "Seedling {number}, hour {}",
                            hypophocus::plot::label(f as f64 * hpf)
                        );
                        if ui.selectable_label(here, text).clicked() {
                            go = Some((si, f));
                        }
                    }
                });
            if let Some((si, f)) = go {
                viewer::show_line(e, si, f);
            }
            if ui.button("Next suggestion (N)").clicked() {
                e.next_suggestion();
            }
        }
    }

    // Found by the last run
    if !e.to_check.is_empty() && e.cuts.is_some() {
        ui.add_space(8.0);
        ui.separator();
        let title = format!("Worth a look: {}", e.to_check.len());
        let title = egui::RichText::new(title).strong().color(look::warn(ui));
        egui::CollapsingHeader::new(title).id_salt("to check").show(ui, |ui| {
            for note in &e.to_check {
                ui.add(egui::Label::new(egui::RichText::new(note).small()).wrap());
            }
        });
    }

    // Corrections
    if e.cuts.is_some() {
        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new("Cut corrections").strong());
        let (dots, points) = (&e.corrections.corrections, &e.corrections.guides);
        let here = e.image_name().map_or(0, |img| {
            dots.iter().filter(|c| c.image == img).count()
                + points.iter().filter(|c| c.image == img).count()
        });
        let all = dots.len() + points.len();
        ui.small(format!("{all} in all, {here} in this photo"));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(here > 0, egui::Button::new("Clear this photo"))
                .clicked()
            {
                if let Some(img) = e.image_name() {
                    e.corrections.remove(Some(&img), None, None);
                    e.save_corrections();
                }
            }
            if ui
                .add_enabled(
                    all > 0,
                    egui::Button::new("Clear all..."),
                )
                .clicked()
            {
                *confirm_clear_all = true;
            }
        });
        if *confirm_clear_all {
            ui.horizontal(|ui| {
                ui.colored_label(
                    look::ask(ui),
                    "Delete every correction?",
                );
                if ui.button("Delete").clicked() {
                    e.corrections.remove(None, None, None);
                    e.save_corrections();
                    *confirm_clear_all = false;
                }
                if ui.button("Cancel").clicked() {
                    *confirm_clear_all = false;
                }
            });
        }
        ui.add_space(4.0);
        if ui.button("How to correct...").clicked() {
            help.button(ui.ctx());
        }
    }
}

/// The run button's colour.
const ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 114, 178);
/// Frames the example picture closest to a setting.
pub const HINT: egui::Color32 = egui::Color32::from_rgb(0, 200, 240);

/// Bottom of the sidebar: status, log, the big run button and "Show results".
fn analysis_panel(ui: &mut egui::Ui, ctx: &egui::Context, e: &mut Experiment) {
    if !e.log.is_empty() {
        egui::CollapsingHeader::new("Log")
            .default_open(false)
            .show(ui, |ui| {
                // Also: mark some of it and press Ctrl/Cmd + C
                if ui.small_button("Copy log").clicked() {
                    ui.ctx().copy_text(e.log.join("\n"));
                }
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for l in &e.log {
                            ui.add(
                                egui::Label::new(egui::RichText::new(l).small().monospace()).wrap(),
                            );
                        }
                    });
            });
    }
    if e.running() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Analysing... this takes a minute or two.");
        });
    } else if e.unanalysed {
        ui.colored_label(look::hint(ui), "Changes since the last analysis: run it to use them.");
    } else if let Some((tip, button, frame)) = e.fast_track() {
        ui.label(egui::RichText::new(tip).small().color(look::hint(ui)));
        // Secondary: only a frame in the colour of the run button
        let go = egui::Button::new(button)
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(1.5, ACCENT))
            .min_size(egui::vec2(ui.available_width(), 26.0));
        if ui.add(go).clicked() {
            e.frame = frame;
            e.settings_screen = None;
        }
    } else if e.cuts.is_none() && !e.frames.is_empty() {
        ui.small("Not analysed yet: run the analysis to see the seedlings.");
    } else if e.frames.is_empty() {
        ui.small("Choose the photo folder first.");
    }
    ui.add_space(4.0);
    let blocked = e.resolve_fields().1.iter().any(|n| n.level == Level::Block);
    if blocked {
        ui.colored_label(
            look::error(ui),
            "Fix the seedlings and groups first [see above].",
        );
    }
    let can_run = !e.frames.is_empty() && !e.running() && !blocked;
    let label = if e.running() {
        "Analysing..."
    } else if e.cuts.is_none() {
        "Run analysis"
    } else {
        "Re-run analysis"
    };
    let accent = ACCENT;
    let run = egui::Button::new(
        egui::RichText::new(label)
            .size(17.0)
            .strong()
            .color(egui::Color32::WHITE),
    )
    .fill(if can_run {
        accent
    } else {
        egui::Color32::from_gray(55)
    })
    .min_size(egui::vec2(ui.available_width(), 40.0));
    if ui.add_enabled(can_run, run).clicked() {
        e.start_run(ctx);
    }
    ui.add_space(2.0);
    let dir = e.result_dir.clone().filter(|d| d.exists());
    let show = ui
        .add_enabled(
            dir.is_some(),
            egui::Button::new("Show results").min_size(egui::vec2(ui.available_width(), 28.0)),
        )
        .on_hover_text("Open the results folder")
        .on_disabled_hover_text("No results yet: run the analysis first");
    if show.clicked() {
        if let Some(d) = &dir {
            let _ = open_folder(d);
        }
    }
}

/// Colour of group `i` [of the saved groups] in the photo, as in the
/// graphs; while a colour is being picked, the one picked.
pub fn group_colour(e: &Experiment, i: usize) -> egui::Color32 {
    let row = e
        .picked
        .groups
        .get(i)
        .and_then(|(name, _)| e.fields.groups.iter().position(|g| g.name.trim() == name));
    rgb(row.map_or_else(|| e.picked.colour(i), |r| e.fields.colour(r)))
}

fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

/// Size of the colour button of a group.
const COLOUR_BUTTON: egui::Vec2 = egui::vec2(18.0, 18.0);

/// The colour of group row `i`: a button opening a menu with the offered
/// colours and a picker for any other. Whether the colour changed, and
/// whether the menu is open.
fn colour_button(ui: &mut egui::Ui, e: &mut Experiment, i: usize, enabled: bool) -> (bool, bool) {
    let c = e.fields.colour(i);
    let name = e.fields.groups[i].name.trim().to_string();
    let what = if name.is_empty() {
        format!("Colour of group {}", i + 1)
    } else {
        format!("Colour of group {name}")
    };
    let r = ui
        .add_enabled(
            enabled,
            egui::Button::new("")
                .fill(rgb(c))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(200)))
                .min_size(COLOUR_BUTTON),
        )
        .on_hover_text(format!("{what}: click to change it"));
    let label = what.clone();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
    let mut changed = false;
    let popup = egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let open = popup.is_open();
    popup.show(|ui| {
        ui.label(what);
        ui.horizontal(|ui| {
            for (pc, pname) in seedlings::PALETTE {
                let on = pc == c;
                let b = ui
                    .add(
                        egui::Button::new("")
                            .fill(rgb(pc))
                            .stroke(if on {
                                egui::Stroke::new(2.0, ui.visuals().strong_text_color())
                            } else {
                                egui::Stroke::new(1.0, egui::Color32::from_gray(120))
                            })
                            .min_size(egui::vec2(22.0, 22.0)),
                    )
                    .on_hover_text(pname);
                b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, pname));
                if b.clicked() {
                    e.fields.groups[i].colour = Some(pc);
                    changed = true;
                    ui.close();
                }
            }
        });
        ui.add_space(4.0);
        ui.label("Any other colour:");
        let mut any = c;
        if crate::picker::picker(ui, ui.make_persistent_id(("colour", i)), &mut any) {
            e.fields.groups[i].colour = Some(any);
            changed = true;
        }
    });
    (changed, open)
}

/// Which seedlings to analyse, and the groups.
fn seedling_panel(ui: &mut egui::Ui, e: &mut Experiment) {
    egui::CollapsingHeader::new(egui::RichText::new("Seedlings and groups").strong())
        .default_open(true)
        .show(ui, |ui| {
            ui.small("Seedling numbers as in the photo, separated by commas, e.g. 3, 4, 15. Saved when you press Enter or click elsewhere.");
            ui.add_space(4.0);
            let enabled = !e.running();
            let mut save = false;
            let field = |ui: &mut egui::Ui, text: &mut String, hint: &str, w: f32| {
                ui.add_enabled(
                    enabled,
                    egui::TextEdit::singleline(text).hint_text(hint).desired_width(w),
                )
                .lost_focus()
            };
            egui::Grid::new("include").num_columns(2).show(ui, |ui| {
                ui.label("Only these");
                save |= field(ui, &mut e.fields.include, "empty: all", f32::INFINITY);
                ui.end_row();
                ui.label("Leave out");
                save |= field(ui, &mut e.fields.exclude, "e.g. 2, 9", f32::INFINITY);
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.label("Groups");
            let mut remove = None;
            let mut pick_open = false;
            let n_groups = e.fields.groups.len();
            for i in 0..n_groups {
                // Colour, name and Remove, then the numbers below [they are
                // the longer]: in the order Tab goes through them
                ui.horizontal(|ui| {
                    let (changed, open) = colour_button(ui, e, i, enabled);
                    e.colour_changed |= changed;
                    pick_open |= open;
                    // Room for Remove after the name: as wide as it was last
                    // time [at first more than enough: a guess too small
                    // would push the sidebar wider]
                    let id = egui::Id::NULL.with("remove button width");
                    let rw: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(100.0);
                    let w = (ui.available_width() - rw - ui.spacing().item_spacing.x).max(40.0);
                    let g = &mut e.fields.groups[i];
                    let r = ui.add_enabled(
                        enabled,
                        egui::TextEdit::singleline(&mut g.name)
                            .hint_text("group name, e.g. Col-0")
                            .desired_width(w),
                    );
                    if e.focus_group == Some(i) {
                        r.request_focus();
                        e.focus_group = None;
                    }
                    save |= r.lost_focus();
                    let r = ui.add_enabled(enabled, egui::Button::new("Remove").small());
                    ui.data_mut(|d| d.insert_temp(id, r.rect.width()));
                    if r.clicked() {
                        remove = Some(i);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(COLOUR_BUTTON.x + ui.spacing().item_spacing.x);
                    let g = &mut e.fields.groups[i];
                    save |= field(ui, &mut g.numbers, "seedlings, e.g. 3, 4, 5", f32::INFINITY);
                });
                ui.add_space(2.0);
            }
            if let Some(i) = remove {
                e.fields.groups.remove(i);
                save = true;
            }
            if ui
                .add_enabled(enabled, egui::Button::new("Add group"))
                .clicked()
            {
                e.fields.add_group();
                e.focus_group = Some(e.fields.groups.len() - 1);
            }
            // A colour is saved once its menu is closed
            if e.colour_changed {
                if pick_open {
                    ui.ctx().request_repaint();
                } else {
                    e.colour_changed = false;
                    save = true;
                }
            }
            for n in e.resolve_fields().1 {
                let c = match n.level {
                    Level::Block => look::error(ui),
                    Level::Warn => look::warn(ui),
                    Level::Info => look::dim(ui),
                };
                let text = if n.level == Level::Block {
                    format!("{} Not saved.", n.text)
                } else {
                    n.text
                };
                ui.add(egui::Label::new(egui::RichText::new(text).small().color(c)).wrap());
            }
            if save {
                e.save_picked();
            }
        });
}

fn open_folder(dir: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let cmd = "xdg-open";
    std::process::Command::new(cmd).arg(dir).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_hints_follow_the_number() {
        let fit = |gb, photos: &[usize]| memory_hints(gb, photos, None).remove(1);
        assert!(fit(1.0, &[]).starts_with("1 GB is enough for about 35 photos"));
        let plate = [Memory::photo_bytes(3727, 3062); 24];
        assert!(fit(1.0, &plate).contains("all 24 photos of this experiment [they need about 0.7"));
        assert!(fit(0.7, &plate).contains("for all 24 photos"));
        assert!(fit(0.5, &plate).starts_with("0.5 GB is enough for 18 of the 24 photos"));
        // Other sizes, also mixed
        let large = [Memory::photo_bytes(8000, 6000); 24];
        assert!(fit(1.0, &large).starts_with("1 GB is enough for 8 of the 24 photos"));
        assert!(fit(1.0, &large).contains("[all of them need about 2.7 GB]"));
        let mixed = [&plate[..12], &large[..12]].concat();
        assert!(fit(1.0, &mixed).starts_with("1 GB is enough for 18 of the 24 photos"));
        // By the computer: 16 and 48 GB, a small one, and not known
        let suited = |gb, ram| memory_hints(gb, &plate, ram).remove(2);
        assert!(suited(1.0, Some(16.0)).contains("has 16 GB of RAM: up to 4 GB"));
        assert!(suited(6.0, Some(16.0)).contains("more than 4 GB for the photos it can get slow"));
        assert!(suited(6.0, Some(48.0)).contains("has 48 GB of RAM: up to 12 GB"));
        assert!(suited(1.0, Some(4.0)).contains("up to 1 GB for the photos is fine"));
        assert!(suited(1.0, None).starts_with("If the computer gets slow"));
    }

    #[test]
    fn this_computer_says_its_memory() {
        let ram = crate::platform::ram().unwrap();
        assert!((1.0..100_000.0).contains(&ram), "{ram}");
    }
}
