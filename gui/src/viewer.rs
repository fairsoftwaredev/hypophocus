//! The photo in the middle: zoom, pan, arrow keys, the midlines and the
//! cut points, which can be dragged.

use crate::app::{Experiment, Suggestion};
use crate::data::{Cut, FrameCuts};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use hypophocus::plate::cuts::{self, Decision, End};
use hypophocus::plate::guide;

/// Which part of the photo is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Screen points per photo pixel
    pub zoom: f32,
    /// Photo pixel at the middle of the canvas
    pub center: Pos2,
}

/// What can be dragged: one of the two cut points, or a guide point [its
/// place among the seedling's in this photo, from the base up].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Cut(End),
    Guide(usize),
}

/// A cut point or guide point being dragged.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// Index into cuts.seedlings
    pub seedling: usize,
    pub number: usize,
    pub grip: Grip,
    /// A guide point just pulled out of the line
    pub new: bool,
    /// Photo pixels
    pub at: [f32; 2],
}

const RED: Color32 = Color32::from_rgb(235, 40, 40);
const CYAN: Color32 = Color32::from_rgb(0, 220, 255);
const YELLOW: Color32 = Color32::from_rgb(255, 230, 0);
const GREY: Color32 = Color32::from_rgba_premultiplied(150, 150, 150, 150);
/// A suggested line not decided yet
pub const SUGGESTED: Color32 = Color32::from_rgb(255, 170, 60);
/// How near the pointer must be to grab a point or a line [screen points]
const GRAB: f32 = 10.0;

/// A cut point or guide point as drawn.
struct Handle {
    seedling: usize,
    number: usize,
    grip: Grip,
    at: Pos2,
    corrected: bool,
}

/// A seedling's line as drawn [photo pixels, base to apex], and what can
/// be grabbed of it.
struct Line {
    seedling: usize,
    number: usize,
    pts: Vec<[f32; 2]>,
    guides: Vec<[f32; 2]>,
}

/// The point of `pts` nearest to `p`, and its distance.
fn nearest(pts: &[[f32; 2]], p: [f32; 2]) -> (usize, f32) {
    pts.iter()
        .map(|a| (a[0] - p[0]).hypot(a[1] - p[1]))
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, f32::INFINITY))
}

fn wide(p: [f32; 2]) -> [f64; 2] {
    [p[0] as f64, p[1] as f64]
}

/// The line guide points of `fc` pull on.
fn unguided(fc: &FrameCuts) -> &Vec<[f32; 2]> {
    fc.unguided.as_ref().unwrap_or(&fc.uncut)
}

/// Whether the analysis would take the point `p`, set by hand, for one of
/// seedling `number` [false: it is on another seedling's line].
fn belongs(e: &Experiment, number: usize, fc: &FrameCuts, p: [f32; 2]) -> bool {
    // [row, col], as the analysis has them
    let turned = |p: [f32; 2]| [p[1] as f64, p[0] as f64];
    let many = |v: &[[f32; 2]]| v.iter().map(|&p| turned(p)).collect::<Vec<_>>();
    let all = e.cuts.iter().flat_map(|c| c.seedlings.iter().enumerate());
    let others: Vec<_> = all
        .filter(|(_, s)| s.number != number)
        .filter(|(si, _)| {
            matches!(
                e.suggestion(*si, e.frame),
                None | Some(Suggestion::Accepted | Suggestion::Fixed)
            )
        })
        .filter_map(|(_, s)| s.frames.get(e.frame)?.as_ref())
        .map(|o| many(unguided(o)))
        .collect();
    let others = others.iter().map(Vec::as_slice);
    cuts::belongs(turned(p), &many(unguided(fc)), others, e.settings.pix_per_mm)
}

/// The line of seedling `number` as it is now: pulled through its guide
/// points as the next analysis will do it, while one is dragged, too. Also
/// whether every point could be used [none is on another seedling's line].
fn current(e: &Experiment, number: usize, fc: &FrameCuts) -> (Vec<[f32; 2]>, Vec<[f32; 2]>, bool) {
    let drag = e.drag.filter(|d| d.number == number);
    let mut guides = e.guides(number);
    if let Some(d) = drag {
        match d.grip {
            Grip::Guide(k) if d.new => guides.insert(k.min(guides.len()), d.at),
            Grip::Guide(k) if k < guides.len() => guides[k] = d.at,
            _ => {}
        }
    }
    let old = unguided(fc);
    if guides.is_empty() {
        return (old.clone(), guides, true);
    }
    // Cut points set by hand or carried over: the line leads there as well
    let end = |end: End, cut: &Option<Cut>| {
        let dragged = drag.filter(|d| d.grip == Grip::Cut(end)).map(|d| d.at);
        let carried = || cut.as_ref().filter(|c| c.source == "carried").map(|c| c.at);
        dragged
            .or_else(|| e.correction_at(number, end))
            .or_else(carried)
    };
    let many = |v: &[[f32; 2]]| v.iter().map(|&p| wide(p)).collect::<Vec<_>>();
    let ends = [end(End::Bottom, &fc.bottom), end(End::Top, &fc.top)]
        .map(|p| p.filter(|&p| belongs(e, number, fc, p)).map(wide));
    let pulled = guides
        .iter()
        .all(|&p| belongs(e, number, fc, p))
        .then(|| guide::pull(&many(old), &many(&guides), ends, e.settings.pix_per_mm))
        .flatten();
    match pulled {
        Some(p) => {
            let line = p.line.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
            (line, guides, true)
        }
        None => (old.clone(), guides, false),
    }
}

pub fn show(ui: &mut egui::Ui, e: &mut Experiment) {
    if e.frames.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new("Choose the folder with the photos in the sidebar.")
                    .size(18.0)
                    .color(Color32::from_gray(170)),
            );
        });
        return;
    }
    let n = e.frames.len();
    let tex = e.textures.map.get(&e.frame).map(|(t, s)| (t.id(), *s));

    // Top bar: where we are, and the zoom
    let bar = egui::Frame::NONE
        .fill(Color32::from_gray(35))
        .inner_margin(egui::Margin::symmetric(10, 6));
    let mut fit = false;
    let mut zoom_by = 1.0;
    bar.show(ui, |ui| {
        ui.horizontal(|ui| {
            let seedling = e
                .seedling
                .and_then(|i| e.cuts.as_ref().map(|c| c.seedlings[i].number));
            let mut parts = Vec::new();
            if let Some(s) = seedling {
                parts.push(format!("seedling {s}"));
            }
            parts.push(e.image_name().unwrap_or_default());
            if n > 1 {
                parts.push(format!("hour {}", hypophocus::plot::label(e.hours())));
            }
            parts.push(format!("photo {} of {n}", e.frame + 1));
            ui.label(
                egui::RichText::new(parts.join("   |   "))
                    .size(16.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            if let (Some(i), Some(c)) = (e.seedling, &e.cuts) {
                if c.seedlings[i]
                    .frames
                    .get(e.frame)
                    .map_or(true, |f| f.is_none())
                {
                    ui.label(
                        egui::RichText::new("(not found in this photo)")
                            .color(Color32::from_gray(160)),
                    );
                }
                match e.suggestion(i, e.frame) {
                    Some(Suggestion::Open) => {
                        ui.label(
                            egui::RichText::new("(suggested line: not counted yet)")
                                .color(SUGGESTED),
                        );
                    }
                    Some(Suggestion::Ignored) => {
                        ui.label(
                            egui::RichText::new("(suggested line: ignored)")
                                .color(Color32::from_gray(160)),
                        );
                    }
                    Some(Suggestion::LeftOut) => {
                        ui.label(
                            egui::RichText::new("(suggested line of a seedling left out)")
                                .color(Color32::from_gray(160)),
                        );
                    }
                    _ => {}
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("Fit")
                    .on_hover_text("Show the whole photo")
                    .clicked()
                {
                    fit = true;
                }
                if ui.button("+").clicked() {
                    zoom_by = 1.5;
                }
                if ui.button("-").clicked() {
                    zoom_by = 1.0 / 1.5;
                }
                if let Some(v) = &e.view {
                    ui.label(format!("{:.0} %", v.zoom * 100.0));
                }
            });
        });
    });

    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    e.last_canvas = Some(rect);
    let painter = ui.painter_at(rect);
    let Some((tex_id, size)) = tex else {
        let msg = match &e.photo_error {
            Some(err) => format!("Could not load the photo: {err}"),
            None => "Loading photo...".into(),
        };
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            msg,
            egui::FontId::proportional(18.0),
            Color32::GRAY,
        );
        keys(ui, e, rect);
        return;
    };
    let img = Vec2::new(size[0] as f32, size[1] as f32);
    let fit_view = || View {
        zoom: (rect.width() / img.x).min(rect.height() / img.y) * 0.98,
        center: Pos2::new(img.x / 2.0, img.y / 2.0),
    };
    if e.view.is_none() || fit {
        e.view = Some(fit_view());
    }
    let mut v = e.view.unwrap();
    if zoom_by != 1.0 {
        v.zoom = (v.zoom * zoom_by).clamp(0.02, 20.0);
    }

    // Over the photo, a button clicked before keeps no keyboard focus:
    // Space would press it, and the arrow keys would not reach the viewer.
    // A text field keeps its focus.
    if resp.hovered() && !ui.ctx().text_edit_focused() {
        if let Some(id) = ui.memory(|m| m.focused()) {
            ui.memory_mut(|m| m.surrender_focus(id));
        }
    }
    // Space held: dragging moves the photo [the only way to drag it],
    // never a cut point
    let space = ui.input(|i| i.key_down(egui::Key::Space)) && !ui.ctx().text_edit_focused();

    // Scrolling moves [Shift + scroll: sideways], pinch or Cmd/Ctrl +
    // scroll zooms around the pointer, a two-finger swipe moves
    if resp.hovered() {
        let (scroll, zd, pointer) =
            ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
        if zd != 1.0 {
            if let Some(p) = pointer {
                let before = to_img(&v, rect, p);
                v.zoom = (v.zoom * zd).clamp(0.02, 20.0);
                let after = to_img(&v, rect, p);
                v.center += before - after;
            }
        } else if scroll != Vec2::ZERO {
            v.center -= scroll / v.zoom;
        }
    }

    // The seedlings in this photo, and their cut points
    let mut handles: Vec<Handle> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    if let Some(cuts) = &e.cuts {
        for (si, s) in cuts.seedlings.iter().enumerate() {
            let Some(Some(fc)) = s.frames.get(e.frame) else {
                continue;
            };
            if fc.uncut.len() < 2
                || matches!(
                    e.suggestion(si, e.frame),
                    Some(Suggestion::Ignored | Suggestion::LeftOut)
                )
            {
                continue;
            }
            let (pts, guides, _) = current(e, s.number, fc);
            for end in [End::Top, End::Bottom] {
                let (cut, line_end) = match end {
                    End::Top => (&fc.top, *pts.last().unwrap()),
                    End::Bottom => (&fc.bottom, pts[0]),
                };
                let corr = e.correction_at(s.number, end);
                // On the line, also where it was pulled since the last run
                let cut = cut.as_ref().map(|c| pts[nearest(&pts, c.at).0]);
                let at = corr.or(cut).unwrap_or(line_end);
                handles.push(Handle {
                    seedling: si,
                    number: s.number,
                    grip: Grip::Cut(end),
                    at: Pos2::new(at[0], at[1]),
                    corrected: corr.is_some(),
                });
            }
            handles.extend(guides.iter().enumerate().map(|(k, at)| Handle {
                seedling: si,
                number: s.number,
                grip: Grip::Guide(k),
                at: Pos2::new(at[0], at[1]),
                corrected: true,
            }));
            lines.push(Line {
                seedling: si,
                number: s.number,
                pts,
                guides,
            });
        }
    }
    // [not through a window or menu that lies on the photo]
    let pointer = ui
        .input(|i| i.pointer.interact_pos())
        .filter(|_| resp.contains_pointer() || resp.dragged() || resp.drag_stopped());
    let near = |p: Pos2| -> Option<usize> {
        handles
            .iter()
            .enumerate()
            .map(|(k, h)| (k, to_screen(&v, rect, h.at).distance(p)))
            .filter(|(_, d)| *d <= GRAB)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    };
    let hovered = pointer
        .filter(|p| rect.contains(*p) && !space)
        .and_then(near);

    // The place on a line [the part analysed] where a guide point can be
    // pulled out: line, point
    let on_line = |p: Pos2| -> Option<(usize, usize)> {
        let q = to_img(&v, rect, p);
        let cut = |l: &Line, end: End| {
            let h = handles
                .iter()
                .find(|h| h.seedling == l.seedling && h.grip == Grip::Cut(end))?;
            Some(nearest(&l.pts, [h.at.x, h.at.y]).0)
        };
        lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let (b, t) = (cut(l, End::Bottom)?, cut(l, End::Top)?);
                let (k, d) = nearest(l.pts.get(b..=t)?, [q.x, q.y]);
                (d * v.zoom <= GRAB).then_some((i, b + k, d))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, k, _)| (i, k))
    };
    let pull_here = pointer
        .filter(|p| rect.contains(*p) && !space && hovered.is_none() && e.drag.is_none())
        .and_then(on_line);

    // Dragging a cut point, a guide point, or the photo
    if resp.drag_started() && !space {
        // Where the button went down: the pointer has moved a little since
        let from = ui
            .input(|i| i.pointer.press_origin())
            .or(resp.interact_pointer_pos());
        if let Some(k) = from.and_then(near) {
            let h = &handles[k];
            e.drag = Some(Drag {
                seedling: h.seedling,
                number: h.number,
                grip: h.grip,
                new: false,
                at: [h.at.x, h.at.y],
            });
            e.seedling = Some(h.seedling);
        } else if let Some((i, k)) = from.and_then(on_line) {
            // A new guide point, after those nearer to the base
            let l = &lines[i];
            let before = |g: &&[f32; 2]| nearest(&l.pts, **g).0 < k;
            e.drag = Some(Drag {
                seedling: l.seedling,
                number: l.number,
                grip: Grip::Guide(l.guides.iter().filter(before).count()),
                new: true,
                at: l.pts[k],
            });
            e.seedling = Some(l.seedling);
        }
    }
    if resp.dragged() {
        match &mut e.drag {
            Some(d) => {
                if let Some(p) = resp.interact_pointer_pos() {
                    let q = to_img(&v, rect, p);
                    d.at = [q.x.clamp(0.0, img.x - 1.0), q.y.clamp(0.0, img.y - 1.0)];
                }
            }
            // Only with Space held: a plain drag on an empty spot is kept
            // free for later [e.g. selecting seedlings with a box]
            None if space => v.center -= resp.drag_delta() / v.zoom,
            None => {}
        }
    }
    if resp.drag_stopped() {
        if let Some(d) = e.drag {
            match d.grip {
                Grip::Cut(end) => e.correct(d.number, end, d.at),
                Grip::Guide(_) => {
                    // On another seedling: back to how it was
                    let now = e.cuts.as_ref().and_then(|c| {
                        let fc = c.seedlings.get(d.seedling)?.frames.get(e.frame)?;
                        let (_, guides, used) = current(e, d.number, fc.as_ref()?);
                        used.then_some(guides)
                    });
                    if let Some(guides) = now {
                        e.set_guides(d.number, &guides);
                    }
                }
            }
            e.drag = None;
        }
    }
    // Undo a correction: right-click it, or point at it and press Delete
    if let Some(k) = hovered {
        let h = &handles[k];
        let del =
            ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
        if h.corrected && (resp.secondary_clicked() || del) {
            match h.grip {
                Grip::Cut(end) => e.uncorrect(h.number, end),
                Grip::Guide(k) => {
                    let mut guides = e.guides(h.number);
                    if k < guides.len() {
                        guides.remove(k);
                        e.set_guides(h.number, &guides);
                    }
                }
            }
        }
    }
    // A click on a midline picks that seedling
    if resp.clicked() && hovered.is_none() {
        if let (Some(p), Some(cuts)) = (resp.interact_pointer_pos(), &e.cuts) {
            let q = to_img(&v, rect, p);
            let best = cuts
                .seedlings
                .iter()
                .enumerate()
                .filter_map(|(si, s)| {
                    let fc = s.frames.get(e.frame)?.as_ref()?;
                    let d = fc
                        .uncut
                        .iter()
                        .map(|a| (a[0] - q.x).hypot(a[1] - q.y))
                        .fold(f32::INFINITY, f32::min);
                    Some((si, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((si, d)) = best {
                if d * v.zoom <= 15.0 {
                    e.seedling = Some(si);
                }
            }
        }
    }
    e.view = Some(v);

    // Drawing
    let r = Rect::from_min_max(
        to_screen(&v, rect, Pos2::ZERO),
        to_screen(&v, rect, img.to_pos2()),
    );
    painter.image(
        tex_id,
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    let Some(cuts) = &e.cuts else {
        keys(ui, e, rect);
        return;
    };
    let width = (v.zoom * 3.0).clamp(2.0, 4.0);
    // The suggested lines in view: seedling index, number, state, where
    // the top is and the line's outline [screen], how far the pointer is
    let mut suggested: Vec<(usize, usize, Suggestion, Pos2, Rect, f32)> = Vec::new();
    let pointer_at = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|p| rect.contains(*p) && !space && e.drag.is_none());
    for (si, s) in cuts.seedlings.iter().enumerate() {
        let Some(Some(fc)) = s.frames.get(e.frame) else {
            continue;
        };
        if fc.uncut.len() < 2 {
            continue;
        }
        let line = current(e, s.number, fc).0;
        let pts: Vec<Pos2> = line
            .iter()
            .map(|a| to_screen(&v, rect, Pos2::new(a[0], a[1])))
            .collect();
        if !rect.expand(200.0).intersects(Rect::from_points(&pts)) {
            continue;
        }
        let selected = e.seedling == Some(si);
        let suggestion = e.suggestion(si, e.frame);
        if let Some(st) = suggestion.filter(|st| *st != Suggestion::LeftOut) {
            let dist = pointer_at.map_or(f32::INFINITY, |p| {
                pts.windows(2)
                    .map(|w| to_segment(p, w[0], w[1]))
                    .fold(f32::INFINITY, f32::min)
            });
            suggested.push((si, s.number, st, pts[pts.len() - 1], Rect::from_points(&pts), dist));
        }
        if matches!(suggestion, Some(Suggestion::Ignored | Suggestion::LeftOut)) {
            // Ignored, or the seedling left out: a faint dashed line, no
            // cut points [and no box]
            painter.extend(egui::Shape::dashed_line(
                &pts,
                Stroke::new(if selected { 2.0 } else { 1.0 }, Color32::from_gray(140)),
                6.0,
                6.0,
            ));
            number_label(
                &painter,
                pts[pts.len() - 1],
                s.number.to_string(),
                selected,
                Color32::from_gray(140),
            );
            continue;
        }
        let open = suggestion == Some(Suggestion::Open);
        // The whole line thin, the part analysed red [a suggested line not
        // decided yet: dashed]
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.0, GREY)));
        let pos = |end: End| -> [f32; 2] {
            let grip = Grip::Cut(end);
            if let Some(d) = e.drag.filter(|d| d.seedling == si && d.grip == grip) {
                return d.at;
            }
            let h = handles
                .iter()
                .find(|h| h.seedling == si && h.grip == Grip::Cut(end))
                .unwrap();
            [h.at.x, h.at.y]
        };
        let idx = |p: [f32; 2]| nearest(&line, p).0;
        let (b, t) = (idx(pos(End::Bottom)), idx(pos(End::Top)));
        if t > b + 1 {
            let w = if selected { width + 2.0 } else { width };
            // Red, a group's colour [as in the graphs], or grey: left out
            let colour = match e.picked.kind(s.number) {
                crate::seedlings::Kind::Group(i) => crate::app::group_colour(e, i),
                crate::seedlings::Kind::Plain => RED,
                crate::seedlings::Kind::LeftOut => Color32::from_gray(150),
            };
            if open {
                painter.extend(egui::Shape::dashed_line(
                    &pts[b..=t],
                    Stroke::new(w, SUGGESTED),
                    8.0,
                    6.0,
                ));
            } else {
                painter.add(egui::Shape::line(
                    pts[b..=t].to_vec(),
                    Stroke::new(w, colour),
                ));
            }
        }
        // A cut point off the line: the next analysis follows the stem to
        // it, dashed until then
        for (end, k) in [(End::Bottom, b), (End::Top, t)] {
            let (at, set) = (pos(end), e.correction_at(s.number, end).is_some());
            let dragged = e.drag.is_some_and(|d| d.seedling == si && d.grip == Grip::Cut(end));
            let off = nearest(&line, at).1 as f64 > e.settings.pix_per_mm;
            if (set || dragged) && off && belongs(e, s.number, fc, at) {
                let to = to_screen(&v, rect, Pos2::new(at[0], at[1]));
                painter.extend(egui::Shape::dashed_line(&[pts[k], to], Stroke::new(1.5, CYAN), 6.0, 5.0));
            }
        }
        // Number above the top
        let top = pts[pts.len() - 1];
        number_label(
            &painter,
            top,
            if open {
                format!("{} ?", s.number)
            } else {
                s.number.to_string()
            },
            selected,
            YELLOW,
        );
        // Cut points: white found automatically, cyan corrected, a cyan ring
        // carried over from a correction in a neighbouring photo
        for end in [End::Top, End::Bottom] {
            let cut = if end == End::Top { &fc.top } else { &fc.bottom };
            let h = handles
                .iter()
                .find(|h| h.seedling == si && h.grip == Grip::Cut(end))
                .unwrap();
            let grip = Grip::Cut(end);
            let dragging = e.drag.is_some_and(|d| d.seedling == si && d.grip == grip);
            let at = to_screen(&v, rect, Pos2::new(pos(end)[0], pos(end)[1]));
            let hot = hovered.is_some_and(|k| handles[k].seedling == si && handles[k].grip == grip);
            if h.corrected || dragging {
                if let Some(a) = cut.as_ref().and_then(|c| c.auto.or(Some(c.at))) {
                    painter.circle_stroke(
                        to_screen(&v, rect, Pos2::new(a[0], a[1])),
                        5.0,
                        Stroke::new(1.5, Color32::WHITE),
                    );
                }
                painter.circle(
                    at,
                    if hot || dragging { 8.0 } else { 6.5 },
                    CYAN,
                    Stroke::new(1.5, Color32::BLACK),
                );
            } else if cut.as_ref().is_some_and(|c| c.source == "carried") {
                painter.circle(
                    at,
                    if hot { 8.0 } else { 6.0 },
                    Color32::from_black_alpha(170),
                    Stroke::new(2.5, CYAN),
                );
            } else if open {
                // On a suggested line not decided yet: hollow
                painter.circle(
                    at,
                    if hot { 8.0 } else { 6.0 },
                    Color32::from_black_alpha(170),
                    Stroke::new(2.5, SUGGESTED),
                );
            } else {
                // Automatic: a cut point found, or where the line just ends
                painter.circle(
                    at,
                    if hot { 7.0 } else { 5.0 },
                    Color32::WHITE,
                    Stroke::new(1.5, Color32::BLACK),
                );
            }
        }
    }
    // Guide points: cyan diamonds; a hollow one where the line can be
    // grabbed
    for (k, h) in handles.iter().enumerate() {
        let Grip::Guide(i) = h.grip else { continue };
        let drag = e
            .drag
            .filter(|d| d.seedling == h.seedling && d.grip == Grip::Guide(i));
        // A new one is among them from the next frame on
        let at = drag.map_or(h.at, |d| Pos2::new(d.at[0], d.at[1]));
        let r = if drag.is_some() || hovered == Some(k) { 9.5 } else { 8.0 };
        diamond(&painter, to_screen(&v, rect, at), r, true);
    }
    if let Some((i, k)) = pull_here.filter(|_| e.drag.is_none()) {
        let at = lines[i].pts[k];
        diamond(&painter, to_screen(&v, rect, Pos2::new(at[0], at[1])), 7.0, false);
    }
    // A dragged point the analysis would not use: why
    if let Some(d) = e.drag {
        let fc = cuts.seedlings.get(d.seedling).and_then(|s| s.frames.get(e.frame)?.as_ref());
        if fc.is_some_and(|fc| !belongs(e, d.number, fc, d.at)) {
            let text = format!("This is another seedling's line, not that of seedling {}", d.number);
            let font = egui::FontId::proportional(15.0);
            let galley = painter.layout_no_wrap(text, font, YELLOW);
            let at = rect.center_top() + Vec2::new(-galley.size().x / 2.0, 14.0);
            let frame = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(8.0, 5.0));
            painter.rect_filled(frame, 4.0, Color32::from_black_alpha(200));
            painter.galley(at, galley, YELLOW);
        }
    }
    // While dragging a cut point: the photo around it magnified, beside
    // the pointer, with a crosshair on the point
    if let (Some(d), Some(p)) = (e.drag, resp.interact_pointer_pos()) {
        let line = cuts
            .seedlings
            .get(d.seedling)
            .and_then(|s| s.frames.get(e.frame)?.as_ref())
            .map(|fc| current(e, d.number, fc).0)
            .unwrap_or_default();
        magnifier(
            &painter,
            rect,
            tex_id,
            img,
            &v,
            p,
            Pos2::new(d.at[0], d.at[1]),
            &line,
        );
    }
    // Where the shown part is on the whole photo, when it is not all shown
    minimap(&painter, rect, tex_id, img, &v);
    if e.drag.is_some() || (space && resp.dragged()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if hovered.is_some() || pull_here.is_some() || (space && resp.hovered()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    // A suggested line's box: what it is, and the choices. For the line the
    // pointer is near [kept open while the pointer is on the way to the box
    // or in it], else for the selected seedling's
    let kept = e.hover_suggestion.and_then(|(si, keep)| {
        let p = pointer_at.or_else(|| ui.input(|i| i.pointer.hover_pos()))?;
        suggested
            .iter()
            .find(|g| g.0 == si)
            .filter(|_| keep.contains(p) && e.drag.is_none())
    });
    let pointed = suggested
        .iter()
        .filter(|g| g.5 <= HOVER && e.seedling != Some(g.0))
        .min_by(|a, b| a.5.total_cmp(&b.5));
    let hover = pointed.or(kept).copied();
    let shown = hover.or_else(|| {
        suggested
            .iter()
            .find(|g| e.seedling == Some(g.0))
            .copied()
            .filter(|_| e.drag.is_none())
    });
    e.hover_suggestion = None;
    if let Some((si, number, st, top, line, _)) = shown {
        let (choice, boxed) = suggestion_popup(ui, e, rect, number, st, top);
        if hover.is_some() {
            e.hover_suggestion = Some((si, line.expand(HOVER).union(boxed.expand(8.0))));
        }
        if let Some(c) = choice {
            e.decide(number, c);
        }
    }
    // Last, so that a new photo or seedling is drawn whole in the next frame
    keys(ui, e, rect);
}

/// A seedling's number above its line's top [screen]; the selected
/// seedling's larger, in a dark box with a frame in its colour.
fn number_label(painter: &egui::Painter, top: Pos2, text: String, selected: bool, colour: Color32) {
    let at = top + Vec2::new(6.0, -8.0);
    if !selected {
        painter.text(
            at,
            egui::Align2::LEFT_BOTTOM,
            text,
            egui::FontId::proportional(15.0),
            colour,
        );
        return;
    }
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(22.0), colour);
    let pad = Vec2::new(6.0, 2.0);
    let pos = at + Vec2::new(pad.x, -pad.y - galley.size().y);
    let frame = Rect::from_min_size(pos - pad, galley.size() + 2.0 * pad);
    painter.rect(
        frame,
        4.0,
        Color32::from_black_alpha(190),
        Stroke::new(2.0, colour),
        egui::StrokeKind::Outside,
    );
    painter.galley(pos, galley, colour);
}

/// A guide point [screen]: filled, or hollow where one could be pulled
/// out.
fn diamond(painter: &egui::Painter, at: Pos2, r: f32, filled: bool) {
    let corners = [(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)]
        .map(|(x, y)| at + Vec2::new(x, y))
        .to_vec();
    painter.add(if filled {
        egui::Shape::convex_polygon(corners, CYAN, Stroke::new(1.5, Color32::BLACK))
    } else {
        let dark = Color32::from_black_alpha(120);
        egui::Shape::convex_polygon(corners, dark, Stroke::new(2.0, CYAN))
    });
}

/// How near [screen points] the pointer must come to a suggested line to
/// show its box.
const HOVER: f32 = 20.0;

/// Distance from `p` to the segment `a`-`b`.
fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 {
        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * t)
}

/// The box beside a suggested line [`top`: its apex on the screen]: what
/// it is and what can be done with it. Returns a decision clicked [None
/// inside: take back the decision] and where the box is.
fn suggestion_popup(
    ui: &egui::Ui,
    e: &Experiment,
    rect: Rect,
    number: usize,
    st: Suggestion,
    top: Pos2,
) -> (Option<Option<Decision>>, Rect) {
    const W: f32 = 330.0;
    let hour = hypophocus::plot::label(e.hours());
    let anchor = top + Vec2::new(40.0, -10.0);
    let pos = Pos2::new(
        anchor.x.min(rect.right() - W - 30.0).max(rect.left() + 10.0),
        anchor.y.min(rect.bottom() - 190.0).max(rect.top() + 10.0),
    );
    let mut choice = None;
    let shown = egui::Area::new(egui::Id::NULL.with("suggestion popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            crate::look::always_dark(ui);
            egui::Frame::popup(ui.style())
                .stroke(Stroke::new(1.5, SUGGESTED))
                .show(ui, |ui| {
                    ui.set_width(W);
                    ui.label(
                        egui::RichText::new(format!(
                            "Suggested line - seedling {number}, hour {hour}"
                        ))
                        .strong()
                        .color(Color32::WHITE),
                    );
                    let no_point =
                        format!("no data point for seedling {number} at hour {hour} in the analysis.");
                    match st {
                        Suggestion::Open => {
                            ui.small(
                                "Not detected in this photo: its line from a neighbouring photo, moved to where it fits best. Not counted yet.",
                            );
                            ui.horizontal(|ui| {
                                let accept = egui::Button::new(
                                    egui::RichText::new("Accept").color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(0, 105, 160));
                                if ui.add(accept).clicked() {
                                    choice = Some(Some(Decision::Accept));
                                }
                                if ui.button("Ignore").clicked() {
                                    choice = Some(Some(Decision::Ignore));
                                }
                            });
                            ui.small("Line almost right? Drag a dot, or the line itself, to fix it.");
                            ui.small(format!("Seedling not in this photo? Ignore: {no_point}"));
                        }
                        Suggestion::Accepted => {
                            ui.small("Accepted: counted in the analysis.");
                            if ui.button("Undo").clicked() {
                                choice = Some(None);
                            }
                        }
                        Suggestion::Fixed => {
                            ui.small(
                                "Corrected by you: counted in the analysis. Right-click a cyan dot or diamond to undo its correction.",
                            );
                        }
                        // never shown [no box for a seedling left out]
                        Suggestion::LeftOut => {}
                        Suggestion::Ignored => {
                            ui.small(format!("Ignored: {no_point}"));
                            if ui.button("Use it again").clicked() {
                                choice = Some(None);
                            }
                        }
                    }
                });
        });
    (choice, shown.response.rect)
}

/// Size of the magnifier [screen points] and how far from the pointer.
const LOUPE: f32 = 200.0;
const LOUPE_GAP: f32 = 30.0;

/// The photo around `at` [photo pixels] magnified, in a square beside the
/// pointer `p` [on the side with room], with a crosshair on `at` and the
/// seedling's midline `line`.
#[allow(clippy::too_many_arguments)]
fn magnifier(
    painter: &egui::Painter,
    rect: Rect,
    tex: egui::TextureId,
    img: Vec2,
    v: &View,
    p: Pos2,
    at: Pos2,
    line: &[[f32; 2]],
) {
    // Up and right of the pointer; flipped where there is no room
    let mut min = Pos2::new(p.x + LOUPE_GAP, p.y - LOUPE_GAP - LOUPE);
    if min.x + LOUPE > rect.right() {
        min.x = p.x - LOUPE_GAP - LOUPE;
    }
    if min.y < rect.top() {
        min.y = p.y + LOUPE_GAP;
    }
    let loupe = Rect::from_min_size(min, Vec2::splat(LOUPE));
    // Screen points per photo pixel: 2.5 x the view, at least 2, at most 8
    let zoom = (v.zoom * 2.5).clamp(2.0, 8.0);
    let half = LOUPE / 2.0 / zoom;
    let uv = Rect::from_min_max(
        Pos2::new((at.x - half) / img.x, (at.y - half) / img.y),
        Pos2::new((at.x + half) / img.x, (at.y + half) / img.y),
    );
    painter.rect_filled(loupe.expand(3.0), 4.0, Color32::from_gray(20));
    let inner = painter.with_clip_rect(loupe.intersect(painter.clip_rect()));
    inner.rect_filled(loupe, 0.0, Color32::BLACK);
    inner.image(tex, loupe, uv, Color32::WHITE);
    let to = |q: [f32; 2]| loupe.center() + (Vec2::new(q[0], q[1]) - at.to_vec2()) * zoom;
    if line.len() >= 2 {
        inner.add(egui::Shape::line(
            line.iter().map(|&q| to(q)).collect(),
            Stroke::new(1.0, GREY),
        ));
    }
    // Crosshair, open in the middle so the point stays visible
    let c = loupe.center();
    for (a, b) in [
        (Vec2::new(-LOUPE / 2.0, 0.0), Vec2::new(-6.0, 0.0)),
        (Vec2::new(6.0, 0.0), Vec2::new(LOUPE / 2.0, 0.0)),
        (Vec2::new(0.0, -LOUPE / 2.0), Vec2::new(0.0, -6.0)),
        (Vec2::new(0.0, 6.0), Vec2::new(0.0, LOUPE / 2.0)),
    ] {
        inner.line_segment(
            [c + a, c + b],
            Stroke::new(3.0, Color32::from_black_alpha(160)),
        );
        inner.line_segment([c + a, c + b], Stroke::new(1.0, CYAN));
    }
    inner.circle_stroke(c, 1.5, Stroke::new(1.0, CYAN));
    painter.rect_stroke(
        loupe.expand(3.0),
        4.0,
        Stroke::new(1.5, Color32::from_gray(200)),
        egui::StrokeKind::Outside,
    );
}

/// Largest side of the minimap [screen points].
const MINIMAP: f32 = 200.0;

/// The whole photo small in the bottom right corner, with a frame where
/// the shown part is; only when part of the photo is out of view.
fn minimap(painter: &egui::Painter, rect: Rect, tex: egui::TextureId, img: Vec2, v: &View) {
    let shown = Rect::from_min_max(to_img(v, rect, rect.min), to_img(v, rect, rect.max));
    let whole = Rect::from_min_max(Pos2::ZERO, img.to_pos2());
    if shown.contains_rect(whole) {
        return;
    }
    let s = (MINIMAP / img.x).min(MINIMAP / img.y);
    let size = img * s;
    let map = Rect::from_min_size(rect.max - size - Vec2::splat(12.0), size);
    painter.rect_filled(map.expand(3.0), 3.0, Color32::from_black_alpha(200));
    painter.image(
        tex,
        map,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    let part = shown.intersect(whole);
    let frame = Rect::from_min_max(
        map.min + part.min.to_vec2() * s,
        map.min + part.max.to_vec2() * s,
    );
    painter.rect_stroke(
        frame,
        0.0,
        Stroke::new(1.5, YELLOW),
        egui::StrokeKind::Middle,
    );
    painter.rect_stroke(
        map.expand(3.0),
        3.0,
        Stroke::new(1.0, Color32::from_gray(120)),
        egui::StrokeKind::Outside,
    );
}

/// Left / right: photo [same view]; up / down: seedling [view moves to it].
fn keys(ui: &egui::Ui, e: &mut Experiment, rect: Rect) {
    if ui.ctx().text_edit_focused() || e.drag.is_some() {
        return;
    }
    let (l, r, u, d, next) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowLeft),
            i.key_pressed(egui::Key::ArrowRight),
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::N),
        )
    });
    if l || r || u || d || next {
        ui.ctx().request_repaint();
    }
    if next {
        e.next_suggestion();
        return;
    }
    let n = e.frames.len();
    if l && e.frame > 0 {
        e.frame -= 1;
    }
    if r && e.frame + 1 < n {
        e.frame += 1;
    }
    if !(u || d) {
        return;
    }
    let Some(cuts) = &e.cuts else { return };
    let m = cuts.seedlings.len();
    if m == 0 {
        return;
    }
    let next = match e.seedling {
        None => 0,
        Some(i) if d => (i + 1) % m,
        Some(i) => (i + m - 1) % m,
    };
    e.seedling = Some(next);
    // Centre on it: in this photo, or the nearest photo it was found in
    let s = &cuts.seedlings[next];
    let found = (0..n).filter(|&f| s.frames.get(f).is_some_and(|x| x.is_some()));
    if let Some(f) = found.min_by_key(|&f| f.abs_diff(e.frame)) {
        centre(e, next, f, rect);
    }
}

/// Centre the view on the line of seedling `si` [index into the cuts] in
/// photo `f`: the whole line when it fits, else its top [base to apex: the
/// apex is the last point] a quarter down from the top.
fn centre(e: &mut Experiment, si: usize, f: usize, rect: Rect) {
    let Some(pts) = e
        .cuts
        .as_ref()
        .and_then(|c| c.seedlings.get(si)?.frames.get(f)?.as_ref())
        .map(|fc| fc.uncut.clone())
    else {
        return;
    };
    if let (Some(v), false) = (&mut e.view, pts.is_empty()) {
        let b = Rect::from_points(
            &pts.iter()
                .map(|p| Pos2::new(p[0], p[1]))
                .collect::<Vec<_>>(),
        );
        let seen = rect.size() / v.zoom;
        v.center = if b.width() <= seen.x * 0.9 && b.height() <= seen.y * 0.9 {
            b.center()
        } else {
            let top = pts[pts.len() - 1];
            Pos2::new(top[0], top[1] + seen.y * 0.25)
        };
    }
}

/// Show seedling `si` [index into the cuts] in photo `f`, centred, close
/// enough to see its line [e.g. a suggested line from the list].
pub fn show_line(e: &mut Experiment, si: usize, f: usize) {
    e.seedling = Some(si);
    e.frame = f;
    e.settings_screen = None;
    if let Some(v) = &mut e.view {
        v.zoom = v.zoom.max(1.0);
    }
    if let Some(rect) = e.last_canvas {
        centre(e, si, f, rect);
    }
}

pub fn to_screen(v: &View, rect: Rect, p: Pos2) -> Pos2 {
    rect.center() + (p - v.center) * v.zoom
}

pub fn to_img(v: &View, rect: Rect, s: Pos2) -> Pos2 {
    v.center + (s - rect.center()) / v.zoom
}
