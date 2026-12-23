//! The type of a selected item and its model variants (T-573; spec 12.3):
//! "Type" proposes SetOccurrenceType; "Model variants" proposes the item's
//! model slot and which of its types is shown.

use archviz_core::{
    Action, Document, SetOccurrenceType, SetVariantSelection, SetVariantSlot, Uuid, VariantKind,
};
use eframe::egui;

use crate::App;
use crate::type_popup::{entries, variants};

/// What a click in the two sections asks for.
enum Asked {
    Type(Uuid),
    /// The options the slot should hold, and the one shown.
    Offer(Vec<Uuid>, Uuid),
    Show(Uuid),
}

impl App {
    /// The "Type" row of item `id`.
    pub(super) fn equipment_type(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(o) = doc.occurrences.get(&id) else {
            return;
        };
        let name = doc.element_types.get(&o.element_type).map(|t| &t.name);
        let made = doc.features.values().any(|f| f.children.contains(&id));
        let swatches = &mut self.swatches;
        let picked = ui
            .horizontal(|ui| {
                ui.label("Type");
                if made {
                    ui.label(name.map_or("?", String::as_str))
                        .on_hover_text("An operator made this item: change its fixture there.");
                    return None;
                }
                swatches.type_field(
                    ui,
                    "item-type",
                    Some(o.element_type),
                    (name.map(String::as_str), "?"),
                    &|recent| entries::types(doc, recent, true, &|_, _| None),
                )
            })
            .inner;
        if let Some(to) = picked.filter(|to| *to != o.element_type) {
            self.propose_type_edit(doc, id, Asked::Type(to));
        }
    }

    /// The "Model variants" section of item `id`.
    pub(super) fn equipment_variants(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(o) = doc.occurrences.get(&id) else {
            return;
        };
        let own = o.element_type;
        let Some(own_type) = doc.element_types.get(&own) else {
            return;
        };
        let slot = doc
            .variant_slots
            .values()
            .find(|s| s.kind == VariantKind::Model && s.owner == id);
        let options = slot.map_or_else(|| vec![own], |s| s.options.clone());
        let selected = slot.map_or(own, |s| s.selected);
        crate::widgets::section(ui, "Model variants");
        let mut asked = None;
        if slot.is_some() {
            let list = entries::types(doc, &Default::default(), false, &|_, _| None);
            for option in &options {
                let Some(entry) = list.iter().find(|e| e.id == *option) else {
                    continue;
                };
                ui.horizontal(|ui| {
                    self.swatches.type_thumbnail(ui, entry);
                    let on = *option == selected;
                    if ui.radio(on, &entry.item.name).clicked() && !on {
                        asked = Some(Asked::Show(*option));
                    }
                    if *option != own && ui.small_button("Remove variant").clicked() {
                        let kept = options.iter().copied().filter(|o| o != option).collect();
                        let shown = if on { own } else { selected };
                        asked = Some(Asked::Offer(kept, shown));
                    }
                });
            }
        }
        let session = self.session.as_ref();
        let library = || session.map(|s| s.assets().library).unwrap_or_default();
        let added = self.swatches.type_field(
            ui,
            "variant-type",
            None,
            (None, "Add a variant…"),
            &|recent| {
                let mut list = variants::listed(doc, o, own_type, &library(), recent);
                list.retain(|e| !options.contains(&e.id));
                list
            },
        );
        if let Some(added) = added {
            if let Some(found) = variants::download(doc, added, &library()) {
                let ctx = ui.ctx().clone();
                self.convert_variant(&ctx, Some(id), found);
            } else {
                let mut more = options.clone();
                more.push(added);
                asked = Some(Asked::Offer(more, selected));
            }
        }
        if let Some(asked) = asked {
            self.propose_type_edit(doc, id, asked);
        }
    }

    fn propose_type_edit(&mut self, doc: &Document, id: Uuid, asked: Asked) {
        let Some(o) = doc.occurrences.get(&id) else {
            return;
        };
        let name = |t: Uuid| crate::type_popup::name(doc, t).unwrap_or_default();
        let slot = doc
            .variant_slots
            .iter()
            .find(|(_, s)| s.kind == VariantKind::Model && s.owner == id)
            .map(|(slot, _)| *slot);
        let (what, action) = match asked {
            Asked::Type(to) => (
                format!("Change {} to {}", o.label, name(to)),
                Action::SetOccurrenceType(SetOccurrenceType {
                    occurrence: id,
                    element_type: to,
                }),
            ),
            Asked::Offer(options, selected) => {
                // The item's own type alone is no choice: the slot goes.
                let left = options.len() > 1;
                (
                    format!("Set the model variants of {}", o.label),
                    Action::SetVariantSlot(SetVariantSlot {
                        slot,
                        kind: VariantKind::Model,
                        face: None,
                        owner: id,
                        options: if left { options } else { Vec::new() },
                        selected: left.then_some(selected),
                    }),
                )
            }
            Asked::Show(selected) => {
                let Some(slot) = slot else {
                    return;
                };
                (
                    format!("Show {} on {}", name(selected), o.label),
                    Action::SetVariantSelection(SetVariantSelection { slot, selected }),
                )
            }
        };
        if !self.refused_by_pending(&what) {
            self.propose_with_types(&what, vec![action]);
        }
    }
}
