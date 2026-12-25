//! The Name row of a selected equipment item (T-618): its own name, which
//! overrides its type's. Enter proposes it; an empty box takes it off.

use crate::App;
use crate::inspect_rows::text_field;
use archviz_core::Action;
use archviz_core::Document;
use archviz_core::RenameEntity;
use archviz_core::Uuid;
use eframe::egui;

/// What the box says while the item has no name of its own. Not the type's
/// name: the Type row below already draws that.
const AS_TYPE: &str = "as its type";

impl App {
    pub(super) fn equipment_name(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(o) = doc.occurrences.get(&id) else {
            return;
        };
        let own = o.name.clone().unwrap_or_default();
        let key = format!("{id}/name");
        let mut entered = None;
        egui::Grid::new("equipment-name")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Name");
                let shown = (own.as_str(), AS_TYPE);
                entered = text_field(ui, &mut self.typed, &key, shown, &|_| Ok(())).0;
                ui.end_row();
            });
        let Some(entered) = entered else {
            return;
        };
        let name = Some(entered.trim().to_string()).filter(|n| !n.is_empty());
        if name == o.name {
            self.typed.remove(&key);
            return;
        }
        let what = format!("Rename {}", o.label);
        if self.refused_by_pending(&what) {
            return;
        }
        self.typed.remove(&key);
        let action = Action::RenameEntity(RenameEntity { entity: id, name });
        self.propose_actions(&what, vec![action]);
    }
}
