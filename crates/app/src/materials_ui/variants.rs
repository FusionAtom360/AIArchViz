//! The variant selector of a material slot, or the ticks that make one. A
//! wall has one for each face (T-584).

use std::collections::BTreeSet;

use super::Ask;
use super::name_of;
use crate::material_popup;
use archviz_core::{
    Action, Document, SetVariantSelection, SetVariantSlot, Uuid, VariantKind, WallSide,
};
use eframe::egui;

/// The variant selector of `owner`'s material slot on `face`; no face is the
/// whole of anything but a wall.
pub(super) fn variants(
    ui: &mut egui::Ui,
    swatches: &mut material_popup::State,
    doc: &Document,
    list: &[(Uuid, String)],
    (owner, face): (Uuid, Option<WallSide>),
    offered: &mut BTreeSet<Uuid>,
    ask: &mut Option<Ask>,
) {
    let (title, of) = match face {
        None => ("Material options", "material"),
        Some(WallSide::Left) => ("Left face options", "left face"),
        Some(WallSide::Right) => ("Right face options", "right face"),
    };
    let slot = doc
        .variant_slots
        .iter()
        .find(|(_, s)| s.owner == owner && s.kind == VariantKind::Material && s.face == face);
    let change = |slot, options: Vec<Uuid>| {
        Box::new(Action::SetVariantSlot(SetVariantSlot {
            slot,
            kind: VariantKind::Material,
            face,
            owner,
            selected: options.first().copied(),
            options,
        }))
    };
    let Some((id, slot)) = slot else {
        egui::CollapsingHeader::new(title)
            .id_salt(title)
            .show(ui, |ui| {
                ui.label("Tick two or more materials the viewer can switch between.");
                for (id, name) in list {
                    let mut ticked = offered.contains(id);
                    let changed = ui.horizontal(|ui| {
                        swatches.thumbnail(ui, doc, *id);
                        ui.checkbox(&mut ticked, format!("Offer {name}")).changed()
                    });
                    if changed.inner {
                        if ticked {
                            offered.insert(*id);
                        } else {
                            offered.remove(id);
                        }
                    }
                }
                let add = egui::Button::new(format!("Add {of} options"));
                if ui.add_enabled(offered.len() >= 2, add).clicked() {
                    let options = list
                        .iter()
                        .filter_map(|(id, _)| offered.contains(id).then_some(*id))
                        .collect();
                    *ask = Some(Ask::Propose(title.to_string(), change(None, options)));
                }
            });
        return;
    };
    ui.label(format!("{title}:"));
    for option in &slot.options {
        let shown = slot.selected == *option;
        let text = format!("Show {}", name_of(list, *option));
        let picked = ui.horizontal(|ui| {
            swatches.thumbnail(ui, doc, *option);
            ui.radio(shown, text).clicked()
        });
        if picked.inner && !shown {
            let action = Action::SetVariantSelection(SetVariantSelection {
                slot: *id,
                selected: *option,
            });
            *ask = Some(Ask::Propose(
                "Material option".to_string(),
                Box::new(action),
            ));
        }
    }
    let remove = format!("Remove {of} options");
    if ui.button(&remove).clicked() {
        *ask = Some(Ask::Propose(remove, change(Some(*id), Vec::new())));
    }
}
