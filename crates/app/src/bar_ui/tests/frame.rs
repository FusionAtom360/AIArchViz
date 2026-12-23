use super::*;

/// T-222 done when: there is one Fit button, and it fits the current
/// view.
#[test]
fn there_is_one_fit_button_and_it_fits_the_current_view() {
    let (ctx, mut app) = open_shop("bar-fit");
    let scene_wall = |app: &App| match &app.scene {
        Some((_, Ok(scene))) => scene.walls[0].clone(),
        _ => panic!("no scene"),
    };
    let size = vec2(WIDTH, HEIGHT);
    let count =
        |drawn: &[(String, Rect)], label: &str| drawn.iter().filter(|(t, _)| t == label).count();

    // The plan, fitted, then zoomed by the wheel.
    let drawn = texts_in(&ctx, &mut app, size);
    assert_eq!(count(&drawn, "Fit"), 1);
    assert_eq!(count(&drawn, "Fit 3D"), 0);
    let wall = scene_wall(&app);
    let fitted = wall_middle(&app, &wall);
    let at = Pos2::new(1200.0, 600.0);
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 400.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::default(),
    };
    shapes_after(&ctx, &mut app, at, vec![wheel]);
    // Let the wheel's smooth scroll run out before the 3D view sees it.
    for _ in 0..30 {
        shapes_after(&ctx, &mut app, at, Vec::new());
    }
    let zoomed = wall_middle(&app, &wall);
    // The status line's height differs a little with the pointer over
    // the plan or not, so a refit lands within a few pixels.
    let near = |a: Pos2, b: Pos2| (a - b).length() < 10.0;
    assert!(!near(zoomed, fitted), "the wheel did not zoom the plan");

    // The 3D view: its camera is fitted on first use, then turned.
    app.toggle_3d();
    let drawn = texts_in(&ctx, &mut app, size);
    assert_eq!(count(&drawn, "Fit"), 1);
    assert_eq!(count(&drawn, "Fit 3D"), 0);
    let fitted_pose = app.viewer.camera.pose();
    app.viewer.camera.drag(60.0, 20.0);
    let turned = app.viewer.camera.pose();
    assert_ne!(turned, fitted_pose);

    // Fit in the 3D view fits the camera and leaves the plan zoomed.
    click_on(&ctx, &mut app, "Fit");
    assert_eq!(app.viewer.camera.pose(), fitted_pose);
    app.toggle_3d();
    texts_in(&ctx, &mut app, size);
    assert!(
        near(wall_middle(&app, &wall), zoomed),
        "the plan was fitted"
    );

    // Fit in the plan fits the plan and leaves the camera turned.
    app.viewer.camera.drag(60.0, 20.0);
    click_on(&ctx, &mut app, "Fit");
    texts_in(&ctx, &mut app, size);
    assert!(
        near(wall_middle(&app, &wall), fitted),
        "the plan was not fitted"
    );
    assert_eq!(app.viewer.camera.pose(), turned, "the camera was fitted");
}

/// Presses F with the pointer over the view.
fn press_f(ctx: &Context, app: &mut App) {
    shapes_after(ctx, app, Pos2::new(1200.0, 600.0), vec![key(egui::Key::F)]);
}

/// T-223 done when: Frame selected puts the whole selected element on
/// screen in the plan, by the F key and by the button.
#[test]
fn frame_selected_puts_the_whole_selection_on_screen_in_the_plan() {
    let (ctx, mut app) = open_shop("frame-plan");
    texts(&ctx, &mut app);
    let scene = scene_of(&app).clone();
    let roof = *document(&app)
        .roofs
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a roof"));
    let (all_lo, all_hi) = app.plan.visible.unwrap_or_else(|| panic!("drawn"));
    let selections = [
        (Entity::Wall(scene.walls[0].id), false),
        (Entity::Opening(scene.openings[0].id), true),
        (Entity::Occurrence(scene.occurrences[0].id), true),
        (Entity::Roof(roof), false),
    ];
    for button in [false, true] {
        for (entity, small) in selections {
            // Back to the whole plan, then frame.
            click_on(&ctx, &mut app, "Fit");
            texts(&ctx, &mut app);
            app.plan.selected = Some(entity);
            if button {
                click_on(&ctx, &mut app, "Frame selected");
            } else {
                press_f(&ctx, &mut app);
            }
            let (lo, hi) = app.plan.visible.unwrap_or_else(|| panic!("drawn"));
            let (a, b) = scene.extent(entity).unwrap_or_else(|| panic!("extent"));
            assert!(
                lo.0 <= a.0 && lo.1 <= a.1 && hi.0 >= b.0 && hi.1 >= b.1,
                "{entity:?} {a:?}-{b:?} is not within {lo:?}-{hi:?}"
            );
            assert_eq!(app.plan.selected, Some(entity), "framing keeps it selected");
            if small {
                assert!(
                    hi.0 - lo.0 < (all_hi.0 - all_lo.0) / 2,
                    "{entity:?}: the view did not zoom in"
                );
                // It fills most of one dimension of the canvas.
                let fill = ((b.0 - a.0) as f64 / (hi.0 - lo.0) as f64)
                    .max((b.1 - a.1) as f64 / (hi.1 - lo.1) as f64);
                assert!(fill > 0.5, "{entity:?} fills {fill}");
            }
        }
    }
}

/// T-223 done when: Frame selected puts the whole selected element on
/// screen in the 3D view, keeping the heading and pitch.
#[test]
fn frame_selected_puts_the_whole_selection_on_screen_in_the_3d_view() {
    let (ctx, mut app) = open_shop("frame-3d");
    let doc = document(&app);
    let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    texts(&ctx, &mut app);
    let scene = scene_of(&app).clone();
    let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("a roof"));
    let selections = [
        Entity::Wall(scene.walls[0].id),
        Entity::Opening(scene.openings[0].id),
        Entity::Occurrence(scene.occurrences[0].id),
        Entity::Roof(roof),
    ];
    app.toggle_3d();
    texts(&ctx, &mut app);
    for button in [false, true] {
        for entity in selections {
            click_on(&ctx, &mut app, "Fit");
            app.plan.selected = Some(entity);
            let id = crate::info_ui::entity_id(entity);
            app.viewer.selected = Some(id);
            let before = app.viewer.camera.pose();
            if button {
                click_on(&ctx, &mut app, "Frame selected");
            } else {
                press_f(&ctx, &mut app);
            }
            let after = app.viewer.camera.pose();
            assert_ne!(before, after, "{entity:?}: the camera did not move");
            assert_eq!(
                (before.heading, before.pitch),
                (after.heading, after.pitch),
                "{entity:?}: the view turned"
            );
            let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
            let size = [f64::from(rect.width()), f64::from(rect.height())];
            let item = model
                .items
                .iter()
                .find(|i| i.id == id)
                .unwrap_or_else(|| panic!("{entity:?} has no solid"));
            assert!(!item.triangles.is_empty());
            for p in item.triangles.iter().flatten() {
                let px = app
                    .viewer
                    .camera
                    .project(*p, size)
                    .unwrap_or_else(|| panic!("{entity:?}: behind the eye"));
                assert!(
                    (0.0..=size[0]).contains(&px[0]) && (0.0..=size[1]).contains(&px[1]),
                    "{entity:?}: {p:?} lands at {px:?} off {size:?}"
                );
            }
        }
    }
}

/// T-223 done when: nothing changes without a selection, in both
/// views, by the key or the button; the status line says why. Nor does
/// the key do anything while a text box has focus.
#[test]
fn frame_selected_changes_nothing_without_a_selection() {
    let (ctx, mut app) = open_shop("frame-none");
    let size = vec2(WIDTH, HEIGHT);
    texts(&ctx, &mut app);
    let version = version(&app);
    for view3d in [false, true] {
        if app.view3d != view3d {
            app.toggle_3d();
        }
        texts(&ctx, &mut app);
        app.plan.selected = None;
        app.viewer.selected = None;
        let (plan, camera) = (app.plan.visible, app.viewer.camera.pose());
        press_f(&ctx, &mut app);
        click_on(&ctx, &mut app, "Frame selected");
        assert_eq!(app.plan.visible, plan, "the plan moved (3D {view3d})");
        assert_eq!(app.viewer.camera.pose(), camera, "the camera moved");
        assert_eq!(crate::test_support::version(&app), version);
        assert!(
            app.status().contains("Frame selected: nothing is selected"),
            "{}",
            app.status()
        );
    }

    // A text box with focus keeps the F key for itself.
    let scene = scene_of(&app).clone();
    app.plan.selected = Some(Entity::Wall(scene.walls[0].id));
    app.viewer.selected = Some(scene.walls[0].id);
    click_in(&ctx, &mut app, size, "4'");
    let camera = app.viewer.camera.pose();
    press_f(&ctx, &mut app);
    assert_eq!(app.viewer.camera.pose(), camera, "F framed from a text box");
}

/// T-222 done when: the app's NativeOptions request a maximized window.
#[test]
fn the_window_opens_maximized() {
    assert_eq!(crate::native_options().viewport.maximized, Some(true));
}

/// T-222 build: the per-collection counts sit at the bottom of the side
/// panel under "Project contents", collapsed until opened.
#[test]
fn project_contents_is_the_last_section_of_the_side_panel_and_collapsed() {
    let (ctx, mut app) = open_shop("bar-contents");
    // The sections that hold no mode are in the Project tab (T-333c).
    app.panel.tab = crate::statechart::Tab::Project;
    // Tall enough for the whole side panel, which scrolls.
    let size = vec2(WIDTH, 8000.0);
    let side = |drawn: &[(String, Rect)]| -> Vec<(String, Rect)> {
        drawn
            .iter()
            .filter(|(_, r)| r.min.x > WIDTH - 300.0 && r.min.y < 7900.0)
            .cloned()
            .collect()
    };
    let drawn = texts_in(&ctx, &mut app, size);
    let header = rect_of(&drawn, "Project contents");
    let collection = app
        .view
        .as_ref()
        .and_then(|v| v.collections.first().map(|(name, _)| name.clone()))
        .unwrap_or_else(|| panic!("no collections"));
    assert!(!is_drawn(&drawn, &collection), "the counts are not hidden");
    for (text, rect) in side(&drawn) {
        assert!(rect.min.y <= header.min.y, "{text} is below the header");
    }
    assert!(is_drawn(&drawn, "Versions"));

    click_in(&ctx, &mut app, size, "Project contents");
    let drawn = texts_in(&ctx, &mut app, size);
    let counts = rect_of(&drawn, &collection);
    assert!(counts.min.y > header.min.y, "{counts:?} {header:?}");
}
