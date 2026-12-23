//! The example pictures of the settings screen, in the style of the app
//! icon: a pale seedling on violet, its midline red, white and cyan cut
//! points, small charts. Each is drawn for a value of its setting, so
//! lower, default and higher come from the same drawing. They exaggerate:
//! the point is what changes, not by how much.

use crate::settings::Val;
use egui::epaint::{EllipseShape, Mesh};
use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind};
use hypophocus::plot::{diverging, jet};

/// Size of a picture in its own units; scaled to the room there is.
pub const SIZE: egui::Vec2 = egui::vec2(250.0, 170.0);

const PALE: Color32 = Color32::from_rgb(238, 240, 255);
/// Middle of the background, which faint things are mixed with
const BACK: Color32 = Color32::from_rgb(60, 60, 115);
const RED: Color32 = Color32::from_rgb(235, 40, 40);
const CYAN: Color32 = Color32::from_rgb(0, 220, 255);
const BLUE: Color32 = Color32::from_rgb(110, 180, 255);
const YELLOW: Color32 = Color32::from_rgb(255, 230, 0);
const WHITE: Color32 = Color32::WHITE;

type P = (f32, f32);

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// Pale at brightness `b` [1: a clear stem, 0: not seen].
fn pale(b: f32) -> Color32 {
    mix(BACK, PALE, b)
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The same "random" numbers every time, -1 to 1.
fn noise(i: usize) -> f32 {
    let x = (i as f32 * 12.9898 + 4.1).sin() * 43758.547;
    (x - x.floor()) * 2.0 - 1.0
}

/// A picture being drawn.
pub struct Pic {
    painter: egui::Painter,
    rect: Rect,
    /// Screen points per picture unit
    k: f32,
    /// Left and right swapped
    mirrored: bool,
}

/// A seedling: where its base is, how high it is, how far its top leans
/// over, how thick and how bright.
#[derive(Clone, Copy)]
struct Stem {
    x: f32,
    y: f32,
    h: f32,
    lean: f32,
    w: f32,
    b: f32,
}

impl Stem {
    fn at(x: f32) -> Stem {
        Stem { x, y: 128.0, h: 82.0, lean: 17.0, w: 12.0, b: 1.0 }
    }
    /// A small one, for pictures with several photos.
    fn small(x: f32) -> Stem {
        Stem { x, y: 112.0, h: 58.0, lean: 12.0, w: 8.0, b: 1.0 }
    }
    /// The point at `t` [0: base, 1: apex].
    fn p(&self, t: f32) -> P {
        let (a, b, c) = (
            (self.x, self.y),
            (self.x - self.lean * 0.4, self.y - self.h * 0.6),
            (self.x + self.lean, self.y - self.h),
        );
        let u = 1.0 - t;
        (
            u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0,
            u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1,
        )
    }
    fn line(&self, t0: f32, t1: f32) -> Vec<P> {
        (0..=24).map(|i| self.p(t0 + (t1 - t0) * i as f32 / 24.0)).collect()
    }
    /// The root, from the base down.
    fn root(&self) -> Vec<P> {
        let k = self.w / 12.0;
        (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                (self.x + 2.0 * k * (t * 6.0).sin(), self.y + 30.0 * k * t)
            })
            .collect()
    }
}

impl Pic {
    /// The background; with a blue frame when it is the picture closest to
    /// the value set.
    pub fn new(painter: &egui::Painter, rect: Rect, framed: bool) -> Pic {
        let k = rect.width() / SIZE.x;
        let r = 20.0 * k;
        // Rounded rectangle, coloured corner to corner as the icon
        let (ca, cb) = (Color32::from_rgb(90, 90, 168), Color32::from_rgb(29, 29, 69));
        let colour = |p: Pos2| {
            let t = 0.5 * ((p.x - rect.min.x) / rect.width() + (p.y - rect.min.y) / rect.height());
            mix(ca, cb, t)
        };
        let corners = [
            (egui::pos2(rect.max.x - r, rect.min.y + r), -90.0f32),
            (egui::pos2(rect.max.x - r, rect.max.y - r), 0.0),
            (egui::pos2(rect.min.x + r, rect.max.y - r), 90.0),
            (egui::pos2(rect.min.x + r, rect.min.y + r), 180.0),
        ];
        let mut m = Mesh::default();
        m.colored_vertex(rect.center(), colour(rect.center()));
        for (c, a0) in corners {
            for i in 0..=12 {
                let a = (a0 + 90.0 * i as f32 / 12.0).to_radians();
                let p = c + r * egui::vec2(a.cos(), a.sin());
                m.colored_vertex(p, colour(p));
            }
        }
        let n = m.vertices.len() as u32;
        for i in 1..n {
            m.add_triangle(0, i, if i + 1 < n { i + 1 } else { 1 });
        }
        painter.add(Shape::mesh(m));
        let frame = if framed {
            Stroke::new(3.0, crate::app::HINT)
        } else {
            // Smooths the edge of the mesh
            Stroke::new(1.0, mix(ca, cb, 0.5))
        };
        painter.rect_stroke(rect, r, frame, StrokeKind::Middle);
        // Nothing sticks out
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
        Pic { painter, rect, k, mirrored: false }
    }

    /// The same picture with left and right swapped, for what is drawn next.
    fn mirror(&self) -> Pic {
        Pic { painter: self.painter.clone(), mirrored: !self.mirrored, ..*self }
    }

    fn at(&self, p: P) -> Pos2 {
        let p = if self.mirrored { (SIZE.x - p.0, p.1) } else { p };
        self.rect.min + self.k * egui::vec2(p.0, p.1)
    }

    fn line(&self, pts: &[P], w: f32, c: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|p| self.at(*p)).collect();
        self.painter.add(Shape::line(v, Stroke::new(w * self.k, c)));
    }

    /// A line with round ends.
    fn round(&self, pts: &[P], w: f32, c: Color32) {
        self.line(pts, w, c);
        for p in [pts.first(), pts.last()].into_iter().flatten() {
            self.painter.circle_filled(self.at(*p), 0.5 * w * self.k, c);
        }
    }

    fn dashed(&self, pts: &[P], w: f32, c: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|p| self.at(*p)).collect();
        let k = self.k;
        self.painter
            .extend(Shape::dashed_line(&v, Stroke::new(w * k, c), 5.0 * k, 4.0 * k));
    }

    fn text(&self, p: P, align: Align2, s: &str, size: f32, c: Color32) {
        self.painter
            .text(self.at(p), align, s, FontId::proportional(size * self.k), c);
    }

    fn fill(&self, a: P, b: P, c: Color32) {
        self.painter
            .rect_filled(Rect::from_two_pos(self.at(a), self.at(b)), 0.0, c);
    }

    fn frame(&self, a: P, b: P, w: f32, c: Color32) {
        self.painter.rect_stroke(
            Rect::from_two_pos(self.at(a), self.at(b)),
            4.0 * self.k,
            Stroke::new(w * self.k, c),
            StrokeKind::Middle,
        );
    }

    /// A cut point.
    fn dot(&self, p: P, c: Color32) {
        self.painter
            .circle(self.at(p), 5.0 * self.k, c, Stroke::new(2.0 * self.k, Color32::BLACK));
    }

    /// The two cotyledons on an apex.
    fn leaves(&self, p: P, turn: f32, size: f32, b: f32) {
        for (a, rx, ry, bb) in [(22.0f32, 6.0, 13.0, 0.85), (-18.0, 7.0, 14.0, 1.0)] {
            let a = (a + turn).to_radians();
            let d = ry * size;
            let c = (p.0 + d * a.sin(), p.1 - d * a.cos());
            let r = self.k * size * egui::vec2(rx, ry);
            let turn = if self.mirrored { -a } else { a };
            self.painter
                .add(EllipseShape::filled(self.at(c), r, pale(b * bb)).with_angle(turn));
        }
    }

    /// A seedling: root, stem and cotyledons.
    fn stem(&self, s: &Stem) {
        self.round(&s.root(), s.w / 3.0, pale(0.5 * s.b));
        self.leaves(s.p(1.0), -40.0, s.w / 12.0, s.b);
        self.round(&s.line(0.0, 1.0), s.w, pale(s.b));
    }

    /// Its midline between two cut points.
    fn midline(&self, s: &Stem) {
        self.line(&s.line(0.0, 1.0), 3.0, RED);
        self.dot(s.p(0.0), WHITE);
        self.dot(s.p(1.0), WHITE);
    }

    /// A chart's axes from its corner [bottom left] to the right and up.
    fn axes(&self, o: P, right: f32, top: f32) {
        self.line(&[(o.0, top), o, (right, o.1)], 2.0, pale(0.85));
    }

    /// A check mark, or a cross.
    fn mark(&self, p: P, ok: bool) {
        let (x, y) = p;
        if ok {
            self.line(&[(x - 6.0, y), (x - 1.0, y + 5.0), (x + 7.0, y - 6.0)], 3.0, CYAN);
        } else {
            let c = pale(0.6);
            self.line(&[(x - 5.0, y - 5.0), (x + 5.0, y + 5.0)], 3.0, c);
            self.line(&[(x - 5.0, y + 5.0), (x + 5.0, y - 5.0)], 3.0, c);
        }
    }

    /// A map of `nx` x `ny` colours.
    fn map(&self, a: P, b: P, nx: usize, ny: usize, c: impl Fn(usize, usize) -> Color32) {
        let (w, h) = ((b.0 - a.0) / nx as f32, (b.1 - a.1) / ny as f32);
        let mut m = Mesh::default();
        for i in 0..nx {
            for j in 0..ny {
                let p = (a.0 + i as f32 * w, a.1 + j as f32 * h);
                let q = (p.0 + w, p.1 + h);
                m.add_colored_rect(Rect::from_min_max(self.at(p), self.at(q)), c(i, j));
            }
        }
        self.painter.add(Shape::mesh(m));
    }
}

/// A scratch or stripe, with a line on it when taken for a seedling.
fn stripe(p: &Pic, x: f32, w: f32, b: f32, found: bool) {
    let pts: Vec<P> = (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            (x + 4.0 * (t * 5.0).sin(), 40.0 + 92.0 * t)
        })
        .collect();
    p.round(&pts, w, pale(b));
    if found {
        p.line(&pts, 3.0, RED);
        p.dot(pts[0], WHITE);
        p.dot(pts[20], WHITE);
    }
}

pub fn contrast(p: &Pic, v: &Val) {
    let v = v.num();
    for (x, b) in [(45.0, 1.0), (118.0, 0.6)] {
        let s = Stem { b, ..Stem::at(x) };
        p.stem(&s);
        if b as f64 >= v {
            p.midline(&s);
        }
    }
    stripe(p, 200.0, 7.0, 0.3, 0.3 >= v);
}

pub fn ridge(p: &Pic, v: &Val) {
    let v = v.num();
    let s = Stem::at(45.0);
    p.stem(&s);
    p.midline(&s);
    let s = Stem { b: 0.45, w: 10.0, ..Stem::at(105.0) };
    p.stem(&s);
    if v < 98.0 {
        p.midline(&s);
    }
    for x in [165.0, 188.0, 211.0] {
        stripe(p, x, 4.0, 0.22, v < 95.0);
    }
}

pub fn ridge_low(p: &Pic, v: &Val) {
    let v = v.num();
    let s = Stem { x: 112.0, y: 125.0, h: 92.0, lean: 20.0, w: 14.0, b: 1.0 };
    // A scratch that touches the stem
    let scratch = [(114.0, 96.0), (138.0, 88.0), (165.0, 92.0), (196.0, 82.0)];
    p.round(&scratch, 5.0, pale(0.25));
    p.stem(&s);
    // Its faint spot
    p.line(&s.line(0.34, 0.5), 14.5, pale(0.4));
    if v < 88.0 {
        p.midline(&s);
        p.line(&scratch, 3.0, RED);
    } else if v < 95.0 {
        p.midline(&s);
    } else {
        p.line(&s.line(0.52, 1.0), 3.0, RED);
        p.dot(s.p(0.52), WHITE);
        p.dot(s.p(1.0), WHITE);
    }
}

pub fn max_width(p: &Pic, v: &Val) {
    let v = v.num();
    // Width, times the median width
    for (x, w, b, rel) in [(40.0, 11.0, 1.0, 1.0), (105.0, 15.0, 1.0, 1.4)] {
        let s = Stem { w, b, ..Stem::at(x) };
        p.stem(&s);
        if rel <= v {
            p.midline(&s);
        }
    }
    // A blurred ghost: soft edges
    let s = Stem::at(185.0);
    for (w, b) in [(36.0, 0.1), (28.0, 0.2), (20.0, 0.3)] {
        p.round(&s.line(0.0, 1.0), w, pale(b));
    }
    if 2.5 <= v {
        p.midline(&s);
    }
}

pub fn border(p: &Pic, v: &Val) {
    let v = v.num() as f32;
    let (a, b) = ((22.0, 14.0), (228.0, 156.0));
    p.fill(a, b, mix(BACK, Color32::BLACK, 0.35));
    // The part ignored
    let m = if v <= 0.0 { 0.0 } else { 8.0 + 260.0 * (v - 0.03) };
    if m > 0.0 {
        let c = Color32::from_rgba_unmultiplied(255, 170, 60, 70);
        p.fill(a, (a.0 + m, b.1), c);
        p.fill((b.0 - m, a.1), b, c);
        p.fill((a.0 + m, a.1), (b.0 - m, a.1 + m), c);
        p.fill((a.0 + m, b.1 - m), (b.0 - m, b.1), c);
    }
    // The bright rim of the plate
    let rim = [(26.0, 20.0), (26.0, 150.0)];
    p.line(&rim, 4.0, pale(0.7));
    if m < 4.0 {
        p.line(&rim, 3.0, RED);
        p.dot((26.0, 24.0), WHITE);
        p.dot((26.0, 146.0), WHITE);
    }
    for x in [50.0, 135.0] {
        let s = Stem { y: 118.0, h: 66.0, lean: 12.0, w: 9.0, ..Stem::at(x) };
        p.stem(&s);
        if x > a.0 + m {
            p.midline(&s);
        }
    }
}

pub fn min_length(p: &Pic, v: &Val) {
    let v = v.num();
    for (x, h, mm) in [(50.0, 86.0, 10.0), (125.0, 44.0, 5.0)] {
        let s = Stem { h, lean: 14.0, ..Stem::at(x) };
        p.stem(&s);
        if mm >= v {
            p.midline(&s);
        }
    }
    // A bit of dirt
    let dirt = [(194.0, 128.0), (201.0, 103.0)];
    p.round(&dirt, 9.0, pale(0.7));
    if 1.0 >= v {
        p.line(&dirt, 3.0, RED);
        p.dot(dirt[0], WHITE);
        p.dot(dirt[1], WHITE);
    }
}

/// One larger seedling in the middle.
fn one() -> Stem {
    Stem { x: 113.0, y: 122.0, h: 78.0, lean: 20.0, w: 15.0, b: 1.0 }
}

/// Its seed coat.
fn seed_coat(p: &Pic, s: &Stem) {
    p.painter.add(
        EllipseShape::filled(
            p.at((s.x + 13.0, s.y + 2.0)),
            p.k * egui::vec2(8.0, 10.0),
            pale(0.45),
        )
        .with_angle(0.4),
    );
}

pub fn cut_root(p: &Pic, v: &Val) {
    let s = one();
    seed_coat(p, &s);
    p.stem(&s);
    if v.yes() {
        p.midline(&s);
    } else {
        // On along the root
        let r = s.root();
        p.line(&s.line(0.0, 1.0), 3.0, RED);
        p.line(&r, 3.0, RED);
        p.dot(r[r.len() - 1], WHITE);
        p.dot(s.p(1.0), WHITE);
    }
}

pub fn cut_cotyledons(p: &Pic, v: &Val) {
    let s = one();
    seed_coat(p, &s);
    p.stem(&s);
    p.line(&s.line(0.0, 1.0), 3.0, RED);
    p.dot(s.p(0.0), WHITE);
    if v.yes() {
        p.dot(s.p(1.0), WHITE);
    } else {
        let a = s.p(1.0);
        let tip = (a.0 - 25.0, a.1 - 16.0);
        p.line(&[a, tip], 3.0, RED);
        p.dot(tip, WHITE);
    }
}

/// Three photos side by side.
fn photos(p: &Pic, names: [&str; 3]) -> [f32; 3] {
    let x = [47.0, 125.0, 203.0];
    for (x, n) in x.iter().zip(names) {
        let (a, b) = ((x - 35.0, 22.0), (x + 35.0, 134.0));
        p.fill(a, b, mix(BACK, Color32::BLACK, 0.35));
        p.frame(a, b, 1.5, pale(0.5));
        p.text((*x, 149.0), Align2::CENTER_CENTER, n, 12.0, pale(0.8));
    }
    x
}

pub fn carry(p: &Pic, v: &Val) {
    let xs = photos(p, ["hour 21", "hour 22", "hour 23"]);
    for (i, x) in xs.iter().enumerate() {
        let s = Stem::small(x - 4.0);
        p.stem(&s);
        // The automatic point is too low; the user put it right in the
        // last photo
        let right = i == 2 || v.yes();
        p.line(&s.line(0.0, if right { 1.0 } else { 0.62 }), 3.0, RED);
        p.dot(s.p(0.0), WHITE);
        if i == 2 {
            p.dot(s.p(1.0), CYAN);
        } else if right {
            // As on the photo: a ring, open inside
            let dark = Color32::from_black_alpha(120);
            p.painter
                .circle(p.at(s.p(1.0)), 5.0 * p.k, dark, Stroke::new(2.5 * p.k, CYAN));
        } else {
            p.dot(s.p(0.62), WHITE);
        }
    }
}

/// A stem whose top bends over and is faint: the points, and where the
/// faint part starts.
fn hook() -> (Vec<P>, usize) {
    let mut v: Vec<P> = (0..=16).map(|i| (100.0, 136.0 - 4.5 * i as f32)).collect();
    let faint = v.len() + 3;
    for i in 1..=20 {
        let a = std::f32::consts::PI * (1.0 - i as f32 / 20.0);
        v.push((126.0 + 26.0 * a.cos(), 64.0 - 28.0 * a.sin()));
    }
    (v, faint)
}

fn draw_hook(p: &Pic, len: usize, into_leaves: bool) {
    let (h, faint) = hook();
    let e = h[h.len() - 1];
    p.round(&[(100.0, 136.0), (99.0, 148.0), (102.0, 158.0)], 4.0, pale(0.5));
    p.leaves(e, 172.0, 1.0, 0.5);
    p.round(&h[faint - 1..], 11.0, pale(0.45));
    p.round(&h[..faint], 12.0, pale(1.0));
    let n = len.min(h.len());
    p.line(&h[..n], 3.0, RED);
    p.dot(h[0], WHITE);
    let mut end = h[n - 1];
    if into_leaves {
        end = (e.0 + 6.0, e.1 + 24.0);
        p.line(&[e, end], 3.0, RED);
    }
    p.dot(end, WHITE);
}

pub fn extend_apex(p: &Pic, v: &Val) {
    let (h, faint) = hook();
    draw_hook(p, if v.yes() { h.len() } else { faint }, false);
}

pub fn extend_threshold(p: &Pic, v: &Val) {
    let v = v.num();
    let (h, faint) = hook();
    if v < 0.45 {
        draw_hook(p, h.len(), true);
    } else if v < 1.3 {
        draw_hook(p, h.len(), false);
    } else {
        draw_hook(p, faint + 5, false);
    }
}

pub fn max_shift(p: &Pic, v: &Val) {
    let v = v.num() as f32;
    let old = |x: f32| Stem { y: 134.0, h: 78.0, ..Stem::at(x) };
    // How far the line of the hour before may have moved
    let reach = if v < 10.0 { 7.0 } else if v < 40.0 { 27.0 } else { 105.0 };
    let o = old(75.0);
    let mid = |t: f32| o.p(t).0;
    let band: Vec<Pos2> = (0..=12)
        .map(|i| i as f32 / 12.0)
        .map(|t| p.at(((mid(t) - reach).max(12.0), o.p(t).1)))
        .chain((0..=12).rev().map(|i| i as f32 / 12.0).map(|t| {
            p.at(((mid(t) + reach).min(238.0), o.p(t).1))
        }))
        .collect();
    let c = Color32::from_rgba_unmultiplied(0, 200, 240, 45);
    let mut m = Mesh::default();
    for q in &band {
        m.colored_vertex(*q, c);
    }
    let n = band.len() as u32;
    for i in 0..n / 2 - 1 {
        m.add_triangle(i, i + 1, n - 1 - i);
        m.add_triangle(i + 1, n - 2 - i, n - 1 - i);
    }
    p.painter.add(Shape::mesh(m));
    for x in [93.0, 178.0] {
        p.stem(&Stem { w: 10.0, ..old(x) });
        p.midline(&old(x));
    }
    for x in [75.0, 160.0] {
        p.dashed(&old(x).line(0.0, 1.0), 2.5, BLUE);
    }
    let (a, b) = if v < 10.0 {
        ("?", "?")
    } else if v < 40.0 {
        ("7", "8")
    } else {
        ("7 or 8?", "7 or 8?")
    };
    p.text((108.0, 22.0), Align2::CENTER_CENTER, a, 16.0, YELLOW);
    p.text((196.0, 22.0), Align2::CENTER_CENTER, b, 16.0, YELLOW);
}

pub fn min_frames(p: &Pic, v: &Val) {
    let v = v.num();
    let rows = [
        [true, true, true, true, true, true, true, true],
        [true, false, true, true, false, true, false, true],
        [false, false, false, true, false, false, false, false],
    ];
    for (r, row) in rows.iter().enumerate() {
        let y = 34.0 + 48.0 * r as f32;
        let found = row.iter().filter(|f| **f).count();
        let kept = found as f64 / row.len() as f64 >= v;
        for (i, f) in row.iter().enumerate() {
            let x = 18.0 + 23.0 * i as f32;
            let (a, b) = ((x, y - 15.0), (x + 19.0, y + 15.0));
            p.fill(a, b, mix(BACK, Color32::BLACK, 0.35));
            p.frame(a, b, 1.0, pale(0.4));
            if *f {
                let s = [(x + 9.0, y + 10.0), (x + 8.0, y), (x + 11.0, y - 10.0)];
                p.round(&s, 5.0, pale(if kept { 1.0 } else { 0.5 }));
                if kept {
                    p.line(&s, 2.0, RED);
                }
            }
        }
        p.mark((222.0, y), kept);
    }
}

pub fn guided(p: &Pic, v: &Val) {
    let xs = photos(p, ["hour 4", "hour 5", "hour 6"]);
    for (i, x) in xs.iter().enumerate() {
        let s = Stem { b: if i == 1 { 0.4 } else { 1.0 }, ..Stem::small(x - 4.0) };
        p.stem(&s);
        if i != 1 || v.yes() {
            p.midline(&s);
        } else {
            p.text((*x, 125.0), Align2::CENTER_CENTER, "not found", 12.0, YELLOW);
        }
    }
}

/// Velocity along the hypocotyl: 0 at the apex, then a plateau.
fn velocity(x: f32) -> f32 {
    1.0 / (1.0 + (-(x - 0.32) * 13.0).exp())
}

/// A chart of `f` with noise: measured in blue, over it the fit.
fn chart(p: &Pic, x0: f32, rough: f32, measured: impl Fn(f32) -> f32, fit: Option<&dyn Fn(f32) -> f32>) {
    let (right, top, y0) = (232.0, 26.0, 142.0);
    p.axes((x0, y0), right, top);
    let at = |x: f32, y: f32| (x0 + 8.0 + x * (right - x0 - 14.0), y0 - 8.0 - y * (y0 - top - 22.0));
    let pts: Vec<P> = (0..=30)
        .map(|i| {
            let x = i as f32 / 30.0;
            at(x, measured(x) + rough * noise(i))
        })
        .collect();
    p.line(&pts, 3.0, BLUE);
    if let Some(f) = fit {
        let pts: Vec<P> = (0..=60).map(|i| at(i as f32 / 60.0, f(i as f32 / 60.0))).collect();
        p.line(&pts, 3.5, RED);
    }
}

/// The marks on a stem that growth is measured from.
fn marks(p: &Pic, s: &Stem) {
    for i in 1..9 {
        let q = s.p(i as f32 / 9.0);
        let c = p.at((q.0 + 2.5 * noise(i), q.1));
        p.painter.circle_filled(c, 1.6 * p.k, mix(BACK, Color32::BLACK, 0.3));
    }
}

pub fn regr(p: &Pic, v: &Val) {
    let s = Stem::at(42.0);
    p.stem(&s);
    marks(p, &s);
    if v.yes() {
        chart(p, 104.0, 0.05, velocity, None);
    } else {
        p.axes((104.0, 142.0), 232.0, 26.0);
        p.mark((168.0, 84.0), false);
    }
}

pub fn window(p: &Pic, v: &Val) {
    let v = v.num() as f32;
    let grown = if v < 2.5 { 5.0 } else if v < 8.0 { 15.0 } else { 34.0 };
    // The same seedling, before and after
    let a = Stem { w: 9.0, h: 58.0, lean: 9.0, ..Stem::at(26.0) };
    let b = Stem { h: 58.0 + grown, ..Stem { x: 62.0, ..a } };
    p.stem(&a);
    p.stem(&b);
    let (ya, yb) = (a.p(1.0).1, b.p(1.0).1);
    p.dashed(&[(20.0, ya), (92.0, ya)], 1.5, CYAN);
    p.dashed(&[(52.0, yb), (92.0, yb)], 1.5, CYAN);
    let rough = if v < 2.5 { 0.22 } else if v < 8.0 { 0.05 } else { 0.0 };
    let slow = v >= 8.0;
    chart(p, 110.0, rough, |x| if slow { 0.18 + 0.62 * x } else { velocity(x) }, None);
}

pub fn max_mm(p: &Pic, v: &Val) {
    let v = v.num() as f32;
    // 22 mm of hypocotyl, 5 units each
    let s = Stem { x: 105.0, y: 146.0, h: 110.0, lean: 20.0, w: 13.0, b: 1.0 };
    p.round(&s.line(0.0, 1.0), s.w, pale(0.75));
    p.leaves(s.p(1.0), -40.0, 1.0, 0.75);
    let t = 1.0 - (v / 22.0).min(1.0);
    p.line(&s.line(t, 1.0), 5.0, RED);
    let (y0, y1, x) = (s.p(1.0).1, s.p(t).1, 152.0);
    p.line(&[(x - 6.0, y0), (x, y0), (x, y1), (x - 6.0, y1)], 2.0, CYAN);
    p.text(
        (x + 8.0, 0.5 * (y0 + y1)),
        Align2::LEFT_CENTER,
        &format!("{} mm", hypophocus::plot::label(v as f64)),
        15.0,
        PALE,
    );
}

pub fn fit_velocity(p: &Pic, v: &Val) {
    chart(p, 26.0, 0.09, velocity, v.yes().then_some(&velocity as &dyn Fn(f32) -> f32));
}

fn bend(x: f32) -> f32 {
    1.0 / (1.0 + (-(x - 0.45) * 12.0).exp())
}

pub fn fit_tip_angle(p: &Pic, v: &Val) {
    chart(p, 26.0, 0.08, bend, v.yes().then_some(&bend as &dyn Fn(f32) -> f32));
}

pub fn apex_fraction(p: &Pic, v: &Val) {
    // Measured from below the tip only, where it is fast already
    let real = |x: f32| 0.4 + 0.5 * (1.0 - (-4.0 * x).exp());
    let free = v.num() > 0.5;
    let curve = move |x: f32| {
        if free {
            real(x)
        } else {
            0.05 + 0.82 * (1.0 - (-7.0 * x).exp())
        }
    };
    chart(p, 26.0, 0.04, real, Some(&curve));
}

/// Dashed straight up, and the arc from it to the direction `a` [degrees,
/// + to the right].
fn arc(p: &Pic, o: P, a: f32, r: f32) {
    p.dashed(&[o, (o.0, o.1 - r - 14.0)], 2.0, PALE);
    let at = |d: f32, r: f32| (o.0 + r * d.to_radians().sin(), o.1 - r * d.to_radians().cos());
    p.line(&[o, at(a, r + 14.0)], 2.5, CYAN);
    let pts: Vec<P> = (0..=12).map(|i| at(a * i as f32 / 12.0, r)).collect();
    p.line(&pts, 2.5, CYAN);
}

pub fn tip_angle(p: &Pic, v: &Val) {
    let s = Stem { x: 100.0, y: 130.0, h: 70.0, lean: 38.0, w: 12.0, b: 1.0 };
    // To the left, the default positive side
    let p = &p.mirror();
    p.stem(&s);
    p.midline(&s);
    if v.yes() {
        arc(p, s.p(0.82), 38.0, 48.0);
        p.text((166.0, 20.0), Align2::RIGHT_CENTER, "38 deg", 15.0, PALE);
    }
}

/// A line in the colours of the curvature: straight below, turning most in
/// the upper part.
fn curved(p: &Pic, s: &Stem, width: f32) {
    for i in 0..24 {
        let t = i as f32 / 24.0;
        let c = 0.5 + 0.5 * (-((t - 0.68) / 0.2).powi(2)).exp();
        p.line(&s.line(t, t + 1.4 / 24.0), width, rgb(diverging(c as f64)));
    }
}

pub fn curvature(p: &Pic, v: &Val) {
    let s = Stem { x: 140.0, y: 122.0, h: 72.0, lean: 36.0, w: 15.0, b: 1.0 };
    // To the left, the default positive side: red
    let plant = &p.mirror();
    plant.stem(&s);
    if v.yes() {
        curved(plant, &s, 10.0);
        p.map((200.0, 32.0), (212.0, 138.0), 1, 40, |_, j| {
            rgb(diverging(1.0 - j as f64 / 39.0))
        });
        p.text((206.0, 21.0), Align2::CENTER_CENTER, "+", 15.0, PALE);
        p.text((206.0, 148.0), Align2::CENTER_CENTER, "-", 15.0, PALE);
    } else {
        plant.midline(&s);
    }
}

/// The top of a stem, enlarged [30 units per mm]: points one unit apart
/// from the apex down.
fn top_of_stem() -> Vec<P> {
    let mut v = vec![(172.0f32, 52.0f32)];
    for i in 0..190 {
        // Direction down the stem: bent over at the hook, then upright
        let s = i as f32;
        let a = (18.0 + 100.0 * (-s / 22.0).exp()).to_radians();
        let q = v[v.len() - 1];
        v.push((q.0 - a.sin(), q.1 + a.cos()));
    }
    v
}

fn straight_part(p: &Pic, skip: f32, length: f32) {
    let v: Vec<P> = top_of_stem().into_iter().filter(|q| q.1 < 150.0).collect();
    p.leaves(v[0], 70.0, 1.3, 0.8);
    p.round(&v, 24.0, pale(0.9));
    p.line(&v, 3.0, RED);
    let i = ((skip * 30.0) as usize).min(v.len() - 4);
    let j = (i + (length * 30.0).round().max(3.0) as usize).min(v.len() - 1);
    p.line(&v[i..=j], 12.0, Color32::from_rgb(0, 150, 190));
    // The direction measured there
    let (a, b) = (v[i], v[j]);
    let l = (a.0 - b.0).hypot(a.1 - b.1);
    let u = ((a.0 - b.0) / l, (a.1 - b.1) / l);
    let m = (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1));
    let r = 0.5 * l + 34.0;
    let ends = [
        (m.0 - r * u.0, m.1 - r * u.1),
        (m.0 + r * u.0, m.1 + r * u.1),
    ];
    p.line(&ends, 2.5, CYAN);
}

pub fn skip(p: &Pic, v: &Val) {
    straight_part(p, v.num() as f32, 0.5);
}

pub fn length(p: &Pic, v: &Val) {
    straight_part(p, 0.5, v.num() as f32);
}

pub fn positive(p: &Pic, v: &Val) {
    let s = Stem { x: 105.0, y: 130.0, h: 70.0, lean: 36.0, w: 12.0, b: 1.0 };
    // Leaning to the positive side in both
    let (p, beside) = if v.right() {
        (p, Align2::LEFT_CENTER)
    } else {
        (&p.mirror(), Align2::RIGHT_CENTER)
    };
    p.stem(&s);
    p.midline(&s);
    arc(p, s.p(0.82), 38.0, 48.0);
    p.text((32.0, 84.0), Align2::CENTER_CENTER, "-", 34.0, PALE);
    p.text((218.0, 84.0), Align2::CENTER_CENTER, "+", 34.0, PALE);
    p.text((170.0, 20.0), beside, "+38 deg", 15.0, PALE);
}

/// Smoothed over `s` neighbours on each side.
fn smooth(v: &[f32], s: usize) -> Vec<f32> {
    (0..v.len())
        .map(|i| {
            let w = &v[i.saturating_sub(s)..(i + s + 1).min(v.len())];
            w.iter().sum::<f32>() / w.len() as f32
        })
        .collect()
}

pub fn smooth_mm(p: &Pic, v: &Val) {
    let v = v.num();
    let (x0, y0) = (26.0, 142.0);
    p.axes((x0, y0), 232.0, 26.0);
    let raw: Vec<f32> = (0..=66)
        .map(|i| {
            let x = i as f32 / 66.0;
            0.12 + 0.72 * (-((x - 0.35) / 0.1).powi(2)).exp() + 0.12 * noise(i)
        })
        .collect();
    let s = if v < 0.03 {
        raw
    } else if v < 0.3 {
        smooth(&smooth(&raw, 1), 1)
    } else {
        smooth(&smooth(&raw, 9), 9)
    };
    let pts: Vec<P> = s
        .iter()
        .enumerate()
        .map(|(i, y)| (x0 + 6.0 + 3.0 * i as f32, y0 - 10.0 - 100.0 * y))
        .collect();
    p.line(&pts, 3.0, BLUE);
}

/// Curvature [deg / mm] in a map, hours to the right, distance down.
fn bending_map(x: f32, y: f32) -> f32 {
    let t = 1.0 / (1.0 + (-(x - 0.35) * 14.0).exp());
    55.0 * t * (-((y - 0.15 - 0.35 * x) / 0.16).powi(2)).exp()
}

const MAP: (P, P) = ((22.0, 22.0), (228.0, 148.0));

pub fn smooth_frames(p: &Pic, v: &Val) {
    let half = if v.num() > 2.0 { 3 } else { 0 };
    const NX: usize = 24;
    let row = |j: usize| -> Vec<f32> {
        let r: Vec<f32> = (0..NX)
            .map(|i| bending_map(i as f32 / 23.0, j as f32 / 29.0) + 24.0 * noise(i * 31 + j / 3))
            .collect();
        smooth(&r, half)
    };
    let m: Vec<Vec<f32>> = (0..30).map(row).collect();
    p.map(MAP.0, MAP.1, NX, 30, |i, j| {
        rgb(diverging(0.5 + m[j][i] as f64 / 120.0))
    });
}

pub fn points(p: &Pic, v: &Val) {
    let v = v.num();
    let ny = if v < 100.0 { 7 } else if v < 600.0 { 42 } else { 126 };
    p.map(MAP.0, MAP.1, 24, ny, |i, j| {
        let y = (j as f32 + 0.5) / ny as f32;
        rgb(diverging(0.5 + bending_map(i as f32 / 23.0, y) as f64 / 120.0))
    });
}

/// A map with its colour bar, labelled with the range.
fn ranged(p: &Pic, [lo, hi]: [f64; 2], value: impl Fn(f32, f32) -> f64, c: fn(f64) -> [u8; 3]) {
    let t = |v: f64| rgb(c(((v - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0)));
    p.map((18.0, 24.0), (176.0, 146.0), 24, 40, |i, j| {
        t(value(i as f32 / 23.0, j as f32 / 39.0))
    });
    p.map((188.0, 24.0), (200.0, 146.0), 1, 40, |_, j| {
        rgb(c(1.0 - j as f64 / 39.0))
    });
    let l = |v: f64| hypophocus::plot::label(v);
    p.text((204.0, 28.0), Align2::LEFT_CENTER, &l(hi), 13.0, PALE);
    p.text((204.0, 142.0), Align2::LEFT_CENTER, &l(lo), 13.0, PALE);
}

pub fn regr_range(p: &Pic, v: &Val) {
    let value = |x: f32, y: f32| {
        (0.5 * (-((y - 0.2 - 0.1 * x) / 0.16).powi(2)).exp() + 0.05) as f64
    };
    ranged(p, v.range(), value, jet);
}

pub fn curvature_range(p: &Pic, v: &Val) {
    ranged(p, v.range(), |x, y| bending_map(x, y) as f64, diverging);
}

pub fn tip_angle_range(p: &Pic, v: &Val) {
    let [lo, hi] = v.range();
    let auto = lo == 0.0 && hi == 0.0;
    let (lo, hi) = if auto { (0.0, 40.0) } else { (lo, hi) };
    let (x0, y0, top) = (48.0, 144.0, 24.0);
    p.axes((x0, y0), 232.0, top);
    let y = |v: f64| y0 - ((v - lo) / (hi - lo)) as f32 * (y0 - top - 6.0);
    for v in [lo, hi] {
        p.text(
            (x0 - 6.0, y(v)),
            Align2::RIGHT_CENTER,
            &hypophocus::plot::label(v),
            13.0,
            PALE,
        );
    }
    let pts: Vec<P> = (0..=40)
        .map(|i| {
            let x = i as f32 / 40.0;
            (x0 + 6.0 + 170.0 * x, y(4.0 + 32.0 * bend(x) as f64))
        })
        .collect();
    p.line(&pts, 3.0, BLUE);
}

/// One photo of a timelapse.
fn clip(p: &Pic, x: f32, lean: f32) -> Stem {
    let (a, b) = ((x - 33.0, 24.0), (x + 33.0, 130.0));
    p.fill(a, b, mix(BACK, Color32::BLACK, 0.35));
    p.frame(a, b, 1.5, pale(0.5));
    let s = Stem { lean, y: 104.0, ..Stem::small(x - 6.0) };
    p.stem(&s);
    s
}

pub fn timelapse(p: &Pic, v: &Val) {
    if v.yes() {
        for (x, lean) in [(47.0, 2.0), (125.0, 11.0), (203.0, 22.0)] {
            clip(p, x, lean);
        }
        // The time line, and what plays it
        p.line(&[(40.0, 149.0), (230.0, 149.0)], 3.0, pale(0.5));
        let t = [(16.0, 141.0), (30.0, 149.0), (16.0, 157.0)].map(|q| p.at(q));
        p.painter
            .add(Shape::convex_polygon(t.to_vec(), CYAN, Stroke::NONE));
    } else {
        p.frame((92.0, 24.0), (158.0, 130.0), 1.5, pale(0.4));
        p.mark((125.0, 77.0), false);
    }
}

/// One larger picture of a timelapse.
fn clip_large(p: &Pic) -> Stem {
    let (a, b) = ((62.0, 12.0), (188.0, 158.0));
    p.fill(a, b, mix(BACK, Color32::BLACK, 0.35));
    p.frame(a, b, 1.5, pale(0.5));
    let s = Stem { x: 114.0, y: 122.0, h: 58.0, lean: 20.0, w: 12.0, b: 1.0 };
    p.stem(&s);
    s
}

pub fn timelapse_midlines(p: &Pic, v: &Val) {
    let s = clip_large(p);
    if v.yes() {
        p.midline(&s);
    }
}

pub fn timelapse_curvature(p: &Pic, v: &Val) {
    // To the left, the default positive side: red
    let p = &p.mirror();
    let s = clip_large(p);
    if v.yes() {
        curved(p, &s, 7.0);
    }
}

pub fn timelapse_curvature_mm(p: &Pic, v: &Val) {
    let p = &p.mirror();
    let s = clip_large(p);
    // The stem is 0.35 mm wide
    curved(p, &s, s.w * v.num() as f32 / 0.35);
}

pub fn timelapse_labels(p: &Pic, v: &Val) {
    clip_large(p);
    if v.yes() {
        p.text((70.0, 24.0), Align2::LEFT_CENTER, "12  hour 5", 14.0, YELLOW);
    }
}

pub fn previews(p: &Pic, v: &Val) {
    for i in 0..8 {
        let first_or_last = i == 0 || i == 7;
        let (x, y) = (20.0 + 54.0 * (i % 4) as f32, 20.0 + 68.0 * (i / 4) as f32);
        let (a, b) = ((x, y), (x + 46.0, y + 60.0));
        let there = v.yes() || first_or_last;
        p.frame(a, b, 1.5, pale(if there { 0.6 } else { 0.2 }));
        if there {
            p.fill(a, b, mix(BACK, Color32::BLACK, 0.35));
            for dx in [12.0, 23.0, 34.0] {
                let l = [(x + dx, y + 46.0), (x + dx - 1.0, y + 28.0), (x + dx + 3.0, y + 13.0)];
                p.round(&l, 5.0, PALE);
                p.line(&l, 2.0, RED);
            }
        }
    }
}

// The pictures of "How to correct" [see help.rs]: the steps of each
// correction, one picture each.

/// The mouse pointer, its tip at `p`.
fn mouse(p: &Pic, q: P) {
    let v: Vec<Pos2> = [
        (0.0, 0.0),
        (0.0, 19.0),
        (4.6, 15.0),
        (8.0, 22.5),
        (11.4, 21.0),
        (8.1, 13.6),
        (14.0, 13.2),
    ]
    .iter()
    .map(|d| p.at((q.0 + d.0, q.1 + d.1)))
    .collect();
    // Two convex parts [the arrow, its tail], under one outline
    let white = |v: Vec<Pos2>| Shape::convex_polygon(v, WHITE, Stroke::NONE);
    p.painter.add(Shape::closed_line(v.clone(), Stroke::new(3.0 * p.k, Color32::BLACK)));
    p.painter.add(white(vec![v[0], v[1], v[2]]));
    p.painter.add(white(vec![v[0], v[2], v[5], v[6]]));
    p.painter.add(white(vec![v[2], v[3], v[4], v[5]]));
}

/// An arrow from `a` to `b`: what was dragged.
fn dragged(p: &Pic, a: P, b: P) {
    let l = (b.0 - a.0).hypot(b.1 - a.1);
    let u = ((b.0 - a.0) / l, (b.1 - a.1) / l);
    let at = |along: f32, aside: f32| {
        (a.0 + along * u.0 - aside * u.1, a.1 + along * u.1 + aside * u.0)
    };
    p.dashed(&[at(0.0, 0.0), at(l, 0.0)], 2.0, YELLOW);
    p.line(&[at(l - 7.0, 5.0), at(l, 0.0), at(l - 7.0, -5.0)], 2.0, YELLOW);
}

/// A guide point; hollow: where one can be pulled out.
fn diamond(p: &Pic, q: P, filled: bool) {
    let r = if filled { 7.5 } else { 6.5 };
    let v = [(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)]
        .map(|d| p.at((q.0 + d.0, q.1 + d.1)))
        .to_vec();
    p.painter.add(if filled {
        Shape::convex_polygon(v, CYAN, Stroke::new(1.5 * p.k, Color32::BLACK))
    } else {
        Shape::convex_polygon(v, Color32::from_black_alpha(120), Stroke::new(2.0 * p.k, CYAN))
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Button {
    Left,
    Right,
}

/// A mouse with the button to press in cyan.
fn press(p: &Pic, q: P, button: Button) {
    let (w, h) = (22.0, 32.0);
    let r = Rect::from_center_size(p.at(q), p.k * egui::vec2(w, h));
    let low = r.min.y + 0.42 * r.height();
    let half = match button {
        Button::Left => Rect::from_min_max(r.min, egui::pos2(r.center().x, low)),
        Button::Right => Rect::from_min_max(r.center_top(), egui::pos2(r.max.x, low)),
    };
    let round = 10.0 * p.k;
    p.painter.rect_filled(r, round, pale(0.95));
    let c = round.round() as u8;
    let corner = match button {
        Button::Left => egui::CornerRadius { nw: c, ..Default::default() },
        Button::Right => egui::CornerRadius { ne: c, ..Default::default() },
    };
    p.painter.rect_filled(half.shrink(0.5 * p.k), corner, CYAN);
    let black = Stroke::new(1.5 * p.k, Color32::BLACK);
    p.painter
        .line_segment([r.center_top(), egui::pos2(r.center().x, low)], black);
    p.painter
        .line_segment([egui::pos2(r.min.x, low), egui::pos2(r.max.x, low)], black);
    p.painter.rect_stroke(r, round, black, StrokeKind::Middle);
}

/// The seedling of the cut point's pictures, and where its line ends when
/// it runs on into the cotyledons.
const LARGE: Stem = Stem { x: 105.0, y: 132.0, h: 88.0, lean: 24.0, w: 17.0, b: 1.0 };
const TOO_FAR: P = (96.0, 22.0);

/// Its top cut point where `top` says: too far up, or right [below the
/// cotyledons].
fn cut(p: &Pic, top: P, c: Color32) {
    let s = LARGE;
    seed_coat(p, &s);
    p.stem(&s);
    p.line(&s.line(0.0, 1.0), 3.0, RED);
    if top != s.p(1.0) {
        p.line(&[s.p(1.0), top], 3.0, RED);
    }
    p.dot(s.p(0.0), WHITE);
    p.dot(top, c);
}

pub fn cut_wrong(p: &Pic) {
    cut(p, TOO_FAR, WHITE);
    mouse(p, (TOO_FAR.0 + 2.0, TOO_FAR.1 + 3.0));
}

pub fn cut_dragged(p: &Pic) {
    let end = LARGE.p(1.0);
    cut(p, end, CYAN);
    p.painter
        .circle_stroke(p.at(TOO_FAR), 5.0 * p.k, Stroke::new(1.5 * p.k, Color32::BLACK));
    let path = |t: f32| (TOO_FAR.0 + t * (end.0 - TOO_FAR.0), TOO_FAR.1 + t * (end.1 - TOO_FAR.1));
    dragged(p, path(0.2), path(0.78));
    // The magnifier
    let (a, b) = ((168.0, 20.0), (226.0, 78.0));
    let m = (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1));
    p.fill(a, b, BACK);
    p.round(&[(m.0 - 6.0, b.1 - 9.0), m], 18.0, pale(1.0));
    p.line(&[(m.0 - 6.5, b.1 - 1.0), m], 2.0, RED);
    p.line(&[(a.0, m.1), (b.0, m.1)], 1.5, CYAN);
    p.line(&[(m.0, a.1), (m.0, b.1)], 1.5, CYAN);
    p.frame(a, b, 2.0, WHITE);
    mouse(p, (end.0 + 2.0, end.1 + 3.0));
    press(p, (197.0, 112.0), Button::Left);
}

pub fn cut_right(p: &Pic) {
    cut(p, LARGE.p(1.0), CYAN);
}

/// The bent stem of the guide point's pictures from its base up, and the
/// line that cuts across below its bend.
fn bent() -> (Vec<P>, Vec<P>) {
    let mut v: Vec<P> = (0..=14).map(|i| (182.0, 152.0 - 4.0 * i as f32)).collect();
    for i in 1..=16 {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / 16.0;
        v.push((112.0 + 70.0 * a.cos(), 96.0 - 58.0 * a.sin()));
    }
    v.extend((1..=6).map(|i| (112.0 - 5.0 * i as f32, 38.0)));
    let mut l = v[..=14].to_vec();
    l.extend([(150.0, 80.0), (126.0, 58.0), (106.0, 43.0), v[v.len() - 1]]);
    (v, l)
}

/// Where the line is grabbed, and where the point goes.
const GRABBED: P = (138.0, 69.0);
const PULLED: P = (161.5, 55.0);

fn bent_stem(p: &Pic) {
    let (v, _) = bent();
    let e = v[v.len() - 1];
    p.leaves((e.0 - 2.0, e.1), -92.0, 1.0, 0.9);
    // Faint in the bend: why the line missed it
    p.round(&v, 13.0, pale(0.45));
    p.round(&v[..=13], 13.0, pale(1.0));
}

fn wrong_line(p: &Pic) {
    let (v, l) = bent();
    p.line(&l, 3.0, RED);
    p.dot(v[0], WHITE);
    p.dot(v[v.len() - 1], CYAN);
}

fn right_line(p: &Pic) {
    let (v, _) = bent();
    p.line(&v, 3.0, RED);
    p.dot(v[0], WHITE);
    p.dot(v[v.len() - 1], CYAN);
}

/// How many points of the bent stem the line that is too short has.
const FOUND: usize = 8;

/// Only the lowest part of the stem was found: the top dot dragged on to
/// the tip, dashed until the next run.
pub fn short_dragged(p: &Pic) {
    bent_stem(p);
    let (v, _) = bent();
    let (end, tip) = (v[FOUND], v[v.len() - 1]);
    p.line(&v[..=FOUND], 3.0, RED);
    p.dashed(&[end, tip], 1.5, CYAN);
    p.dot(v[0], WHITE);
    p.painter
        .circle_stroke(p.at(end), 5.0 * p.k, Stroke::new(1.5 * p.k, Color32::BLACK));
    p.dot(tip, CYAN);
    mouse(p, (tip.0 + 2.0, tip.1 + 3.0));
    press(p, (222.0, 60.0), Button::Left);
}

/// After the run: along the stem up to the dot.
pub fn short_done(p: &Pic) {
    bent_stem(p);
    right_line(p);
}

/// Took a wrong way: led along the stem by two guide points.
pub fn short_guided(p: &Pic) {
    bent_stem(p);
    let (v, l) = bent();
    p.dashed(&l[14..], 1.5, pale(0.75));
    right_line(p);
    dragged(p, GRABBED, (PULLED.0 - 7.0, PULLED.1 + 4.2));
    diamond(p, v[12], true);
    diamond(p, PULLED, true);
    mouse(p, (PULLED.0 + 2.0, PULLED.1 + 3.0));
    press(p, (222.0, 60.0), Button::Left);
}

pub fn guide_grab(p: &Pic) {
    bent_stem(p);
    wrong_line(p);
    diamond(p, GRABBED, false);
    mouse(p, (GRABBED.0 + 2.0, GRABBED.1 + 3.0));
}

pub fn guide_pull(p: &Pic) {
    bent_stem(p);
    let (_, l) = bent();
    p.dashed(&l[14..], 1.5, pale(0.75));
    right_line(p);
    dragged(p, GRABBED, (PULLED.0 - 7.0, PULLED.1 + 4.2));
    diamond(p, PULLED, true);
    mouse(p, (PULLED.0 + 2.0, PULLED.1 + 3.0));
    press(p, (222.0, 60.0), Button::Left);
}

pub fn guide_done(p: &Pic) {
    bent_stem(p);
    right_line(p);
    diamond(p, PULLED, true);
}

pub fn undo_point(p: &Pic) {
    guide_done(p);
    mouse(p, (PULLED.0 + 2.0, PULLED.1 + 3.0));
    press(p, (222.0, 60.0), Button::Right);
}

pub fn undone(p: &Pic) {
    bent_stem(p);
    wrong_line(p);
}

/// Three photos; the cut corrected in the last one, the others as they
/// were or with the correction carried over.
pub fn carried(p: &Pic, over: bool) {
    carry(p, &Val::Yes(over));
}

/// A faint seedling with a suggested line: open, or decided.
fn suggested(p: &Pic) -> Stem {
    let s = Stem { b: 0.3, ..one() };
    p.stem(&s);
    s
}

const ORANGE: Color32 = crate::viewer::SUGGESTED;

pub fn suggestion_open(p: &Pic) {
    let s = suggested(p);
    p.dashed(&s.line(0.0, 1.0), 3.0, ORANGE);
    p.dot(s.p(0.0), WHITE);
    p.dot(s.p(1.0), WHITE);
    p.text((150.0, 40.0), Align2::LEFT_CENTER, "29 ?", 15.0, ORANGE);
}

pub fn suggestion_accepted(p: &Pic) {
    let s = suggested(p);
    p.midline(&s);
    p.text((150.0, 40.0), Align2::LEFT_CENTER, "29", 15.0, YELLOW);
    p.mark((205.0, 40.0), true);
    press(p, (205.0, 84.0), Button::Left);
}

pub fn suggestion_ignored(p: &Pic) {
    let s = suggested(p);
    p.dashed(&s.line(0.0, 1.0), 1.5, pale(0.6));
    p.text((150.0, 40.0), Align2::LEFT_CENTER, "29", 15.0, pale(0.6));
    p.mark((205.0, 40.0), false);
    press(p, (205.0, 84.0), Button::Left);
}

/// The marks on the photo, for the list of what they mean: each alone, on
/// a piece of the red line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    White,
    Cyan,
    Ring,
    Diamond,
    Dashed,
    NotYet,
}

pub fn mark(painter: &egui::Painter, rect: Rect, m: Mark) {
    painter.rect_filled(rect, 5.0, BACK);
    let c = rect.center();
    let ends = [egui::pos2(rect.min.x + 5.0, c.y), egui::pos2(rect.max.x - 5.0, c.y)];
    let black = Stroke::new(2.0, Color32::BLACK);
    if m == Mark::Dashed {
        painter.extend(Shape::dashed_line(&ends, Stroke::new(3.0, ORANGE), 7.0, 5.0));
        return;
    }
    if m == Mark::NotYet {
        painter.extend(Shape::dashed_line(&ends, Stroke::new(1.5, CYAN), 6.0, 5.0));
        painter.circle(ends[1] - egui::vec2(3.0, 0.0), 5.5, CYAN, black);
        return;
    }
    painter.line_segment(ends, Stroke::new(3.0, RED));
    match m {
        Mark::White => {
            painter.circle(c, 5.5, WHITE, black);
        }
        Mark::Cyan => {
            painter.circle(c, 5.5, CYAN, black);
        }
        Mark::Ring => {
            painter.circle(c, 5.5, Color32::from_black_alpha(120), Stroke::new(2.5, CYAN));
        }
        _ => {
            let v = [(0.0, -7.0), (7.0, 0.0), (0.0, 7.0), (-7.0, 0.0)]
                .map(|(x, y)| c + egui::vec2(x, y))
                .to_vec();
            painter.add(Shape::convex_polygon(v, CYAN, Stroke::new(1.5, Color32::BLACK)));
        }
    }
}
