//! Screenshots of the window, for checking it by eye. Not run by default:
//!
//! HQ_SHOT_IMAGES=<photo folder> HQ_SHOT_RESULTS=<hq output folder holding
//! the photo folder's results> HQ_SHOT_OUT=<folder for the PNGs>
//! cargo test -p hq-gui --release --test screens -- --ignored --nocapture

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hq_gui::app::App;
use hq_gui::experiments;
use hq_gui::viewer::View;
use hypoquantyl::plate::cuts::End;
use std::path::PathBuf;

fn harness(app: App) -> Harness<'static, App> {
    Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        )
}

fn save(h: &mut Harness<'static, App>, out: &PathBuf, name: &str) {
    h.run_steps(3);
    h.render().expect("render").save(out.join(name)).unwrap();
    println!("wrote {}", out.join(name).display());
}

/// Run frames until the shown photo is on the card.
fn wait_photo(h: &mut Harness<'static, App>) {
    for _ in 0..400 {
        h.step();
        let e = h.state().exp.as_ref().unwrap();
        if e.textures.map.contains_key(&e.frame) || e.photo_error.is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("photo not loaded");
}

#[test]
#[ignore]
fn screenshots() {
    let var = |k: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| panic!("set {k}")));
    let (images, results, out) = (
        var("HQ_SHOT_IMAGES"),
        var("HQ_SHOT_RESULTS"),
        var("HQ_SHOT_OUT"),
    );
    std::fs::create_dir_all(&out).unwrap();
    let base = out.join("experiments");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // 1. First start: no experiments
    let mut h = harness(App::new(base.clone()));
    save(&mut h, &out, "1_first_start.png");

    // 2. A new experiment, no photos yet
    let name = experiments::create(&base, "Sarah plate 2").unwrap();
    h.state_mut().experiments = experiments::list(&base);
    h.state_mut().open(&name);
    save(&mut h, &out, "2_new_experiment.png");

    // 3. Photos chosen, results there [as after "Run analysis"; a copy, as
    // the test changes the corrections]
    let folder = images.file_name().unwrap();
    let res = out.join("results");
    std::fs::create_dir_all(res.join(folder)).unwrap();
    for f in ["cuts.json", "cut_corrections.json"] {
        let src = results.join(folder).join(f);
        if src.exists() {
            std::fs::copy(&src, res.join(folder).join(f)).unwrap();
        }
    }
    let results = res;
    let toml = base.join(&name).join(experiments::SETTINGS);
    let mut st = experiments::read_settings(&toml).unwrap();
    st.images = images.display().to_string();
    experiments::write_settings(&toml, &st).unwrap();
    let text = std::fs::read_to_string(&toml).unwrap().replace(
        "output = \"results\"",
        &format!("output = {:?}", results.display().to_string()),
    );
    std::fs::write(&toml, text).unwrap();
    h.state_mut().open(&name);
    let last = h.state().exp.as_ref().unwrap().frames.len() - 1;
    h.state_mut().exp.as_mut().unwrap().frame = last;
    wait_photo(&mut h);
    save(&mut h, &out, "3_whole_plate.png");

    // 4. Zoomed in on seedling 25 [corrected and re-traced in this photo]
    {
        let e = h.state_mut().exp.as_mut().unwrap();
        let si = e
            .cuts
            .as_ref()
            .unwrap()
            .seedlings
            .iter()
            .position(|s| s.number == 25)
            .unwrap();
        e.seedling = Some(si);
        e.view = Some(View {
            zoom: 2.0,
            center: egui::pos2(2560.0, 400.0),
        });
    }
    save(&mut h, &out, "4_zoomed_seedling_25.png");

    // Drag seedling 25's corrected top 40 px right, then undo it with a
    // right-click
    let before = h
        .state()
        .exp
        .as_ref()
        .unwrap()
        .correction_at(25, End::Top)
        .unwrap();
    let at = h
        .state()
        .exp
        .as_ref()
        .unwrap()
        .last_canvas
        .map(|r| {
            hq_gui::viewer::to_screen(
                &h.state().exp.as_ref().unwrap().view.unwrap(),
                r,
                egui::pos2(before[0], before[1]),
            )
        })
        .unwrap();
    let to = at + egui::vec2(40.0, 0.0);
    let pointer = |h: &mut Harness<'static, App>,
                   pos: egui::Pos2,
                   button: Option<(egui::PointerButton, bool)>| {
        h.event(egui::Event::PointerMoved(pos));
        if let Some((b, pressed)) = button {
            h.event(egui::Event::PointerButton {
                pos,
                button: b,
                pressed,
                modifiers: Default::default(),
            });
        }
        h.step();
    };
    pointer(&mut h, at, None);
    pointer(&mut h, at, Some((egui::PointerButton::Primary, true)));
    for k in 1..=8 {
        pointer(&mut h, at + (to - at) * (k as f32 / 8.0), None);
    }
    save(&mut h, &out, "4b_dragging.png");
    pointer(&mut h, to, Some((egui::PointerButton::Primary, false)));
    let after = h
        .state()
        .exp
        .as_ref()
        .unwrap()
        .correction_at(25, End::Top)
        .unwrap();
    println!("correction moved from {before:?} to {after:?}");
    assert!(
        (after[0] - before[0] - 20.0).abs() < 2.0,
        "dragged 40 points at 200 % = 20 px"
    );
    assert!(h.state().exp.as_ref().unwrap().unanalysed);
    let saved = hypoquantyl::plate::cuts::Corrections::load(
        &results.join(folder).join("cut_corrections.json"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        saved.get("DSC_0079", 25, End::Top).map(|q| q[1] as f32),
        Some(after[0])
    );
    pointer(&mut h, to, Some((egui::PointerButton::Secondary, true)));
    pointer(&mut h, to, Some((egui::PointerButton::Secondary, false)));
    assert!(h
        .state()
        .exp
        .as_ref()
        .unwrap()
        .correction_at(25, End::Top)
        .is_none());
    save(&mut h, &out, "4c_correction_removed.png");

    // The help in the sidebar, opened
    h.get_by_label("How to correct").click();
    h.run_steps(3);
    save(&mut h, &out, "4d_how_to_correct.png");

    // 5. The photo before, same view [left arrow]
    h.key_press(egui::Key::ArrowLeft);
    wait_photo(&mut h);
    save(&mut h, &out, "5_previous_photo_same_view.png");

    // 6. Next seedling [down arrow]: the view moves to seedling 26
    h.key_press(egui::Key::ArrowDown);
    save(&mut h, &out, "6_next_seedling.png");
}
