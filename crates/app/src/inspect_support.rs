//! What the tests of the Inspect tab's layouts share: finding and clicking
//! things in the right panel of a window of `SIZE`.

use crate::App;
use crate::bar_ui::tests::texts_in;
use crate::test_support::*;
use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::vec2;

/// The window the layouts are drawn in.
pub(crate) const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

/// Every text drawn and where.
pub(crate) type Drawn = Vec<(String, Rect)>;

/// Whether the text `text` is drawn.
pub(crate) fn has(drawn: &Drawn, text: &str) -> bool {
    drawn.iter().any(|(t, _)| t == text)
}

/// The left edge of the right panel: where its first tab, the one on the
/// row of the Constraints tab, starts; else 1400.
pub(crate) fn panel_left(drawn: &Drawn) -> f32 {
    let Some((_, constraints)) = drawn.iter().find(|(t, _)| t == "Constraints") else {
        return 1400.0;
    };
    drawn
        .iter()
        .filter(|(t, r)| t == "Inspect" && (r.center().y - constraints.center().y).abs() < 4.0)
        .map(|(_, r)| r.min.x - 12.0)
        .fold(constraints.min.x - 12.0, f32::min)
}

/// Whether the text at `r` is in the right panel.
pub(crate) fn in_panel(drawn: &Drawn, r: &Rect) -> bool {
    r.is_finite() && r.min.x >= panel_left(drawn)
}

/// The rectangle of the panel's text `text`.
pub(crate) fn rect(drawn: &Drawn, text: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, r)| t == text && in_panel(drawn, r))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{text} not drawn in the panel: {drawn:?}"))
}

/// The panel's texts on the row of `label`, left to right.
pub(crate) fn row(drawn: &Drawn, label: &str) -> Vec<String> {
    let at = rect(drawn, label);
    let mut on: Vec<&(String, Rect)> = drawn
        .iter()
        .filter(|(_, r)| in_panel(drawn, r) && (r.center().y - at.center().y).abs() < 5.0)
        .collect();
    on.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
    on.into_iter().map(|(t, _)| t.clone()).collect()
}

/// What the proposal waiting in the bar is called.
pub(crate) fn pending_what(app: &App) -> Option<&str> {
    app.pending.as_ref().map(|(what, _)| what.as_str())
}

/// A Reference dimension from `edge`, which lies at `at` on `axis`, to the
/// left face of a wall across that axis, proposed and confirmed: the shop's
/// openings and items have none of their own.
pub(crate) fn add_reference_dimension(
    app: &mut App,
    edge: archviz_core::Reference,
    at: i64,
    axis: archviz_core::Axis,
) {
    let (wall, face) = match &app.scene {
        Some((_, Ok(scene))) => scene
            .walls
            .iter()
            .find(|w| w.across == axis)
            .map(|w| (w.id, w.left))
            .unwrap_or_else(|| panic!("no wall across the axis")),
        _ => panic!("no scene"),
    };
    let face_ref = archviz_core::Reference::WallFace {
        wall,
        side: archviz_core::WallSide::Left,
        boundary: 0,
    };
    let (a, b) = if face < at {
        (face_ref, edge)
    } else {
        (edge, face_ref)
    };
    app.propose_actions(
        "Dimension",
        vec![archviz_core::Action::AddConstraint(
            archviz_core::AddConstraint {
                kind: archviz_core::ConstraintKind::Distance {
                    a,
                    b,
                    axis,
                    value: archviz_core::Length::from_nanometers((face - at).abs()),
                    tolerance: None,
                },
                status: Some(archviz_core::ConstraintStatus::Reference),
                source: archviz_core::Source::UserStated,
                provenance: None,
            },
        )],
    );
    confirm_offscreen(app);
}

/// A press and release at `at` in a window of `SIZE`.
pub(crate) fn click_pos(ctx: &egui::Context, app: &mut App, at: Pos2) {
    for pressed in [true, false] {
        let mut raw = input(at);
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        raw.events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
        for n in 0..3 {
            let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
            o.textures_delta.clear();
            if n == 0 {
                raw.events.clear();
                raw.events.push(egui::Event::PointerMoved(at));
            }
        }
    }
}

/// A click on the panel's text `text`.
pub(crate) fn click(ctx: &egui::Context, app: &mut App, text: &str) {
    let at = rect(&texts_in(ctx, app, SIZE), text).center();
    click_pos(ctx, app, at);
}

/// Types `text` in the field `key_of` and presses Enter in it.
pub(crate) fn type_and_enter(ctx: &egui::Context, app: &mut App, key_of: String, text: &str) {
    app.typed.insert(key_of, text.to_string());
    click(ctx, app, text);
    let mut raw = input(Pos2::new(300.0, 300.0));
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
    raw.events.push(key(egui::Key::Enter));
    for n in 0..3 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        if n == 0 {
            raw.events.clear();
        }
    }
}
