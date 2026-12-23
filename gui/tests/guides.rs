//! Guide points with the mouse: pulled out of a midline, moved, removed.

use egui::{pos2, vec2, PointerButton, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hypophocus::plate::cuts::{Corrections, CORRECTIONS};
use hypophocus_app::app::App;
use hypophocus_app::{experiments, viewer};

type H = Harness<'static, App>;

/// Photo pixels on the screen.
fn screen(h: &H, x: f32, y: f32) -> Pos2 {
    let e = h.state().exp.as_ref().unwrap();
    viewer::to_screen(&e.view.unwrap(), e.last_canvas.unwrap(), pos2(x, y))
}

fn button(h: &mut H, pos: Pos2, button: PointerButton, pressed: bool) {
    h.event(egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Default::default(),
    });
    h.step();
}

fn drag(h: &mut H, from: (f32, f32), to: (f32, f32)) {
    let (a, b) = (screen(h, from.0, from.1), screen(h, to.0, to.1));
    h.event(egui::Event::PointerMoved(a));
    h.step();
    button(h, a, PointerButton::Primary, true);
    for k in 1..=10 {
        h.event(egui::Event::PointerMoved(a + (b - a) * (k as f32 / 10.0)));
        h.step();
    }
    button(h, b, PointerButton::Primary, false);
    h.step();
}

fn click(h: &mut H, at: (f32, f32), b: PointerButton) {
    let p = screen(h, at.0, at.1);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    button(h, p, b, true);
    button(h, p, b, false);
    h.step();
}

#[test]
fn pull_move_and_remove() {
    let root = std::env::temp_dir().join(format!("hypophocus-app-guides-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let photos = root.join("photos");
    std::fs::create_dir_all(&photos).unwrap();
    for i in 0..2 {
        image::GrayImage::from_pixel(600, 600, image::Luma([100]))
            .save(photos.join(format!("p{i}.png")))
            .unwrap();
    }
    let toml = experiments::create(&root.join("app"), "Guides", &photos).unwrap();
    // Seedling 1: a straight line up from [300, 500] to [300, 100]; seedling
    // 2 beside it, only its lowest part found
    let line: Vec<String> = (0..=200).map(|i| format!("[300,{}]", 500 - 2 * i)).collect();
    let line = line.join(",");
    let frame = |k| format!(r#"{{"image":"p{k}","top":null,"bottom":null,"uncut":[{line}]}}"#);
    let cuts = format!(
        r#"{{"seedlings":[{{"seedling":1,"frames":[{},{}]}},{{"seedling":2,"frames":[{},null]}}]}}"#,
        frame(0),
        frame(1),
        r#"{"image":"p0","top":null,"bottom":null,"uncut":[[500,500],[500,480],[500,460],[500,440]]}"#
    );
    let conf = photos.join("configuration");
    std::fs::write(conf.join("cuts.json"), cuts).unwrap();

    let mut app = App::new(root.join("app"));
    app.open(&toml);
    let mut h: H = Harness::builder()
        .with_size(vec2(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    for _ in 0..200 {
        h.step();
        if h.state().exp.as_ref().unwrap().view.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let saved = |photo: &str| {
        let c = Corrections::load(&conf.join(CORRECTIONS)).unwrap();
        c.unwrap_or_default().guide_points(photo, 1)
    };
    let is = |a: [f64; 2], y: f64, x: f64| (a[0] - y).abs() < 3.0 && (a[1] - x).abs() < 3.0;

    // A click on the line, or a drag beside it, makes no point
    click(&mut h, (300.0, 300.0), PointerButton::Primary);
    assert_eq!(h.state().exp.as_ref().unwrap().seedling, Some(0));
    drag(&mut h, (400.0, 300.0), (450.0, 300.0));
    assert!(saved("p0").is_empty());

    // Pulled out of the line; a second one above it, a third one below
    drag(&mut h, (300.0, 300.0), (330.0, 300.0));
    let g = saved("p0");
    assert!(g.len() == 1 && is(g[0], 300.0, 330.0), "{g:?}");
    assert!(h.state().exp.as_ref().unwrap().unanalysed);
    drag(&mut h, (300.0, 150.0), (290.0, 150.0));
    drag(&mut h, (300.0, 450.0), (310.0, 450.0));
    let g = saved("p0");
    assert_eq!(g.len(), 3, "{g:?}");
    assert!(is(g[0], 450.0, 310.0) && is(g[1], 300.0, 330.0) && is(g[2], 150.0, 290.0));
    assert!(saved("p1").is_empty(), "only in this photo");

    // Moved; onto another seedling: stays where it was
    drag(&mut h, (330.0, 300.0), (320.0, 310.0));
    assert!(is(saved("p0")[1], 310.0, 320.0), "{:?}", saved("p0"));
    drag(&mut h, (320.0, 310.0), (505.0, 460.0));
    assert!(is(saved("p0")[1], 310.0, 320.0), "{:?}", saved("p0"));
    // The short line's end pulled up far beyond it [11 mm], and the cut
    // point further on: the line leads there
    drag(&mut h, (500.0, 455.0), (500.0, 120.0));
    let c = Corrections::load(&conf.join(CORRECTIONS)).unwrap().unwrap();
    let g = c.guide_points("p0", 2);
    assert!(g.len() == 1 && is(g[0], 120.0, 500.0), "{g:?}");

    // Removed: right-click, or Delete with the pointer on it
    click(&mut h, (320.0, 310.0), PointerButton::Secondary);
    assert_eq!(saved("p0").len(), 2);
    let p = screen(&h, 290.0, 150.0);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    h.key_press(egui::Key::Delete);
    h.step();
    let g = saved("p0");
    assert!(g.len() == 1 && is(g[0], 450.0, 310.0), "{g:?}");

    // The help window over the photo: Delete and right-clicks on it do not
    // reach a point below it; Escape closes it before anything else
    h.get_by_label("How to correct...").click();
    h.run_steps(5);
    let covered = screen(&h, 310.0, 450.0);
    let over = h.ctx.layer_id_at(covered).map(|l| l.order);
    assert_eq!(over, Some(egui::Order::Middle), "the window covers the point");
    h.event(egui::Event::PointerMoved(covered));
    h.step();
    h.key_press(egui::Key::Delete);
    h.step();
    click(&mut h, (310.0, 450.0), PointerButton::Secondary);
    assert_eq!(saved("p0").len(), 1);
    assert!(h.state().help.open && h.state().exp.as_ref().unwrap().seedling.is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().help.open && h.state().exp.as_ref().unwrap().seedling.is_some());
    click(&mut h, (310.0, 450.0), PointerButton::Secondary);
    assert!(saved("p0").is_empty(), "closed: the point can be reached again");
    std::fs::remove_dir_all(&root).unwrap();
}
