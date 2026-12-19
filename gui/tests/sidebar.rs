//! The sidebar keeps its width over many frames, whatever its fields hold
//! [a field a few points too wide made it grow every frame until the
//! photo was gone].

use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use hq_gui::app::App;
use hq_gui::experiments;
use hq_gui::seedlings::Picked;

#[test]
fn sidebar_keeps_its_width() {
    let base = std::env::temp_dir().join(format!("hq-gui-sidebar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let name = experiments::create(&base, "Test 1").unwrap();
    let toml = base.join(&name).join(experiments::SETTINGS);
    experiments::write_picked(
        &toml,
        &Picked {
            include: vec![],
            exclude: vec![],
            groups: vec![
                ("Wildtyp".into(), vec![25, 28, 30, 31]),
                ("pSKA086".into(), vec![20, 24, 26, 27, 33, 34, 35, 36]),
                ("PIN3".into(), vec![16, 19, 21, 22, 23]),
            ],
            colours: Default::default(),
        },
    )
    .unwrap();
    let mut app = App::new(base.clone());
    app.open(&name);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    let width = |h: &Harness<'_, App>| h.get_by_label("Run analysis").rect().width();
    h.run_steps(5);
    let w0 = width(&h);
    h.run_steps(300);
    let w1 = width(&h);
    println!("run button width: {w0} -> {w1}");
    assert!(w1 <= w0 + 0.5, "the sidebar grew from {w0} to {w1}");
    assert!(w1 < 600.0, "sidebar too wide: {w1}");
    std::fs::remove_dir_all(&base).unwrap();
}

/// Tab goes through the sidebar from top to bottom, the run button last
/// [it is drawn at the bottom; "Show results" is off without results].
#[test]
fn tab_goes_top_to_bottom() {
    let base = std::env::temp_dir().join(format!("hq-gui-tab-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let photos = base.join("photos");
    std::fs::create_dir_all(&photos).unwrap();
    for i in 0..2 {
        image::GrayImage::from_pixel(40, 40, image::Luma([100]))
            .save(photos.join(format!("p{i}.png")))
            .unwrap();
    }
    let name = experiments::create(&base, "Tab").unwrap();
    let toml = base.join(&name).join(experiments::SETTINGS);
    let mut st = experiments::read_settings(&toml).unwrap();
    st.images = photos.display().to_string();
    st.extension = "png".into();
    experiments::write_settings(&toml, &st).unwrap();
    experiments::write_picked(
        &toml,
        &Picked {
            groups: vec![("Wildtyp".into(), vec![25])],
            ..Default::default()
        },
    )
    .unwrap();
    let mut app = App::new(base.clone());
    app.open(&name);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 1000.0))
        .build_ui_state(
            |ui, app: &mut App| {
                app.poll(ui.ctx());
                app.draw(ui);
            },
            app,
        );
    h.run_steps(3);
    let mut order = Vec::new();
    for _ in 0..40 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        let focused = h.query_all(egui_kittest::kittest::By::new().predicate(|n| n.is_focused()));
        let names: Vec<String> = focused
            .map(|n| {
                let a = n.accesskit_node();
                a.label()
                    .filter(|l| !l.is_empty())
                    .or_else(|| a.value().filter(|v| !v.is_empty()))
                    .or_else(|| a.placeholder().map(|s| s.to_string()))
                    .unwrap_or_default()
            })
            .collect();
        let s = names.join(" | ");
        if order.first() == Some(&s) {
            break;
        }
        order.push(s);
    }
    println!("{order:#?}");
    let at = |s: &str| {
        order
            .iter()
            .position(|o| o == s)
            .unwrap_or_else(|| panic!("'{s}' not reached by Tab: {order:#?}"))
    };
    let want = [
        "name, e.g. Doro_phot1",
        "Create",
        "Choose photo folder...",
        "Scale [pixels per mm]",
        "Hours between photos",
        "empty: all",
        "e.g. 2, 9",
        "Colour of group Wildtyp",
        "Wildtyp",
        "Remove",
        "25",
        "Add group",
        "Run analysis",
    ];
    let pos: Vec<usize> = want.iter().map(|s| at(s)).collect();
    assert!(
        pos.windows(2).all(|w| w[0] < w[1]),
        "Tab order {pos:?} for {want:#?}"
    );
    std::fs::remove_dir_all(&base).unwrap();
}
