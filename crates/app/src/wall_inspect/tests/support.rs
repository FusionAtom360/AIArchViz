//! What the wall panel tests share beyond inspect_support.rs.

use super::doc_of;
use super::select_wall_with_opening;
use crate::App;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Uuid;
use eframe::egui;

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
