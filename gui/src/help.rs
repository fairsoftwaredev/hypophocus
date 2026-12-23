//! The "How to correct" window: what the marks on the photo mean and how
//! each correction is made, step by step, with a picture per step in the
//! style of the settings screen. A window of its own on the desktop, so it
//! can be dragged off the photo, onto a second screen too, while the photo
//! is worked on. Where the two overlap it lies on top. It closes with the
//! app.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::figures::{self as fig, Mark, Pic};
use crate::look;
use crate::platform::{COMMAND, DELETE};
use egui::{vec2, Pos2, RichText, Vec2, ViewportBuilder, ViewportClass, ViewportId, WindowLevel};

pub const TITLE: &str = "How to correct";

/// A picture and what it shows: a title and a sentence.
type Step = (fn(&Pic), &'static str, &'static str);

/// Size of the sentences below the pictures.
const NOTE: f32 = 12.5;

const SIZE: Vec2 = vec2(780.0, 700.0);

/// The window: whether it is open, and where.
#[derive(Default)]
pub struct Help {
    pub open: bool,
    /// Set by the window when it is closed there
    close: Arc<AtomicBool>,
    /// Where it was opened [none: where the system puts it], and its size:
    /// the same as long as it is open, or it would jump back there
    start: (Option<Pos2>, Option<Vec2>),
    /// Where it is now, for the next time
    last: (Option<Pos2>, Option<Vec2>),
    /// When the app was last the one in use [see level]
    used: f64,
}

fn id() -> ViewportId {
    ViewportId::from_hash_of("how_to_correct")
}

impl Help {
    /// The button: opens the window, or brings it to the front.
    pub fn button(&mut self, ctx: &egui::Context) {
        if ctx.embed_viewports() {
            self.open = !self.open;
        } else if self.open {
            ctx.send_viewport_cmd_to(id(), egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(id(), egui::ViewportCommand::Focus);
        } else {
            self.open = true;
            self.close.store(false, Ordering::Relaxed);
            // Over the photo, not over the sidebar with its buttons
            let app = ctx.input(|i| i.viewport().outer_rect);
            let photo = app.map(|r| r.min + vec2(330.0, 80.0));
            self.start = (self.last.0.or(photo), self.last.1);
            self.used = ctx.input(|i| i.time);
        }
    }

    /// Call in every frame in which the window may be seen.
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        // Where the system has no windows of their own, and in the tests:
        // inside the app
        if ctx.embed_viewports() {
            inside(ctx, &mut self.open);
            return;
        }
        // [first, also in the frame that closes it]
        let now = ctx.viewport_for(id(), |v| {
            let v = v.input.viewport();
            (v.outer_rect.map(|r| r.min), v.inner_rect.map(|r| r.size()))
        });
        self.last = (now.0.or(self.last.0), now.1.or(self.last.1));
        if self.close.swap(false, Ordering::Relaxed) {
            self.open = false;
            return;
        }
        let mut b = ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(crate::platform::icon())
            .with_window_level(self.level(ctx))
            .with_inner_size(self.start.1.unwrap_or(SIZE))
            .with_min_inner_size([420.0, 300.0]);
        if let Some(p) = self.start.0 {
            b = b.with_position(p);
        }
        let close = self.close.clone();
        ctx.show_viewport_deferred(id(), b, move |ui, class| {
            if class == ViewportClass::EmbeddedWindow {
                content(ui);
                return;
            }
            egui::CentralPanel::default().show(ui, scrolled);
            // Closed with its X, Escape, or Cmd/Ctrl + W
            let done = ui.input(|i| {
                i.viewport().close_requested()
                    || i.key_pressed(egui::Key::Escape)
                    || (i.modifiers.command && i.key_pressed(egui::Key::W))
            });
            if done {
                close.store(true, Ordering::Relaxed);
            }
            // The app closes it, and says whether it stays on top
            if done || ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(_)))) {
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
        });
    }

    /// In front of the app. The system only knows "in front of every
    /// window", so only as long as the app or this window is the one in
    /// use: in another program it must not be in the way.
    fn level(&mut self, ctx: &egui::Context) -> WindowLevel {
        // Going from one of the two windows to the other, neither is in use
        // for a moment
        const MOMENT: f64 = 0.3;
        let here = |v: ViewportId| ctx.viewport_for(v, |v| v.input.viewport().focused == Some(true));
        let now = ctx.input(|i| i.time);
        if here(ViewportId::ROOT) || here(id()) {
            self.used = now;
            return WindowLevel::AlwaysOnTop;
        }
        let left = MOMENT - (now - self.used);
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }
    }
}

fn scrolled(ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            content(ui);
        });
}

fn inside(ctx: &egui::Context, open: &mut bool) {
    let room = ctx.content_rect();
    egui::Window::new(TITLE)
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(SIZE.x.min(room.width() - 60.0))
        .default_height(SIZE.y.min(room.height() - 80.0))
        .min_width(420.0)
        // Over the photo, not over the sidebar with its buttons
        .default_pos(egui::pos2(330.0f32.min(room.width() * 0.3), 40.0))
        .show(ctx, scrolled);
}

fn content(ui: &mut egui::Ui) {
    ui.label(
        "The red line should run along the middle of each hypocotyl, from the root \
         to just below the cotyledons. Where it does not, correct it with the mouse, \
         right on the photo.",
    );

    heading(ui, "What the marks mean");
    egui::Grid::new("marks")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            for (m, name, text) in [
                (Mark::White, "White dot", "The hypocotyl starts or ends here, set automatically. Always worth a look."),
                (Mark::Cyan, "Cyan dot", "The same, put there by you."),
                (Mark::Ring, "Cyan ring", "Taken over from your correction in a nearby photo."),
                (Mark::Diamond, "Cyan diamond", "A guide point of yours: the line must pass here."),
                (Mark::NotYet, "Dashed cyan line", "Your dot is off the line: the next run follows the stem to it."),
                (Mark::Dashed, "Dashed orange line", "Only a suggestion: not counted until you accept it."),
            ] {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(46.0, 24.0), egui::Sense::hover());
                fig::mark(ui.painter(), rect, m);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(name).color(look::strong(ui)));
                    ui.label(text);
                });
                ui.end_row();
            }
        });

    heading(ui, "The line starts or ends in the wrong place");
    ui.label("Drag the dot. The top one belongs just below the cotyledons, the bottom one where the root begins. Zoom in and place the top one with care: the tip angle is measured just below it.");
    steps(ui, &[
        (fig::cut_wrong, "1. Find the dot", "Here the line runs on into the cotyledons."),
        (fig::cut_dragged, "2. Drag it", "Hold the left mouse button and move. A magnifier shows the exact spot."),
        (fig::cut_right, "3. Let go", "The dot is cyan now: corrected by you."),
    ]);

    heading(ui, "The line is too short");
    ui.label("Where the stem is faint or bends sharply, the line can stop far below the cotyledons. Drag its dot all the way, however far it is.");
    steps(ui, &[
        (fig::short_dragged, "1. Drag the dot to the tip", "Hold the left mouse button and move. A dashed line shows that it is not connected yet."),
        (fig::short_done, "2. Press \"Re-run analysis\"", "The line now follows the stem up to your dot."),
        (fig::short_guided, "3. Only if it went a wrong way", "Pull the line onto the stem at one or more spots [see below], and re-run."),
    ]);
    ui.add_space(6.0);
    ui.label("Found in two pieces, each with its own number? Correct the lower one, and enter the number of the other one under \"Leave out\" in the sidebar.");

    heading(ui, "The line runs beside the stem");
    ui.label("Pull the line itself onto the stem. This adds a guide point, and it counts for this photo only.");
    steps(ui, &[
        (fig::guide_grab, "1. Point at the red line", "A small hollow diamond shows where you can grab it."),
        (fig::guide_pull, "2. Pull it onto the stem", "Hold the left mouse button and move. The line follows as a smooth curve."),
        (fig::guide_done, "3. Let go", "Drag the diamond to move it. Still not right? Pull at a second spot."),
    ]);
    ui.add_space(6.0);
    ui.label("A dot or diamond far away, on the line of the seedling next to it, is not used. The app tells you while you drag it there.");

    heading(ui, "Undo a correction");
    ui.label(format!(
        "Right-click the cyan dot or diamond, or point at it and press {DELETE}. \
         \"Clear this photo\" in the sidebar undoes all corrections of the photo."
    ));
    steps(ui, &[
        (fig::undo_point, "Right-click it", "Press the right mouse button once. The same for dots and diamonds."),
        (fig::undone, "Back to before", "The line is the automatic one again."),
    ]);

    heading(ui, "Nearby photos follow");
    ui.label("You rarely need to correct the same dot in every photo: at the next run, the photos before and after take your dot over, until the automatic one is right again.");
    steps(ui, &[
        (|p| fig::carried(p, false), "You correct one photo", "The dot was too low in all three. You put it right in the last."),
        (|p| fig::carried(p, true), "After the next run", "The others follow [cyan ring]. Not right there? Drag that one too."),
    ]);

    heading(ui, "Suggested lines");
    ui.label("Where a seedling was not found in a photo, a dashed line suggests where it could be. Point at it: a small box with the choices opens. The N key jumps to the next one.");
    steps(ui, &[
        (fig::suggestion_open, "Not decided", "Not counted yet."),
        (fig::suggestion_accepted, "Click Accept", "It fits: counted like any other line. Dragging one of its dots accepts it too."),
        (fig::suggestion_ignored, "Click Ignore", "It does not fit: no data for this seedling in this photo."),
    ]);

    heading(ui, "Move around");
    egui::Grid::new("keys")
        .num_columns(2)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for (keys, what) in [
                ("Left / right arrow".to_string(), "previous / next photo"),
                ("Up / down arrow".to_string(), "previous / next seedling"),
                ("Esc".to_string(), "no seedling selected; pressed in this window: closes it"),
                ("Scroll, or swipe with two fingers".to_string(), "move the photo; with Shift: sideways"),
                (format!("{COMMAND} + scroll, or pinch"), "zoom in and out"),
                ("Hold Space and drag".to_string(), "move the photo with the mouse"),
            ] {
                ui.label(RichText::new(keys).color(look::strong(ui)));
                ui.label(what);
                ui.end_row();
            }
        });

    heading(ui, "When you are done");
    ui.label("Press \"Re-run analysis\" at the bottom of the sidebar. Only then do the results use your corrections.");
    ui.add_space(8.0);
}

fn heading(ui: &mut egui::Ui, s: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(s).size(17.0).color(look::strong(ui)));
    ui.add_space(4.0);
}

/// Pictures side by side, as wide as if there were three.
fn steps(ui: &mut egui::Ui, steps: &[Step]) {
    ui.add_space(6.0);
    let gap = 16.0;
    let w = ((ui.available_width() - 2.0 * gap) / 3.0).max(110.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (draw, title, text) in steps {
            ui.vertical(|ui| {
                ui.set_width(w);
                let size = egui::vec2(w, w * fig::SIZE.y / fig::SIZE.x);
                let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Image, true, format!("{title}: {text}"))
                });
                if ui.is_rect_visible(rect) {
                    draw(&Pic::new(ui.painter(), rect.shrink(1.0), false));
                }
                ui.label(RichText::new(*title).color(look::strong(ui)));
                ui.label(RichText::new(*text).size(NOTE).color(look::dim(ui)));
            });
        }
    });
}
