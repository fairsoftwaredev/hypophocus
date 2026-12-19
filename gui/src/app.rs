//! The window: experiments in the sidebar, the open experiment's photos
//! with midlines and cut points in the middle.

use crate::data::{Cuts, Loader, Textures};
use crate::experiments::{self, Settings};
use crate::viewer::{self, View};
use hypoquantyl::plate::cuts::{Correction, Corrections, End, CORRECTIONS, CUTS};
use hypoquantyl::plate::{list_frames, PlateConfig};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

pub struct App {
    pub base: PathBuf,
    pub experiments: Vec<String>,
    new_name: String,
    new_error: Option<String>,
    pub exp: Option<Experiment>,
    /// Asks before deleting all corrections
    confirm_clear_all: bool,
}

/// Messages from the analysis thread.
enum RunMsg {
    Log(String),
    Done(Result<(), String>),
}

pub struct Experiment {
    pub name: String,
    pub toml: PathBuf,
    pub settings: Settings,
    pub settings_error: Option<String>,
    pub frames: Vec<PathBuf>,
    pub frames_error: Option<String>,
    /// Output folder of the run [results/<photo folder>]
    pub result_dir: Option<PathBuf>,
    pub cuts: Option<Cuts>,
    pub corrections: Corrections,
    /// Corrections changed since the last analysis
    pub unanalysed: bool,
    pub frame: usize,
    /// Index into cuts.seedlings
    pub seedling: Option<usize>,
    pub view: Option<View>,
    pub textures: Textures,
    loader: Option<Loader>,
    pub photo_error: Option<String>,
    run: Option<Receiver<RunMsg>>,
    pub log: Vec<String>,
    pub drag: Option<viewer::Drag>,
    /// Where the photo was drawn last [screen]
    pub last_canvas: Option<egui::Rect>,
}

impl App {
    pub fn new(base: PathBuf) -> Self {
        let experiments = experiments::list(&base);
        App {
            base,
            experiments,
            new_name: String::new(),
            new_error: None,
            exp: None,
            confirm_clear_all: false,
        }
    }

    pub fn open(&mut self, name: &str) {
        let toml = self.base.join(name).join(experiments::SETTINGS);
        let mut e = Experiment {
            name: name.to_string(),
            toml,
            settings: Settings {
                images: String::new(),
                extension: "tif".into(),
                pix_per_mm: 30.0,
                hours_per_frame: 1.0,
            },
            settings_error: None,
            frames: Vec::new(),
            frames_error: None,
            result_dir: None,
            cuts: None,
            corrections: Corrections::default(),
            unanalysed: false,
            frame: 0,
            seedling: None,
            view: None,
            textures: Textures::new(),
            loader: None,
            photo_error: None,
            run: None,
            log: Vec::new(),
            drag: None,
            last_canvas: None,
        };
        match experiments::read_settings(&e.toml) {
            Ok(s) => e.settings = s,
            Err(err) => e.settings_error = Some(format!("{err:#}")),
        }
        e.reload();
        self.exp = Some(e);
    }
}

impl Experiment {
    /// Photos, results and corrections, read again from the files.
    pub fn reload(&mut self) {
        self.frames.clear();
        self.frames_error = None;
        self.result_dir = None;
        self.cuts = None;
        self.textures.clear();
        self.loader = None;
        self.photo_error = None;
        if self.settings.images.is_empty() {
            return;
        }
        match list_frames(Path::new(&self.settings.images), &self.settings.extension) {
            Ok(f) => self.frames = f,
            Err(err) => self.frames_error = Some(format!("{err:#}")),
        }
        self.frame = self.frame.min(self.frames.len().saturating_sub(1));
        if let Ok(cfg) = PlateConfig::load(&self.toml) {
            let dir = cfg.result_dir();
            self.cuts = Cuts::load(&dir.join(CUTS)).ok();
            self.corrections = Corrections::load(&dir.join(CORRECTIONS))
                .ok()
                .flatten()
                .unwrap_or_default();
            // Corrections saved after the last analysis
            let modified = |f: &str| {
                std::fs::metadata(dir.join(f))
                    .and_then(|m| m.modified())
                    .ok()
            };
            self.unanalysed = match (modified(CORRECTIONS), modified(CUTS)) {
                (Some(c), Some(k)) => c > k,
                _ => false,
            };
            self.result_dir = Some(dir);
        }
        if self
            .seedling
            .is_some_and(|s| self.cuts.as_ref().map_or(true, |c| s >= c.seedlings.len()))
        {
            self.seedling = None;
        }
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Image name of the shown photo [no extension], as corrections use it.
    pub fn image_name(&self) -> Option<String> {
        self.frames
            .get(self.frame)
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
    }

    pub fn hours(&self) -> f64 {
        self.frame as f64 * self.settings.hours_per_frame
    }

    fn save_settings(&mut self) {
        match experiments::write_settings(&self.toml, &self.settings) {
            Ok(()) => self.settings_error = None,
            Err(err) => self.settings_error = Some(format!("{err:#}")),
        }
    }

    pub fn save_corrections(&mut self) {
        if let Some(dir) = &self.result_dir {
            let r = std::fs::create_dir_all(dir)
                .map_err(anyhow::Error::from)
                .and_then(|_| self.corrections.save(&dir.join(CORRECTIONS)));
            if let Err(err) = r {
                self.log
                    .push(format!("Error: could not save the corrections: {err:#}"));
            }
            self.unanalysed = true;
        }
    }

    /// Set or replace a correction for the shown photo.
    pub fn correct(&mut self, seedling_number: usize, end: End, at: [f32; 2]) {
        let Some(image) = self.image_name() else {
            return;
        };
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

    pub fn correction_at(&self, seedling_number: usize, end: End) -> Option<[f32; 2]> {
        let image = self.image_name()?;
        self.corrections
            .get(&image, seedling_number, end)
            .map(|q| [q[1] as f32, q[0] as f32])
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let toml = self.toml.clone();
        let ctx = ctx.clone();
        self.log.clear();
        self.log.push("Analysis started…".into());
        std::thread::spawn(move || {
            let tx = std::sync::Mutex::new(tx);
            let send = |m: RunMsg| {
                let _ = tx.lock().map(|t| t.send(m));
                ctx.request_repaint();
            };
            let r = (|| -> anyhow::Result<()> {
                let cfg = PlateConfig::load(&toml)?;
                let res = hypoquantyl::plate::run(&cfg, &|s| send(RunMsg::Log(s)))?;
                let dir = hypoquantyl::plate::output::write_all(&cfg, &res)?;
                send(RunMsg::Log(format!("Results in {}", dir.display())));
                Ok(())
            })();
            send(RunMsg::Done(r.map_err(|e| format!("{e:#}"))));
        });
        self.run = Some(rx);
    }

    /// Messages from the analysis and the photo loader.
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.run {
            let mut finished = None;
            while let Ok(m) = rx.try_recv() {
                match m {
                    RunMsg::Log(s) => self.log.push(s),
                    RunMsg::Done(r) => finished = Some(r),
                }
            }
            if let Some(r) = finished {
                self.run = None;
                match r {
                    Ok(()) => {
                        self.log.push("Analysis finished.".into());
                        self.unanalysed = false;
                    }
                    Err(e) => self.log.push(format!("Error: {e}")),
                }
                let frame = self.frame;
                self.reload();
                self.frame = frame.min(self.frames.len().saturating_sub(1));
            }
        }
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
        if let Some(e) = &mut self.exp {
            e.poll(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    /// The whole window [also used by the screenshot tests].
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(300.0)
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| self.sidebar(ui, &ctx));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::from_gray(20)))
            .show(ui, |ui| match &mut self.exp {
                None => {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(if self.experiments.is_empty() {
                                "Create an experiment in the sidebar to start."
                            } else {
                                "Choose an experiment in the sidebar."
                            })
                            .size(18.0)
                            .color(egui::Color32::from_gray(170)),
                        );
                    });
                }
                Some(e) => viewer::show(ui, e),
            });
    }

    /// Poll the background work [the tests call this; the window calls
    /// it through logic].
    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(e) = &mut self.exp {
            e.poll(ctx);
        }
    }
}

impl App {
    fn sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // The analysis stays pinned at the bottom of the sidebar
        if let Some(e) = &mut self.exp {
            egui::Panel::bottom("analysis")
                .resizable(false)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 8)))
                .show(ui, |ui| analysis_panel(ui, ctx, e));
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(6.0);
            ui.heading("Experiments");
            ui.add_space(4.0);
            if self.experiments.is_empty() {
                ui.label(egui::RichText::new("No experiments yet.").italics());
            }
            let mut open = None;
            let current = self.exp.as_ref().map(|e| e.name.clone());
            for name in &self.experiments {
                if ui
                    .selectable_label(current.as_deref() == Some(name.as_str()), name)
                    .clicked()
                {
                    open = Some(name.clone());
                }
            }
            if let Some(n) = open {
                if current.as_deref() != Some(n.as_str()) {
                    self.open(&n);
                }
            }
            ui.add_space(6.0);
            ui.label("New experiment:");
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.new_name)
                        .hint_text("name, e.g. Doro_phot1")
                        .desired_width(170.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if r.changed() {
                    self.new_error = None;
                }
                if (ui.button("Create").clicked() || enter) && !self.new_name.trim().is_empty() {
                    match experiments::create(&self.base, &self.new_name) {
                        Ok(name) => {
                            self.new_name.clear();
                            self.new_error = None;
                            self.experiments = experiments::list(&self.base);
                            self.open(&name);
                        }
                        Err(e) => self.new_error = Some(format!("{e:#}")),
                    }
                }
            });
            match experiments::folder_name(&self.new_name) {
                Ok(f) if f != self.new_name => {
                    ui.small(format!("Folder: {f}"));
                }
                Err(e) if !self.new_name.trim().is_empty() => {
                    ui.colored_label(egui::Color32::from_rgb(230, 120, 60), e);
                }
                _ => {}
            }
            if let Some(e) = &self.new_error {
                ui.colored_label(egui::Color32::from_rgb(230, 80, 60), e);
            }
            ui.small(format!("Stored in {}", self.base.display()));

            let Some(e) = &mut self.exp else { return };
            ui.separator();
            ui.heading(&e.name);
            ui.add_space(4.0);
            experiment_panel(ui, e, &mut self.confirm_clear_all);
        });
    }
}

fn experiment_panel(ui: &mut egui::Ui, e: &mut Experiment, confirm_clear_all: &mut bool) {
    // Photos
    ui.label(egui::RichText::new("Photos").strong());
    if e.settings.images.is_empty() {
        ui.label("No photo folder chosen yet.");
    } else {
        ui.add(egui::Label::new(egui::RichText::new(&e.settings.images).small()).wrap());
    }
    if ui
        .add_enabled(!e.running(), egui::Button::new("Choose photo folder…"))
        .clicked()
    {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Folder with the photos")
            .pick_folder()
        {
            e.settings.images = dir.display().to_string();
            // The extension of the photos found there
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let exts: Vec<String> = rd
                    .filter_map(|x| x.ok())
                    .filter_map(|x| {
                        x.path()
                            .extension()
                            .map(|s| s.to_string_lossy().to_lowercase())
                    })
                    .filter(|x| ["tif", "tiff", "png", "jpg", "jpeg", "bmp"].contains(&x.as_str()))
                    .collect();
                if !exts.is_empty() && !exts.contains(&e.settings.extension.to_lowercase()) {
                    e.settings.extension = exts[0].clone();
                }
            }
            e.save_settings();
            e.frame = 0;
            e.view = None;
            e.reload();
        }
    }
    if let Some(err) = &e.frames_error {
        ui.colored_label(egui::Color32::from_rgb(230, 80, 60), err);
    } else if !e.frames.is_empty() {
        ui.small(format!(
            "{} photos (.{})",
            e.frames.len(),
            e.settings.extension
        ));
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Settings").strong());
    let mut changed = false;
    egui::Grid::new("settings").num_columns(2).show(ui, |ui| {
        ui.label("Scale [pixels per mm]");
        changed |= ui
            .add_enabled(
                !e.running(),
                egui::DragValue::new(&mut e.settings.pix_per_mm)
                    .speed(0.1)
                    .range(1.0..=1000.0),
            )
            .changed();
        ui.end_row();
        ui.label("Hours between photos");
        changed |= ui
            .add_enabled(
                !e.running(),
                egui::DragValue::new(&mut e.settings.hours_per_frame)
                    .speed(0.05)
                    .range(0.01..=100.0),
            )
            .changed();
        ui.end_row();
    });
    if changed {
        e.save_settings();
    }
    if let Some(err) = &e.settings_error {
        ui.colored_label(egui::Color32::from_rgb(230, 80, 60), err);
    }
    ui.small(format!("All other settings: {}", e.toml.display()));

    // Corrections
    if e.cuts.is_some() {
        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new("Cut corrections").strong());
        let here = e.image_name().map_or(0, |img| {
            e.corrections
                .corrections
                .iter()
                .filter(|c| c.image == img)
                .count()
        });
        ui.small(format!(
            "{} in all, {} in this photo",
            e.corrections.corrections.len(),
            here
        ));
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
                    !e.corrections.corrections.is_empty(),
                    egui::Button::new("Clear all…"),
                )
                .clicked()
            {
                *confirm_clear_all = true;
            }
        });
        if *confirm_clear_all {
            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(230, 120, 60),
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
        ui.collapsing("How to correct", |ui| {
            ui.small(
                "• Drag a dot to where the hypocotyl really starts or ends.\n\
                 • Top dot: below the cotyledons. Bottom dot: root-shoot junction.\n\
                 • White: found automatically. Cyan: corrected by you.\n\
                 • Right-click a cyan dot, or point at it and press Delete, to undo.\n\
                 • ← → change the photo, ↑ ↓ the seedling.\n\
                 • Scroll to move, pinch or Ctrl/⌘ + scroll to zoom.\n\
                 • Then press \"Run again\" at the bottom.",
            );
        });
    }
}

/// Bottom of the sidebar: status, log, "Output" and the big run button.
fn analysis_panel(ui: &mut egui::Ui, ctx: &egui::Context, e: &mut Experiment) {
    if !e.log.is_empty() {
        egui::CollapsingHeader::new("Log")
            .default_open(e.running())
            .show(ui, |ui| {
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
            ui.label("Analysing… this takes a minute or two.");
        });
    } else if e.unanalysed {
        ui.colored_label(
            egui::Color32::from_rgb(0, 200, 240),
            "Corrections changed: run the analysis to use them.",
        );
    } else if e.cuts.is_none() && !e.frames.is_empty() {
        ui.small("Not analysed yet: run the analysis to see the seedlings.");
    } else if e.frames.is_empty() {
        ui.small("Choose the photo folder first.");
    }
    ui.add_space(4.0);
    let can_run = !e.frames.is_empty() && !e.running();
    let label = if e.running() {
        "Analysing…"
    } else if e.cuts.is_none() {
        "Run analysis     "
    } else {
        "Run again     "
    };
    let height = 40.0;
    ui.horizontal(|ui| {
        let dir = e.result_dir.clone().filter(|d| d.exists());
        let output = ui
            .add_enabled(
                dir.is_some(),
                egui::Button::new("Output").min_size(egui::vec2(80.0, height)),
            )
            .on_hover_text("Open the results folder")
            .on_disabled_hover_text("No results yet: run the analysis first");
        if output.clicked() {
            if let Some(d) = &dir {
                let _ = open_folder(d);
            }
        }
        let accent = egui::Color32::from_rgb(0, 114, 178);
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
        .min_size(egui::vec2(ui.available_width(), height));
        let r = ui.add_enabled(can_run, run);
        if !e.running() {
            // A play triangle at the right end of the button
            let c = egui::pos2(r.rect.right() - 24.0, r.rect.center().y);
            let colour = if can_run {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_gray(140)
            };
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(-6.0, -8.0),
                    c + egui::vec2(8.0, 0.0),
                    c + egui::vec2(-6.0, 8.0),
                ],
                colour,
                egui::Stroke::NONE,
            ));
        }
        if r.clicked() {
            e.start_run(ctx);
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
