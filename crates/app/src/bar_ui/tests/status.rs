use super::*;

/// The width of `text` in the status row's font.
fn width_of(ctx: &Context, text: &str) -> f32 {
    let id = egui::TextStyle::Body.resolve(&ctx.global_style());
    ctx.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), id, egui::Color32::WHITE)
            .size()
            .x
    })
}

/// The bar's top edge, the status row, and the coordinates, as drawn. The
/// bar is the status row alone (T-333b), the lowest text of the window.
pub(super) fn bar_rects(drawn: &[(String, Rect)], app: &App) -> (f32, Rect, Option<Rect>) {
    let coordinates = if app.session.is_some() && app.view3d {
        app.viewer.readout()
    } else if app.session.is_some() {
        app.plan.coordinates()
    } else {
        String::new()
    };
    // The text the row draws starts with the 3D view line, then the instruction.
    let shown = app.status_parts().0;
    let left = drawn
        .iter()
        .filter(|(t, _)| t.starts_with(&shown[..8]))
        .map(|(_, r)| *r)
        .max_by(|a, b| a.min.y.total_cmp(&b.min.y))
        .unwrap_or_else(|| panic!("no status text: {drawn:?}"));
    let top = left.min.y;
    let coordinates = drawn
        .iter()
        .find(|(t, _)| !coordinates.is_empty() && *t == coordinates)
        .map(|(_, r)| *r);
    (top, left, coordinates)
}

/// T-235 done when: the bottom bar's height is the same in every mode,
/// in both views, and with a 500-character message; the coordinates
/// are fully on screen in every case.
#[test]
fn the_status_row_is_one_fixed_height_row_with_the_coordinates_on_screen() {
    let (ctx, mut app) = open_shop("bar-fixed");
    let size = vec2(1280.0, 720.0);
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let long = "A message that is far too long for one row. ".repeat(12);
    assert!(long.chars().count() >= 500);
    let mut heights: Vec<(String, f32, f32)> = Vec::new();
    for view3d in [false, true] {
        if app.view3d != view3d {
            app.toggle_3d();
        }
        type Setup = fn(&mut App);
        let modes: Vec<(&str, Setup)> = if view3d {
            vec![
                ("orbit", |_| {}),
                ("walk", |a| a.viewer.camera.mode = crate::camera::Mode::Walk),
                ("measure", |a| a.viewer.measuring = true),
            ]
        } else {
            vec![
                ("select", |_| {}),
                ("walls", |a| a.toggle_walls()),
                ("dimension", |a| a.toggle_dimensions()),
                ("opening", |a| a.toggle_openings()),
                ("equipment", |a| a.toggle_equipment()),
                ("room", |a| a.toggle_room()),
                ("measure", |a| a.toggle_plan_measure()),
            ]
        };
        for (name, setup) in modes {
            setup(&mut app);
            for message in ["", "Short.", long.as_str()] {
                app.message = message.to_string();
                let drawn = texts_in(&ctx, &mut app, size);
                let (top, left, coordinates) = bar_rects(&drawn, &app);
                heights.push((
                    format!("{name} {view3d} {}", message.len()),
                    top,
                    left.max.y,
                ));
                assert!(screen.contains_rect(left), "{name}: {left:?}");
                if let Some(c) = coordinates {
                    assert!(screen.contains_rect(c), "{name}: coordinates {c:?}");
                    assert!(c.min.x >= left.max.x, "{name}: {c:?} overlaps {left:?}");
                }
            }
            // Back to Select / Orbit.
            app.viewer.measuring = false;
            app.viewer.camera.mode = crate::camera::Mode::Orbit;
            app.plan.walls = None;
            app.plan.dimensions = None;
            app.plan.openings = None;
            app.plan.equipment = false;
            app.plan.room = false;
            app.plan.measure = None;
        }
    }
    let (_, top0, bottom0) = heights[0].clone();
    for (what, top, bottom) in &heights {
        assert!((top - top0).abs() < 0.5, "{what}: bar top {top} vs {top0}");
        assert!(
            (bottom - bottom0).abs() < 2.0,
            "{what}: status bottom {bottom} vs {bottom0}"
        );
    }
    // A cut text ends in an ellipsis and is not wider than its room.
    app.message = long;
    let drawn = texts_in(&ctx, &mut app, size);
    let (_, left, _) = bar_rects(&drawn, &app);
    assert!(
        left.width() <= crate::status::text_width(1280.0) + 1.0,
        "{left:?}"
    );
}

/// T-235 done when: each mode's instruction alone fits uncut at 1280 px
/// beside the coordinates.
#[test]
fn every_modes_instruction_fits_one_row_at_1280_px() {
    let (ctx, mut app) = open_shop("bar-instructions");
    texts_in(&ctx, &mut app, vec2(1280.0, 720.0));
    let room = crate::status::text_width(1280.0);
    let mut all: Vec<String> = Vec::new();
    let name = "W-012 left face".to_string();
    let first = crate::dimension::Picked {
        reference: archviz_core::Reference::WallCenter {
            wall: archviz_core::Uuid::from_bytes([1; 16]),
        },
        axis: Some(archviz_core::Axis::X),
        name: name.clone(),
    };

    // The plan's tools.
    all.push(app.instruction());
    app.plan.selected_dimension = Some(archviz_core::Uuid::from_bytes([2; 16]));
    all.push(app.instruction());
    app.plan.selected_dimension = None;
    app.plan.selected = Some(Entity::Space(archviz_core::Uuid::from_bytes([4; 16])));
    app.plan.stacked = app.plan.selected;
    let stacked = app.instruction();
    assert!(stacked.contains("click again for the next"), "{stacked}");
    all.push(stacked);
    app.plan.selected = None;
    app.toggle_walls();
    all.push(app.instruction());
    app.plan.walls = None;
    app.toggle_equipment();
    all.push(app.instruction());
    app.plan.equipment = false;
    app.toggle_room();
    all.push(app.instruction());
    app.plan.room = false;
    for kind in [
        archviz_core::OpeningKind::Door,
        archviz_core::OpeningKind::Window,
        archviz_core::OpeningKind::Opening,
    ] {
        app.plan.openings = Some(kind);
        all.push(app.instruction());
    }
    app.plan.openings = None;
    for kind in [
        crate::dimension::Kind::Distance,
        crate::dimension::Kind::Fixed,
        crate::dimension::Kind::Equal,
        crate::dimension::Kind::Align,
    ] {
        let mut tool = crate::dimension::DimensionTool::default();
        tool.set_kind(kind);
        app.plan.dimensions = Some(tool);
        all.push(app.instruction());
        if let Some(t) = app.plan.dimensions.as_mut() {
            t.click(Some(first.clone()));
        }
        all.push(app.instruction());
        app.plan.hover = Some(first.clone());
        all.push(app.instruction());
        app.plan.hover = None;
    }
    app.plan.dimensions = None;

    // The panel's steps.
    app.fixed = Some((first.clone(), String::new()));
    all.push(app.instruction());
    app.fixed = None;
    app.editing = Some((archviz_core::Uuid::from_bytes([3; 16]), String::new()));
    all.push(app.instruction());
    app.editing = None;
    app.dimension = Some((
        crate::dimension::Pair {
            a: first.clone(),
            b: first.clone(),
            axis: archviz_core::Axis::X,
        },
        String::new(),
    ));
    all.push(app.instruction());
    app.dimension = None;
    app.pending = None;
    app.propose_actions(
        "Wall W-012",
        vec![archviz_core::Action::CreateNode(archviz_core::CreateNode {
            x: archviz_core::Length::from_nanometers(0),
            y: archviz_core::Length::from_nanometers(0),
        })],
    );
    all.push(app.instruction());
    app.pending = None;

    // The 3D view.
    app.toggle_3d();
    all.push(app.instruction());
    app.viewer.camera.mode = crate::camera::Mode::Walk;
    all.push(app.instruction());
    app.viewer.measuring = true;
    all.push(app.instruction());
    app.viewer.first = Some(Default::default());
    all.push(app.instruction());

    // No project.
    all.push(App::new().instruction());

    assert!(all.len() >= 25, "{}", all.len());
    for text in &all {
        let w = width_of(&ctx, text);
        assert!(w <= room, "{w} px > {room} px: {text}");
    }
}

/// T-235: the guidance moved off the status line is on the tool's button.
#[test]
fn the_longer_guidance_is_on_the_tool_buttons_hover_text() {
    let (ctx, mut app) = open_shop("bar-hover");
    let size = vec2(1280.0, 720.0);
    let guidance = |ctx: &Context, app: &mut App, label: &str| -> String {
        let at = rect_of(&texts_in(ctx, app, size), label).center();
        let mut raw = crate::test_support::input(at);
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        let mut text = String::new();
        ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        for _ in 0..30 {
            let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
            o.textures_delta.clear();
            raw.events.clear();
            let mut out = Vec::new();
            for c in &o.shapes {
                crate::test_support::collect(&c.shape, &mut out);
            }
            if let Some((t, _)) = out.iter().find(|(t, _)| t.contains("Esc to cancel")) {
                text = t.clone();
            }
        }
        text
    };
    for label in ["Walls", "Dimension", "Opening"] {
        let text = guidance(&ctx, &mut app, label);
        assert!(text.contains("Esc to cancel"), "{label}: {text:?}");
    }
}

/// T-222 done when: no plan-only tool is shown in the 3D view and no 3D
/// control in the plan.
#[test]
fn the_bar_and_panel_show_only_the_current_views_tools() {
    let (ctx, mut app) = open_shop("bar-tools");
    let wall = app
        .session
        .as_ref()
        .and_then(|s| s.document().walls.keys().next().copied())
        .unwrap_or_else(|| panic!("a wall"));
    app.plan.selected = Some(Entity::Wall(wall));
    app.toggle_equipment();
    let size = vec2(1600.0, 900.0);

    let plan = texts_in(&ctx, &mut app, size);
    for label in PLAN_TOOLS
        .into_iter()
        .chain(["Split", "Equipment", "Measure"])
    {
        assert!(is_drawn(&plan, label), "{label} missing in the plan");
    }
    // Measure is a tool of both views (T-288), with a button in each.
    for label in VIEW_CONTROLS
        .into_iter()
        .filter(|l| *l != "Measure")
        .chain(["Keep below"])
    {
        assert!(!is_drawn(&plan, label), "{label} shown in the plan");
    }

    app.toggle_3d();
    let view = texts_in(&ctx, &mut app, size);
    for label in VIEW_CONTROLS.into_iter().chain(["Keep below"]) {
        assert!(is_drawn(&view, label), "{label} missing in the 3D view");
    }
    let hidden =
        PLAN_TOOLS
            .into_iter()
            .chain(["Existing", "Split", "Equipment", "Opening", "Door"]);
    for label in hidden {
        assert!(!is_drawn(&view, label), "{label} shown in the 3D view");
    }
    assert!(
        !view.iter().any(|(t, _)| t.starts_with("Merge with")),
        "{view:?}"
    );
}
