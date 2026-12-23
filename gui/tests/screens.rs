//! Screenshots of the window, for checking it by eye. Not run by default:
//!
//! HYPOPHOCUS_SHOT_IMAGES=<photo folder> HYPOPHOCUS_SHOT_RESULTS=<folder with cuts.json and
//! cut_corrections.json of a run on it> HYPOPHOCUS_SHOT_OUT=<folder for the PNGs>
//! cargo test -p hypophocus-app --release --test screens -- --ignored --nocapture

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hypophocus_app::app::{App, Suggestion};
use hypophocus_app::experiments;
use hypophocus_app::viewer::View;
use hypophocus::plate::cuts::End;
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
        var("HYPOPHOCUS_SHOT_IMAGES"),
        var("HYPOPHOCUS_SHOT_RESULTS"),
        var("HYPOPHOCUS_SHOT_OUT"),
    );
    std::fs::create_dir_all(&out).unwrap();
    let base = out.join("experiments");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // 1. First start: no experiments
    let mut h = harness(App::new(base.clone()));
    save(&mut h, &out, "1_first_start.png");

    // 2. A new experiment: the photos [links to them, so that the
    // configuration folder is made beside them here], not analysed yet
    let photos = out.join("photos");
    let _ = std::fs::remove_dir_all(&photos);
    std::fs::create_dir_all(&photos).unwrap();
    for f in std::fs::read_dir(&images).unwrap() {
        let f = f.unwrap().path();
        if f.is_file() {
            std::os::unix::fs::symlink(&f, photos.join(f.file_name().unwrap())).unwrap();
        }
    }
    let toml = experiments::create(&base, "Sarah plate 2", &photos).unwrap();
    h.state_mut().experiments = experiments::list(&base);
    h.state_mut().open(&toml);
    save(&mut h, &out, "2_new_experiment.png");

    // 3. Analysed [cuts and corrections as after "Run analysis", copied
    // from HYPOPHOCUS_SHOT_RESULTS: a configuration folder, or an older results
    // folder]
    let folder = images.file_name().unwrap();
    let conf = photos.join("configuration");
    for f in ["cuts.json", "cut_corrections.json"] {
        let src = [results.join(f), results.join(folder).join(f)]
            .into_iter()
            .find(|p| p.exists());
        if let Some(src) = src {
            std::fs::copy(&src, conf.join(f)).unwrap();
        }
    }
    h.state_mut().open(&toml);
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
            hypophocus_app::viewer::to_screen(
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
    let saved = hypophocus::plate::cuts::Corrections::load(&conf.join("cut_corrections.json"))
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

    // The help window, opened and closed again
    h.get_by_label("How to correct...").click();
    h.run_steps(3);
    save(&mut h, &out, "4d_how_to_correct.png");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);

    // 5. The photo before, same view [left arrow]
    h.key_press(egui::Key::ArrowLeft);
    wait_photo(&mut h);
    save(&mut h, &out, "5_previous_photo_same_view.png");

    // 6. Next seedling [down arrow]: the view moves to seedling 26
    h.key_press(egui::Key::ArrowDown);
    save(&mut h, &out, "6_next_seedling.png");

    // 7. Mouse navigation [assertions only]
    let view = |h: &Harness<'static, App>| h.state().exp.as_ref().unwrap().view.unwrap();
    let mid = h
        .state()
        .exp
        .as_ref()
        .unwrap()
        .last_canvas
        .unwrap()
        .center();
    let wheel = |h: &mut Harness<'static, App>,
                 delta: egui::Vec2,
                 modifiers: egui::Modifiers,
                 source: egui::MouseWheelSource| {
        h.event(egui::Event::PointerMoved(mid));
        h.event_modifiers(
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta,
                phase: egui::TouchPhase::Move,
                source,
                modifiers,
            },
            modifiers,
        );
        h.run_steps(30); // wheel steps are smoothed over several frames
    };
    let none = egui::Modifiers::default();
    let wheel_src = egui::MouseWheelSource::Wheel;
    // Scroll wheel: up/down
    let v0 = view(&h);
    wheel(&mut h, egui::vec2(0.0, -50.0), none, wheel_src);
    let v1 = view(&h);
    println!("wheel: {:?} -> {:?}", v0.center, v1.center);
    assert!(v1.center.y > v0.center.y + 10.0 && (v1.center.x - v0.center.x).abs() < 1.0);
    assert_eq!(v1.zoom, v0.zoom);
    // Shift + wheel: sideways
    wheel(
        &mut h,
        egui::vec2(0.0, -50.0),
        egui::Modifiers::SHIFT,
        wheel_src,
    );
    let v2 = view(&h);
    println!("shift + wheel: {:?} -> {:?}", v1.center, v2.center);
    assert!(v2.center.x > v1.center.x + 10.0 && (v2.center.y - v1.center.y).abs() < 1.0);
    // Side wheel [e.g. Logitech MX Master]: a sideways wheel event
    let vs = view(&h);
    wheel(&mut h, egui::vec2(-50.0, 0.0), none, wheel_src);
    let v2 = view(&h);
    println!("side wheel: {:?} -> {:?}", vs.center, v2.center);
    assert!(v2.center.x > vs.center.x + 10.0 && (v2.center.y - vs.center.y).abs() < 1.0);
    // Ctrl + wheel: zoom, around the pointer
    wheel(
        &mut h,
        egui::vec2(0.0, 50.0),
        egui::Modifiers::CTRL,
        wheel_src,
    );
    let v3 = view(&h);
    println!("ctrl + wheel: zoom {} -> {}", v2.zoom, v3.zoom);
    assert!(v3.zoom > v2.zoom * 1.05);
    // Two-finger swipe on a trackpad: both directions at once
    wheel(
        &mut h,
        egui::vec2(30.0, 30.0),
        none,
        egui::MouseWheelSource::Trackpad,
    );
    let v4 = view(&h);
    println!("trackpad: {:?} -> {:?}", v3.center, v4.center);
    assert!(v4.center.x < v3.center.x - 5.0 && v4.center.y < v3.center.y - 5.0);

    // A plain drag on an empty spot does nothing [only Space + drag moves]
    let v_before = view(&h);
    let empty = mid + egui::vec2(-300.0, 250.0);
    pointer(&mut h, empty, None);
    pointer(&mut h, empty, Some((egui::PointerButton::Primary, true)));
    for k in 1..=8 {
        pointer(&mut h, empty + egui::vec2(5.0 * k as f32, 0.0), None);
    }
    pointer(
        &mut h,
        empty + egui::vec2(40.0, 0.0),
        Some((egui::PointerButton::Primary, false)),
    );
    h.run_steps(2);
    println!("plain drag: {:?} -> {:?}", v_before.center, view(&h).center);
    assert_eq!(view(&h).center, v_before.center);

    // Space + drag over a cut point moves the photo, not the point
    let e = h.state().exp.as_ref().unwrap();
    let si = e.seedling.unwrap();
    let number = e.cuts.as_ref().unwrap().seedlings[si].number;
    let fc = e.cuts.as_ref().unwrap().seedlings[si].frames[e.frame]
        .clone()
        .unwrap();
    let top = e
        .correction_at(number, End::Top)
        .or(fc.top.map(|c| c.at))
        .unwrap_or(*fc.uncut.last().unwrap());
    let before_corr = e.correction_at(number, End::Top);
    h.state_mut().exp.as_mut().unwrap().view = Some(View {
        zoom: 2.0,
        center: egui::pos2(top[0], top[1]),
    });
    h.run_steps(2);
    let e = h.state().exp.as_ref().unwrap();
    let at = hypophocus_app::viewer::to_screen(
        &e.view.unwrap(),
        e.last_canvas.unwrap(),
        egui::pos2(top[0], top[1]),
    );
    let v5 = view(&h);
    h.key_down(egui::Key::Space);
    pointer(&mut h, at, None);
    pointer(&mut h, at, Some((egui::PointerButton::Primary, true)));
    for k in 1..=8 {
        pointer(&mut h, at + egui::vec2(5.0 * k as f32, 0.0), None);
    }
    pointer(
        &mut h,
        at + egui::vec2(40.0, 0.0),
        Some((egui::PointerButton::Primary, false)),
    );
    h.key_up(egui::Key::Space);
    h.run_steps(2);
    let v6 = view(&h);
    let e = h.state().exp.as_ref().unwrap();
    println!("space + drag: {:?} -> {:?}", v5.center, v6.center);
    assert_eq!(
        e.correction_at(number, End::Top),
        before_corr,
        "point unchanged"
    );
    // 40 points at 200 % = 20 px, less the few points before a drag starts
    let moved = v5.center.x - v6.center.x;
    assert!((15.0..=21.0).contains(&moved), "photo moved {moved} px");

    // A button clicked before does not swallow the arrow keys
    let f = h.state().exp.as_ref().unwrap().frame;
    h.get_by_label("Fit").click();
    h.run_steps(2);
    pointer(&mut h, mid, None);
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    let f2 = h.state().exp.as_ref().unwrap().frame;
    println!("after clicking Fit, left arrow: photo {f} -> {f2}");
    assert_eq!(f2 + 1, f);

    // 8. Carried-over cut points [cyan rings], if the results have any:
    // zoomed in on seedling,photo HYPOPHOCUS_SHOT_RING [e.g. 30,6], or the first
    // one found
    let want: Option<(usize, usize)> = std::env::var("HYPOPHOCUS_SHOT_RING").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    });
    let found = {
        let e = h.state().exp.as_ref().unwrap();
        e.cuts.as_ref().and_then(|c| {
            c.seedlings.iter().enumerate().find_map(|(si, s)| {
                s.frames.iter().enumerate().rev().find_map(|(f, fc)| {
                    let t = fc.as_ref()?.top.as_ref()?;
                    let wanted = want.is_none_or(|w| w == (s.number, f));
                    (wanted && t.source == "carried" && f >= 1).then_some((si, f, t.at))
                })
            })
        })
    };
    if let Some((si, f, at)) = found {
        let e = h.state_mut().exp.as_mut().unwrap();
        e.seedling = Some(si);
        e.frame = f;
        e.view = Some(View {
            zoom: 2.5,
            center: egui::pos2(at[0], at[1] + 80.0),
        });
        wait_photo(&mut h);
        save(&mut h, &out, "8_carried_ring.png");
        // Dragging a ring saves a correction for that photo
        let e = h.state().exp.as_ref().unwrap();
        let number = e.cuts.as_ref().unwrap().seedlings[si].number;
        assert!(e.correction_at(number, End::Top).is_none());
        let p0 = hypophocus_app::viewer::to_screen(
            &e.view.unwrap(),
            e.last_canvas.unwrap(),
            egui::pos2(at[0], at[1]),
        );
        pointer(&mut h, p0, None);
        pointer(&mut h, p0, Some((egui::PointerButton::Primary, true)));
        for k in 1..=8 {
            pointer(&mut h, p0 + egui::vec2(2.5 * k as f32, 0.0), None);
        }
        pointer(
            &mut h,
            p0 + egui::vec2(20.0, 0.0),
            Some((egui::PointerButton::Primary, false)),
        );
        let c = h
            .state()
            .exp
            .as_ref()
            .unwrap()
            .correction_at(number, End::Top)
            .expect("dragging a ring saves a correction");
        println!("ring dragged: {at:?} -> correction {c:?}");
        save(&mut h, &out, "8a_ring_dragged.png");
        h.key_press(egui::Key::ArrowLeft);
        wait_photo(&mut h);
        save(&mut h, &out, "8b_carried_ring_photo_before.png");
    }

    // 8c. A suggested line [the guided search found no stem], if the
    // results have one: the first one open; ignored, used again, accepted
    let open = h.state().exp.as_ref().unwrap().open_suggestions();
    if let Some(&(si, f)) = open.first() {
        {
            let e = h.state_mut().exp.as_mut().unwrap();
            e.view = Some(View {
                zoom: 2.0,
                center: egui::pos2(0.0, 0.0),
            });
            hypophocus_app::viewer::show_line(e, si, f);
        }
        wait_photo(&mut h);
        save(&mut h, &out, "8c_suggested_line.png");
        let number = h.state().exp.as_ref().unwrap().cuts.as_ref().unwrap().seedlings[si].number;
        let state = |h: &Harness<'static, App>| h.state().exp.as_ref().unwrap().suggestion(si, f);
        h.get_by_label("Ignore").click();
        h.run_steps(3);
        assert_eq!(state(&h), Some(Suggestion::Ignored));
        save(&mut h, &out, "8d_suggestion_ignored.png");
        h.get_by_label("Use it again").click();
        h.run_steps(3);
        assert_eq!(state(&h), Some(Suggestion::Open));
        h.get_by_label("Accept").click();
        h.run_steps(3);
        assert_eq!(state(&h), Some(Suggestion::Accepted));
        save(&mut h, &out, "8e_suggestion_accepted.png");
        println!("suggested line of seedling {number} in photo {f}: ignored, used again, accepted");
        h.state_mut().exp.as_mut().unwrap().decide(number, None);
        h.run_steps(3);

        // 8f. Another seedling selected: pointing at the suggested line
        // shows its box all the same, and it stays open on the way to it
        let mid = {
            let e = h.state_mut().exp.as_mut().unwrap();
            let cuts = e.cuts.as_ref().unwrap();
            let line = &cuts.seedlings[si].frames[f].as_ref().unwrap().uncut;
            let top = line[line.len() - 1];
            let other = cuts
                .seedlings
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != si)
                .filter_map(|(k, s)| {
                    let l = &s.frames.get(f)?.as_ref()?.uncut;
                    let d = l
                        .iter()
                        .map(|p| (p[0] - top[0]).hypot(p[1] - top[1]))
                        .fold(f32::INFINITY, f32::min);
                    Some((k, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap()
                .0;
            e.seedling = Some(other);
            let m = line[line.len() / 2];
            hypophocus_app::viewer::to_screen(
                &e.view.unwrap(),
                e.last_canvas.unwrap(),
                egui::pos2(m[0], m[1]),
            )
        };
        h.run_steps(3);
        assert!(h.state().exp.as_ref().unwrap().hover_suggestion.is_none());
        h.event(egui::Event::PointerMoved(mid + egui::vec2(8.0, 0.0)));
        h.run_steps(3);
        assert_eq!(
            h.state().exp.as_ref().unwrap().hover_suggestion.map(|g| g.0),
            Some(si)
        );
        save(&mut h, &out, "8f_suggestion_pointed_at.png");
        h.get_by_label("Accept").click();
        h.run_steps(3);
        assert_eq!(state(&h), Some(Suggestion::Accepted));
        // pointing elsewhere closes it
        h.event(egui::Event::PointerMoved(mid + egui::vec2(-300.0, 200.0)));
        h.run_steps(3);
        assert!(h.state().exp.as_ref().unwrap().hover_suggestion.is_none());
        println!("suggested line of seedling {number}: box shown and accepted with another seedling selected");
        h.state_mut().exp.as_mut().unwrap().decide(number, None);
    }

    // 8g. Escape: no seedling selected
    h.state_mut().exp.as_mut().unwrap().seedling = Some(0);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().exp.as_ref().unwrap().seedling, None);
    save(&mut h, &out, "8g_none_selected.png");

    // 8h. The fast track: with no corrections, a tip to start with the
    // last photo; with corrections there only [and analysed], one to go
    // on with the first photo
    {
        let kept = {
            let e = h.state_mut().exp.as_mut().unwrap();
            let kept = std::mem::take(&mut e.corrections.corrections);
            e.unanalysed = false;
            e.frame = 3;
            kept
        };
        h.run_steps(3);
        save(&mut h, &out, "8h_tip_last_photo.png");
        h.get_by_label("Go to the last photo").click();
        h.run_steps(3);
        let n = h.state().exp.as_ref().unwrap().frames.len();
        assert_eq!(h.state().exp.as_ref().unwrap().frame, n - 1);
        {
            let e = h.state_mut().exp.as_mut().unwrap();
            let last = e.frames[n - 1].file_stem().unwrap().to_string_lossy().into_owned();
            e.corrections.set(hypophocus::plate::cuts::Correction {
                image: last,
                seedling: 25,
                cut: hypophocus::plate::cuts::End::Top,
                x: 0.0,
                y: 0.0,
            });
        }
        h.run_steps(3);
        save(&mut h, &out, "8i_tip_first_photo.png");
        h.get_by_label("Go to the first photo").click();
        h.run_steps(3);
        assert_eq!(h.state().exp.as_ref().unwrap().frame, 0);
        h.state_mut().exp.as_mut().unwrap().corrections.corrections = kept;
        h.run_steps(2);
        println!("fast track: last photo, then the first");
    }

    // 9. Seedlings and groups: two groups, one left out; colours in the
    // photo
    {
        use hypophocus_app::seedlings::{Fields, GroupField};
        let e = h.state_mut().exp.as_mut().unwrap();
        e.fields = Fields {
            include: String::new(),
            exclude: "29".into(),
            groups: vec![
                GroupField {
                    name: "Col-0".into(),
                    numbers: "21, 22,23 ,24, 22".into(),
                    colour: None,
                },
                GroupField {
                    name: "phot1".into(),
                    numbers: "25,26,27,28".into(),
                    colour: None,
                },
            ],
        };
        e.save_picked();
        e.view = Some(View {
            zoom: 0.45,
            center: egui::pos2(2600.0, 700.0),
        });
    }
    wait_photo(&mut h);
    let cfg = hypophocus::plate::PlateConfig::load(&h.state().exp.as_ref().unwrap().toml).unwrap();
    assert_eq!(cfg.data.exclude, vec![29]);
    assert_eq!(cfg.groups.of(23), Some("Col-0"));
    assert_eq!(cfg.groups.of(28), Some("phot1"));
    // 29 left out: its suggested line needs no check
    {
        let e = h.state().exp.as_ref().unwrap();
        let cuts = e.cuts.as_ref().unwrap();
        assert!(e
            .open_suggestions()
            .iter()
            .all(|&(si, _)| cuts.seedlings[si].number != 29));
    }
    save(&mut h, &out, "9_groups.png");
    // A colour picked for phot1: saved once its menu closes
    h.get_by_label("Colour of group phot1").click();
    h.run_steps(3);
    save(&mut h, &out, "9b_colour_menu.png");
    h.get_by_label("reddish purple").click();
    h.run_steps(4);
    let cfg = hypophocus::plate::PlateConfig::load(&h.state().exp.as_ref().unwrap().toml).unwrap();
    assert_eq!(cfg.group_colour("phot1"), [204, 121, 167]);
    assert_eq!(
        cfg.group_colour("Col-0"),
        hypophocus::plot::SERIES_COLOURS[0]
    );
    save(&mut h, &out, "9c_colour_picked.png");
    // In a group and left out, or in two groups: not saved, the run waits
    {
        let e = h.state_mut().exp.as_mut().unwrap();
        e.fields.exclude = "29, 25".into();
        e.fields.groups[1].numbers = "25,26,27,28,23".into();
        e.save_picked();
    }
    let cfg = hypophocus::plate::PlateConfig::load(&h.state().exp.as_ref().unwrap().toml).unwrap();
    assert_eq!(cfg.data.exclude, vec![29], "a blocked change is not saved");
    assert_eq!(
        cfg.groups.of(23),
        Some("Col-0"),
        "a blocked change is not saved"
    );
    save(&mut h, &out, "9a_groups_blocked.png");
}
