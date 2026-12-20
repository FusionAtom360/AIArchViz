//! What the wall panel tests share: finding and clicking things in the
//! right panel of a window of `SIZE`.

use super::Drawn;
use super::SIZE;
use super::doc_of;
use super::select_wall_with_opening;
use crate::App;
use crate::bar_ui::tests::texts_in;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Uuid;
use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Rect;

/// The wall with an opening, given the catalog's three layers (the shop's
/// walls have one each), and selected.
pub(super) fn select_layered_wall(name: &str) -> (egui::Context, App, Uuid) {
    let (ctx, mut app, id) = select_wall_with_opening(name);
    let doc = doc_of(&app);
    let layers = crate::interview::catalog_wall(
        doc.project.id,
        archviz_core::Length::from_nanometers(6 * 25_400_000),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let group = crate::interview::WallGroup {
        walls: vec![(id, doc.walls[&id].label.to_string())],
        layers: doc.layer_sets[&doc.walls[&id].layer_set].layers.clone(),
    };
    let actions = crate::interview::set_layers(&group, &layers.0).unwrap_or_else(|e| panic!("{e}"));
    app.propose_actions("Layers", actions);
    confirm_offscreen(&mut app);
    app.plan.selected = Some(Entity::Wall(id));
    (ctx, app, id)
}

/// The rectangle of the panel's text `text`.
pub(super) fn rect(drawn: &Drawn, text: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, r)| t == text && r.min.x > 1400.0)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{text} not drawn in the panel: {drawn:?}"))
}

/// A press and release at `at` in a window of `SIZE`.
pub(super) fn click_pos(ctx: &egui::Context, app: &mut App, at: Pos2) {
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
pub(super) fn click(ctx: &egui::Context, app: &mut App, text: &str) {
    let at = rect(&texts_in(ctx, app, SIZE), text).center();
    click_pos(ctx, app, at);
}

/// Types `text` in the wall's field `key` and presses Enter in it.
pub(super) fn type_and_enter(ctx: &egui::Context, app: &mut App, key_of: String, text: &str) {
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
