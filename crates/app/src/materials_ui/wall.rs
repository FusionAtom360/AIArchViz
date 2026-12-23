//! The material pickers of a selected wall (T-333o, DEC-59): "Finish" holds
//! one picker for each face, and the layers between the faces are pickers
//! inside the closed "Wall layers" row.

use super::Panel;
use super::Target;
use super::materials;
use super::picker;
use super::picker_hinted;
use crate::App;
use archviz_core::Document;
use archviz_core::Layer;
use archviz_core::Uuid;
use archviz_core::WallSide;
use eframe::egui;

const LEFT_HINT: &str = "Left looking from the wall's first end to its second (the first layer)";
const RIGHT_HINT: &str = "Right looking from the wall's first end to its second (the last layer)";

/// The layers of `wall`, left to right.
fn layers_of(doc: &Document, wall: Uuid) -> Vec<Layer> {
    doc.walls
        .get(&wall)
        .and_then(|w| doc.layer_sets.get(&w.layer_set))
        .map(|s| s.layers.clone())
        .unwrap_or_default()
}

impl App {
    /// "Finish": for each face of the wall its picker and variant selector,
    /// then the new material form.
    pub(crate) fn wall_finish(&mut self, ui: &mut egui::Ui, wall: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        if self.materials.owner != Some(wall) {
            self.materials = Panel {
                owner: Some(wall),
                ..Panel::default()
            };
        }
        let list = materials(&doc);
        let layers = layers_of(&doc, wall);
        let mut ask = None;
        crate::widgets::section(ui, "Finish");
        let target = |index| Target::Layer { wall, index };
        // Each face's variant selector follows its picker (T-584).
        let (left, right) = (Some(WallSide::Left), Some(WallSide::Right));
        match layers.as_slice() {
            [] => {}
            [only] => {
                picker(
                    ui,
                    &mut self.swatches,
                    &doc,
                    "Both faces",
                    target(0),
                    Some(only.material),
                    &mut ask,
                );
                self.variant_selector(ui, &doc, &list, (wall, left), &mut ask);
                self.variant_selector(ui, &doc, &list, (wall, right), &mut ask);
            }
            [first, .., last] => {
                let last_at = layers.len() - 1;
                let label = ("Left face", LEFT_HINT);
                let at = Some(first.material);
                picker_hinted(ui, &mut self.swatches, &doc, label, target(0), at, &mut ask);
                self.variant_selector(ui, &doc, &list, (wall, left), &mut ask);
                let label = ("Right face", RIGHT_HINT);
                let at = Some(last.material);
                let to = target(last_at);
                picker_hinted(ui, &mut self.swatches, &doc, label, to, at, &mut ask);
                self.variant_selector(ui, &doc, &list, (wall, right), &mut ask);
            }
        }
        self.material_tail(ui, &doc, wall, &list, ask, false);
    }

    /// The pickers of the layers between the faces, in the "Wall layers" row.
    pub(crate) fn wall_inner_layers(&mut self, ui: &mut egui::Ui, wall: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let layers = layers_of(&doc, wall);
        let mut ask = None;
        for (index, layer) in layers.iter().enumerate() {
            if index == 0 || index + 1 == layers.len() {
                continue;
            }
            let core = if layer.core { " (core)" } else { "" };
            let label = format!("Layer {}{core}", index + 1);
            let target = Target::Layer { wall, index };
            picker(
                ui,
                &mut self.swatches,
                &doc,
                &label,
                target,
                Some(layer.material),
                &mut ask,
            );
        }
        self.answer(ask);
    }
}
