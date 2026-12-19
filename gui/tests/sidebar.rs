//! The sidebar keeps its width over many frames, whatever its fields hold
//! [a field a few points too wide made it grow every frame until the
//! photo was gone].

use egui_kittest::kittest::Queryable;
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
