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
    /// "Finish": a picker for each face of the wall, its variant selector
    /// and the new material form.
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
        match layers.as_slice() {
            [] => {}
            [only] => picker(
                ui,
                &mut self.swatches,
                &doc,
                "Both faces",
                target(0),
                Some(only.material),
                &mut ask,
            ),
            [first, .., last] => {
                let swatches = &mut self.swatches;
                let last_at = layers.len() - 1;
                let left = ("Left face", LEFT_HINT);
                let at = Some(first.material);
                picker_hinted(ui, swatches, &doc, left, target(0), at, &mut ask);
                let right = ("Right face", RIGHT_HINT);
                let at = Some(last.material);
                picker_hinted(ui, swatches, &doc, right, target(last_at), at, &mut ask);
            }
        }
        self.material_tail(ui, &doc, wall, &list, ask, true);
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
