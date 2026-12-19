//! A colour picker drawn with shapes only [no glyphs]: a square of shades
//! [colourful to the right, bright at the top], a strip of hues and the
//! colour's code [e.g. #0072B2].

use egui::ecolor::{Hsva, HsvaGamma};
use egui::{pos2, vec2, Color32, Id, Mesh, Rect, Sense, Shape, Stroke, Ui};

/// What the picker keeps between frames: the hue stays when the colour
/// is grey, and the code as typed.
#[derive(Clone)]
struct State {
    hsv: HsvaGamma,
    code: String,
    colour: [u8; 3],
}

fn to_rgb(h: HsvaGamma) -> [u8; 3] {
    Hsva::from(h).to_srgb()
}

fn from_rgb(c: [u8; 3]) -> HsvaGamma {
    HsvaGamma::from(Hsva::from_srgb(c))
}

/// Size of the square of shades.
const SQUARE: egui::Vec2 = vec2(220.0, 120.0);

/// Pick colour `c`; whether it changed.
pub fn picker(ui: &mut Ui, id: Id, c: &mut [u8; 3]) -> bool {
    let mut st = ui
        .data(|d| d.get_temp::<State>(id))
        .filter(|s| s.colour == *c)
        .unwrap_or_else(|| State {
            hsv: from_rgb(*c),
            code: hypoquantyl::plot::hex(*c),
            colour: *c,
        });
    let mut changed = false;

    // Shades: saturation to the right, brightness up
    let (r, resp) = ui.allocate_exact_size(SQUARE, Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "Shade"));
    if let Some(p) = resp.interact_pointer_pos() {
        st.hsv.s = ((p.x - r.left()) / r.width()).clamp(0.0, 1.0);
        st.hsv.v = 1.0 - ((p.y - r.top()) / r.height()).clamp(0.0, 1.0);
        changed = true;
    }
    let h = st.hsv.h;
    grid(ui, r, 16, 16, |s, v| {
        HsvaGamma {
            h,
            s,
            v: 1.0 - v,
            a: 1.0,
        }
        .into()
    });
    let at = pos2(
        r.left() + st.hsv.s * r.width(),
        r.top() + (1.0 - st.hsv.v) * r.height(),
    );
    ui.painter()
        .circle_stroke(at, 5.0, Stroke::new(2.0, Color32::BLACK));
    ui.painter()
        .circle_stroke(at, 4.0, Stroke::new(1.0, Color32::WHITE));

    // Hues
    let (r, resp) = ui.allocate_exact_size(vec2(SQUARE.x, 18.0), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "Hue"));
    if let Some(p) = resp.interact_pointer_pos() {
        st.hsv.h = ((p.x - r.left()) / r.width()).clamp(0.0, 1.0);
        // A grey picks up the hue
        if st.hsv.s < 0.05 {
            st.hsv.s = 1.0;
            st.hsv.v = st.hsv.v.max(0.5);
        }
        changed = true;
    }
    grid(ui, r, 36, 1, |h, _| {
        HsvaGamma {
            h,
            s: 1.0,
            v: 1.0,
            a: 1.0,
        }
        .into()
    });
    let x = r.left() + st.hsv.h * r.width();
    ui.painter().rect_stroke(
        Rect::from_min_max(pos2(x - 2.0, r.top()), pos2(x + 2.0, r.bottom())),
        1.0,
        Stroke::new(1.5, Color32::WHITE),
        egui::StrokeKind::Middle,
    );

    // The code
    let mut typed = false;
    ui.horizontal(|ui| {
        let l = ui.label("Code");
        let t = ui
            .add(egui::TextEdit::singleline(&mut st.code).desired_width(80.0))
            .labelled_by(l.id);
        if t.changed() {
            if let Some(nc) = hypoquantyl::plot::parse_hex(&st.code) {
                st.hsv = from_rgb(nc);
                typed = true;
            }
        }
    });
    if changed || typed {
        *c = to_rgb(st.hsv);
        if !typed {
            st.code = hypoquantyl::plot::hex(*c);
        }
    }
    st.colour = *c;
    ui.data_mut(|d| d.insert_temp(id, st));
    changed || typed
}

/// Fill `r` with a grid of `nx` x `ny` cells, coloured at the corners by
/// `colour(x, y)` [x and y from 0 to 1].
fn grid(ui: &Ui, r: Rect, nx: u32, ny: u32, colour: impl Fn(f32, f32) -> Color32) {
    let mut mesh = Mesh::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (i as f32 / nx as f32, j as f32 / ny as f32);
            mesh.colored_vertex(
                pos2(r.left() + x * r.width(), r.top() + y * r.height()),
                colour(x, y),
            );
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let k = j * (nx + 1) + i;
            mesh.add_triangle(k, k + 1, k + nx + 1);
            mesh.add_triangle(k + 1, k + nx + 2, k + nx + 1);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}
