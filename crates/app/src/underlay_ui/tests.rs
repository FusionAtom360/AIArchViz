use crate::App;
use crate::dimension;
use crate::scene::Scene;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use crate::underlay;
use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Shape;
use eframe::egui::vec2;

/// Done when: the residual is displayed, and an underlay never changes
/// geometry. A PNG is imported into the shop, calibrated by clicks on
/// the plan (20 ft over 480 px along +X, then a 12'-0 1/4" check over
/// 288 px), proposed, reviewed and confirmed; the panel shows the
/// residual, the image is drawn, and the plan, the solve and every
/// collection but underlays and assets are exactly as before.
#[test]
fn an_underlay_is_calibrated_its_residual_shown_and_no_geometry_changes() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("underlay");
    app.opened(Session::open(&dir, Box::new(|| {})));
    let before_solve = app.session.as_ref().map(Session::solve);
    let source = dir.with_file_name("Paper plan.png");
    std::fs::write(&source, underlay::tests::png(600, 400)).unwrap_or_else(|e| panic!("{e}"));
    app.underlay_path = source.display().to_string();
    open_section(
        &ctx,
        &mut app,
        crate::statechart::Tab::Project,
        "Underlays (0)",
    );
    click_on(&ctx, &mut app, "Import image");
    assert!(app.calibration.is_some(), "{}", app.status());
    assert!(app.status().starts_with("Underlay: click the first end"));

    // A click off the image (fitted to the plan's height, anchored at
    // its top left) is refused with the reason.
    let corner = app
        .plan
        .visible
        .map(|(min, max)| (max.0, min.1))
        .unwrap_or_default();
    let off = app.plan.screen_of(corner).unwrap_or_default() + vec2(-5.0, -5.0);
    click_at(&ctx, &mut app, off);
    assert!(
        app.status().contains("Underlay: click on the image."),
        "{}",
        app.status()
    );
    assert_eq!(app.calibration.as_ref().and_then(|c| c.a), None);

    click_pixel(&ctx, &mut app, (20, 10));
    click_pixel(&ctx, &mut app, (500, 10));
    if let Some(c) = &mut app.calibration {
        c.distance = "20'".to_string();
        c.check_distance = "12' 1/4\"".to_string();
    }
    assert!(
        app.status()
            .starts_with("Underlay: click where the first point lies")
    );
    click_at(&ctx, &mut app, Pos2::new(1200.0, 600.0));
    click_pixel(&ctx, &mut app, (20, 10));
    click_pixel(&ctx, &mut app, (20, 298));
    let c = app
        .calibration
        .clone()
        .unwrap_or_else(|| panic!("calibrating"));
    assert_eq!(c.step(), underlay::Step::Ready);
    assert_eq!(c.a, Some(archviz_core::PixelPoint { x: 20, y: 10 }));
    assert_eq!(c.b, Some(archviz_core::PixelPoint { x: 500, y: 10 }));
    assert_eq!(c.check_b, Some(archviz_core::PixelPoint { x: 20, y: 298 }));
    let origin = c.origin.unwrap_or_else(|| panic!("origin"));
    assert_eq!(origin.0 % archviz_core::GRID_NM, 0, "the origin is snapped");
    assert_eq!(origin.1 % archviz_core::GRID_NM, 0, "the origin is snapped");

    // Before proposing, the panel shows the residual as core computes it.
    let line = "Residual 0'-0 1/4\" (0.2%): check 12'-0 1/4\" reads 12'-0\"";
    let shown = |app: &mut App| texts(&ctx, app).iter().filter(|(t, _)| t == line).count();
    assert_eq!(shown(&mut app), 1);

    click_on(&ctx, &mut app, "Propose");
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.status()));
    assert_eq!(what, "Underlay calibration");
    let echo = review.echo.join("\n");
    assert!(
        echo.starts_with("Create underlay \"Paper plan\" on storey"),
        "{echo}"
    );
    assert!(
        echo.contains("20'-0\" between pixels (20, 10) and (500, 10), toward +X"),
        "{echo}"
    );
    assert!(echo.ends_with("residual 0'-0 1/4\""), "{echo}");
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    click_on(&ctx, &mut app, "Confirm");
    assert!(app.pending.is_none(), "{}", app.status());

    // The residual is displayed for the committed underlay.
    assert_eq!(shown(&mut app), 1);
    let shapes = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new());
    let image_drawn = shapes.iter().any(|c| match &c.shape {
        Shape::Mesh(m) => m.texture_id != egui::TextureId::default(),
        _ => false,
    });
    assert!(image_drawn, "the underlay image is drawn");

    // No geometry changed.
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    let after = session.document();
    assert_eq!(after.underlays.len(), 1);
    let mut without = after.clone();
    without.underlays.clear();
    without.assets.retain(|id, _| doc.assets.contains_key(id));
    assert_eq!(without, doc);
    assert_eq!(Scene::build(&after), Scene::build(&doc));
    assert_eq!(Some(session.solve()), before_solve);
    let u = after.underlays.values().next().unwrap_or_else(|| panic!());
    assert_eq!(
        u.check.as_ref().map(|k| k.residual.nanometers()),
        Some(6_350_000)
    );
    let image = after
        .assets
        .get(&u.image)
        .unwrap_or_else(|| panic!("asset"));
    let file = underlay::asset_file(&dir, &image.content_hash, underlay::Format::Png);
    assert!(file.is_file(), "{}", file.display());

    // A transcribed dimension is proposed as Measured, Transcribed.
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
    let other = scene
        .walls
        .iter()
        .find(|w| w.id != wall.id && w.across == wall.across)
        .unwrap_or_else(|| panic!("a parallel wall"));
    let center = |w: &crate::scene::WallShape| dimension::Picked {
        reference: archviz_core::Reference::WallCenter { wall: w.id },
        axis: Some(w.across),
        name: format!("{} center", w.label),
    };
    let pair = dimension::Pair {
        a: center(wall),
        b: center(other),
        axis: wall.across,
    };
    app.dimension = Some((pair, "10'".to_string()));
    // The dimension box is a tool option, in Inspect.
    app.panel.tab = crate::statechart::Tab::Inspect;
    texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Transcribed from the underlay");
    assert!(app.transcribed);
    click_on(&ctx, &mut app, "Propose");
    let (_, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.status()));
    let echo = review.echo.join("\n");
    assert!(echo.contains("transcribed from the underlay"), "{echo}");
    assert!(
        echo.contains("tolerance"),
        "Measured takes a tolerance: {echo}"
    );
    let _ = std::fs::remove_file(&source);
}
