//! Materials and variants of the selected wall, space, slab, ceiling or roof
//! (T-510b; spec 6, 10.1, 12.3; DEC-50): material pickers, a form for a new
//! Proxy material and the variant selector, each proposing through the
//! review panel. The pickers are the popup of `material_popup` (T-572).

use std::collections::BTreeSet;

use crate::App;
use crate::info_ui::entity_id;
use crate::material_popup::{self, Picked};
use crate::scene::Entity;
use crate::texture_import_ui;
use archviz_core::{
    Action, Command, CreateMaterial, Document, ProxyValues, SetRoof, SetSpace, SetVariantSelection,
    SetVariantSlot, SetWallLayers, Uuid, VariantKind, catalog_materials,
};
use eframe::egui;

/// What the material panel holds between frames.
#[derive(Debug, Default)]
pub(crate) struct Panel {
    /// The entity the form and the ticks belong to.
    owner: Option<Uuid>,
    /// The new material being typed, if the form is open.
    pub(crate) new: Option<NewMaterial>,
    /// The texture folder being described, if that form is open (T-513b).
    pub(crate) import: Option<texture_import_ui::Form>,
    /// The materials ticked as options of a new variant slot.
    offered: BTreeSet<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewMaterial {
    /// What the material is for.
    target: Target,
    pub(crate) name: String,
    /// sRGB.
    pub(crate) color: [u8; 3],
    /// Thousandths.
    pub(crate) roughness: u16,
    /// Thousandths.
    pub(crate) metallic: u16,
}

impl NewMaterial {
    fn for_target(target: Target) -> NewMaterial {
        let default = ProxyValues::default();
        NewMaterial {
            target,
            name: String::new(),
            color: default.base_color,
            roughness: default.roughness.into(),
            metallic: default.metallic.into(),
        }
    }
}

/// A place a picked material goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Layer {
        wall: Uuid,
        index: usize,
    },
    Floor {
        space: Uuid,
    },
    Ceiling {
        space: Uuid,
    },
    Roof {
        roof: Uuid,
    },
    /// Nowhere: a material imported from the Library window is added to
    /// the library and used by nothing yet (T-333f).
    Library,
}

/// The roof slot the app sets (DEC-50).
const ROOF_SLOT: &str = "roof";

/// What a frame of the panel asks for.
enum Ask {
    /// An action to propose, with what to call it.
    Propose(String, Box<Action>),
    /// The form for a new material.
    New(Target),
    /// The form for a folder of textures.
    Import(Target),
    /// The sources' libraries.
    Online,
}

/// The project's materials and the catalog's, by name.
fn materials(doc: &Document) -> Vec<(Uuid, String)> {
    let mut out: Vec<(Uuid, String)> = doc
        .materials
        .iter()
        .map(|(id, m)| (*id, m.name.clone()))
        .collect();
    for (id, name) in catalog_materials(doc.project.id) {
        if !doc.materials.contains_key(&id) {
            out.push((id, name.to_string()));
        }
    }
    out.sort_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
    out
}

fn name_of(list: &[(Uuid, String)], id: Uuid) -> String {
    list.iter()
        .find(|(m, _)| *m == id)
        .map_or_else(|| "?".to_string(), |(_, name)| name.clone())
}

/// The command that puts `material` on `target`; None takes it off, which a
/// wall layer does not allow.
pub(crate) fn assign(doc: &Document, target: Target, material: Option<Uuid>) -> Option<Action> {
    match target {
        Target::Layer { wall, index } => {
            let w = doc.walls.get(&wall)?;
            let mut layers = doc.layer_sets.get(&w.layer_set)?.layers.clone();
            layers.get_mut(index)?.material = material?;
            Some(Action::SetWallLayers(SetWallLayers {
                wall,
                layers,
                left_extent: w.left_extent.clone(),
            }))
        }
        Target::Floor { space } | Target::Ceiling { space } => {
            let mut finishes = doc.spaces.get(&space)?.finishes.clone();
            if matches!(target, Target::Floor { .. }) {
                finishes.floor = material;
            } else {
                finishes.ceiling = material;
            }
            Some(Action::SetSpace(SetSpace {
                space,
                name: None,
                seed: None,
                finishes: Some(finishes),
            }))
        }
        Target::Roof { roof } => {
            let mut slots = doc.roofs.get(&roof)?.material_slots.clone();
            match material {
                Some(m) => slots.insert(ROOF_SLOT.to_string(), m),
                None => slots.remove(ROOF_SLOT),
            };
            Some(Action::SetRoof(SetRoof {
                roof,
                high_edge_height: None,
                low_edge_height: None,
                pitch: None,
                overhang: None,
                thickness: None,
                fascia_depth: None,
                material_slots: Some(slots),
            }))
        }
        Target::Library => None,
    }
}

/// The material field of one target.
fn picker(
    ui: &mut egui::Ui,
    swatches: &mut material_popup::State,
    doc: &Document,
    label: &str,
    target: Target,
    current: Option<Uuid>,
    ask: &mut Option<Ask>,
) {
    picker_hinted(ui, swatches, doc, (label, ""), target, current, ask);
}

/// `picker` with a tooltip on its label.
fn picker_hinted(
    ui: &mut egui::Ui,
    swatches: &mut material_popup::State,
    doc: &Document,
    (label, hint): (&str, &str),
    target: Target,
    current: Option<Uuid>,
    ask: &mut Option<Ask>,
) {
    ui.horizontal(|ui| {
        let caption = ui.label(label);
        if !hint.is_empty() {
            caption.on_hover_text(hint);
        }
        let field = material_popup::Field {
            salt: label,
            current,
            blank: "None",
            // A wall layer always has a material.
            none: (!matches!(target, Target::Layer { .. })).then_some("None"),
            project_only: false,
            footer: true,
        };
        let actions = |m| assign(doc, target, m).into_iter().collect();
        match swatches.field(ui, doc, &field, &actions) {
            Some(Picked::Choice(chosen)) if chosen != current => {
                if let Some(action) = assign(doc, target, chosen) {
                    *ask = Some(Ask::Propose(label.to_string(), Box::new(action)));
                }
            }
            Some(Picked::New) => *ask = Some(Ask::New(target)),
            Some(Picked::Import) => *ask = Some(Ask::Import(target)),
            Some(Picked::Online) => *ask = Some(Ask::Online),
            Some(Picked::Choice(_)) | None => {}
        }
    });
}

/// The variant selector of `owner`'s material slot, or the ticks that make
/// one.
fn variants(
    ui: &mut egui::Ui,
    swatches: &mut material_popup::State,
    doc: &Document,
    list: &[(Uuid, String)],
    owner: Uuid,
    offered: &mut BTreeSet<Uuid>,
    ask: &mut Option<Ask>,
) {
    let slot = doc
        .variant_slots
        .iter()
        .find(|(_, s)| s.owner == owner && s.kind == VariantKind::Material);
    let Some((id, slot)) = slot else {
        egui::CollapsingHeader::new("Material options")
            .id_salt("material-options")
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
                let add = egui::Button::new("Add material options");
                if ui.add_enabled(offered.len() >= 2, add).clicked() {
                    let options: Vec<Uuid> = list
                        .iter()
                        .filter_map(|(id, _)| offered.contains(id).then_some(*id))
                        .collect();
                    let action = Action::SetVariantSlot(SetVariantSlot {
                        slot: None,
                        kind: VariantKind::Material,
                        owner,
                        selected: options.first().copied(),
                        options,
                    });
                    *ask = Some(Ask::Propose(
                        "Material options".to_string(),
                        Box::new(action),
                    ));
                }
            });
        return;
    };
    ui.label("Material options:");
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
    if ui.button("Remove material options").clicked() {
        let action = Action::SetVariantSlot(SetVariantSlot {
            slot: Some(*id),
            kind: VariantKind::Material,
            owner,
            options: Vec::new(),
            selected: None,
        });
        *ask = Some(Ask::Propose(
            "Remove material options".to_string(),
            Box::new(action),
        ));
    }
}

/// The new material form; true when "Create and use" is clicked.
fn form(ui: &mut egui::Ui, new: &mut NewMaterial, cancel: &mut bool) -> bool {
    let mut create = false;
    ui.group(|ui| {
        ui.strong("New material");
        ui.horizontal(|ui| {
            ui.label("Name");
            crate::widgets::name_box(ui, &mut new.name);
        });
        ui.horizontal(|ui| {
            ui.label("Base color");
            ui.color_edit_button_srgb(&mut new.color);
        });
        for (label, value) in [
            ("Roughness (0 to 1000)", &mut new.roughness),
            ("Metallic (0 to 1000)", &mut new.metallic),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(egui::DragValue::new(value).range(0..=1000));
            });
        }
        ui.horizontal(|ui| {
            create = ui.button("Create and use").clicked();
            *cancel = ui.button("Cancel").clicked();
        });
    });
    create
}

impl App {
    /// For a selected wall, space, slab, ceiling or roof: its material
    /// pickers and variant selector. Each change is a proposal.
    pub(crate) fn material_boxes(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(entity)) = (&self.session, self.plan.selected) else {
            return;
        };
        if matches!(
            entity,
            Entity::Wall(_) | Entity::Opening(_) | Entity::Occurrence(_) | Entity::Feature(_)
        ) {
            return;
        }
        let doc = session.document();
        let id = entity_id(entity);
        if self.materials.owner != Some(id) {
            self.materials = Panel {
                owner: Some(id),
                ..Panel::default()
            };
        }
        let list = materials(&doc);
        let mut ask = None;
        crate::widgets::section(ui, "Materials");
        match entity {
            Entity::Space(space) => {
                if let Some(finishes) = doc.spaces.get(&space).map(|s| &s.finishes) {
                    for (label, target, now) in [
                        ("Floor finish", Target::Floor { space }, finishes.floor),
                        (
                            "Ceiling finish",
                            Target::Ceiling { space },
                            finishes.ceiling,
                        ),
                    ] {
                        let swatches = &mut self.swatches;
                        picker(ui, swatches, &doc, label, target, now, &mut ask);
                    }
                }
            }
            Entity::Roof(roof) => {
                if let Some(r) = doc.roofs.get(&roof) {
                    let now = r.material_slots.get(ROOF_SLOT).copied();
                    let target = Target::Roof { roof };
                    let swatches = &mut self.swatches;
                    picker(ui, swatches, &doc, "Roof material", target, now, &mut ask);
                }
            }
            Entity::Slab(_) => {
                ui.label("The floor finish is set on the room.");
            }
            Entity::Ceiling(_) => {
                ui.label("The ceiling finish is set on the room.");
            }
            Entity::Wall(_) | Entity::Opening(_) | Entity::Occurrence(_) | Entity::Feature(_) => {}
        }
        let with_variants = !matches!(entity, Entity::Space(_));
        self.material_tail(ui, &doc, id, &list, ask, with_variants);
    }

    /// What follows the pickers of an element: its variant selector (if
    /// `with_variants`), the new material form, and what the pickers asked.
    fn material_tail(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        id: Uuid,
        list: &[(Uuid, String)],
        mut ask: Option<Ask>,
        with_variants: bool,
    ) {
        if with_variants {
            let offered = &mut self.materials.offered;
            variants(ui, &mut self.swatches, doc, list, id, offered, &mut ask);
        }
        let (mut create, mut cancel) = (false, false);
        if let Some(new) = &mut self.materials.new {
            create = form(ui, new, &mut cancel);
        }
        self.answer(ask);
        if cancel {
            self.materials.new = None;
        }
        if create {
            self.create_material_and_use(doc);
        }
    }

    /// Does what a picker asked: propose, or open a form.
    fn answer(&mut self, ask: Option<Ask>) {
        match ask {
            Some(Ask::Propose(what, action)) => self.propose_actions(&what, vec![*action]),
            Some(Ask::New(target)) => {
                self.materials.new = Some(NewMaterial::for_target(target));
            }
            Some(Ask::Import(target)) => {
                self.open_import(crate::import_ui::Kind::Folder(target));
            }
            Some(Ask::Online) => {
                self.browser.online.media = archviz_cli::sources::Media::Material;
                self.import_ui.library.tab = crate::import_ui::LibraryTab::Online;
                self.import_ui.library.open = true;
            }
            None => {}
        }
    }

    /// CreateMaterial and the command that uses it, as one proposal.
    fn create_material_and_use(&mut self, doc: &Document) {
        let what = "New material";
        if self.refused_by_pending(what) {
            return;
        }
        let (Some(session), Some(new)) = (&self.session, &self.materials.new) else {
            return;
        };
        let name = new.name.trim().to_string();
        if name.is_empty() {
            self.message = format!("{what}: type a name.");
            return;
        }
        let Some(proxy) = ProxyValues::new(new.color, new.roughness, new.metallic) else {
            self.message = format!("{what}: roughness and metallic are 0 to 1000.");
            return;
        };
        let (create_id, create_key) = session.ids();
        // The id CreateMaterial gives its material.
        let material = Uuid::derive(create_key, "command", "0");
        let Some(action) = assign(doc, new.target, Some(material)) else {
            self.message = format!("{what}: what it was for is gone.");
            return;
        };
        let (use_id, use_key) = session.ids();
        let create = Command {
            id: create_id,
            idempotency_key: create_key,
            action: Action::CreateMaterial(CreateMaterial {
                name,
                tile_size: None,
                proxy: Some(proxy),
                properties: Default::default(),
            }),
        };
        let apply = Command {
            id: use_id,
            idempotency_key: use_key,
            action,
        };
        // True when it waits for review and when it committed at once.
        if self.propose(what, vec![create, apply]) {
            self.materials.new = None;
        }
    }
}

mod wall;

#[cfg(test)]
mod golden_tests;
#[cfg(test)]
pub(crate) mod tests;
