//! The "How to correct" window: what the marks on the photo mean and how
//! each correction is made, step by step, with a picture per step in the
//! style of the settings screen. It can stay open beside the photo.

use crate::figures::{self as fig, Mark, Pic};
use crate::look;
use crate::platform::{COMMAND, DELETE};
use egui::RichText;

pub const TITLE: &str = "How to correct";

/// A picture and what it shows: a title and a sentence.
type Step = (fn(&Pic), &'static str, &'static str);

/// Size of the sentences below the pictures.
const NOTE: f32 = 12.5;

/// The window; `open` is set to false when it is closed.
pub fn show(ctx: &egui::Context, open: &mut bool) {
    let room = ctx.content_rect();
    egui::Window::new(TITLE)
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(780.0f32.min(room.width() - 60.0))
        .default_height(700.0f32.min(room.height() - 80.0))
        .min_width(420.0)
        // Over the photo, not over the sidebar with its buttons
        .default_pos(egui::pos2(330.0f32.min(room.width() * 0.3), 40.0))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width() - 12.0);
                    content(ui);
                });
        });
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
                ("Esc".to_string(), "no seedling selected; closes this window first"),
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
