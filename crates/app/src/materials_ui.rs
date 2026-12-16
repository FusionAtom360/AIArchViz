//! Materials and variants of the selected wall, space, slab, ceiling or roof
//! (T-510b; spec 6, 10.1, 12.3; DEC-50): material pickers, a form for a new
//! Proxy material and the variant selector, each proposing through the
//! review panel.

use std::collections::BTreeSet;

use crate::App;
use crate::info_ui::entity_id;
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
    Layer { wall: Uuid, index: usize },
    Floor { space: Uuid },
    Ceiling { space: Uuid },
    Roof { roof: Uuid },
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
    }
}

/// A combo box over the materials for one target.
fn picker(
    ui: &mut egui::Ui,
    doc: &Document,
    list: &[(Uuid, String)],
    label: &str,
    target: Target,
    current: Option<Uuid>,
    ask: &mut Option<Ask>,
) {
    // A wall layer always has a material.
    let can_clear = !matches!(target, Target::Layer { .. });
    ui.horizontal(|ui| {
        ui.label(label);
        let selected = current.map_or_else(|| "None".to_string(), |id| name_of(list, id));
        egui::ComboBox::from_id_salt(("material", label))
            .selected_text(selected)
            .show_ui(ui, |ui| {
                let mut chosen = None;
                if can_clear && ui.selectable_label(current.is_none(), "None").clicked() {
                    chosen = Some(None);
                }
                for (id, name) in list {
                    if ui.selectable_label(current == Some(*id), name).clicked() {
                        chosen = Some(Some(*id));
                    }
                }
                if let Some(chosen) = chosen.filter(|c| *c != current)
                    && let Some(action) = assign(doc, target, chosen)
                {
                    *ask = Some(Ask::Propose(label.to_string(), Box::new(action)));
                }
                if ui.selectable_label(false, "New material…").clicked() {
                    *ask = Some(Ask::New(target));
                }
                if ui
                    .selectable_label(false, "Import texture folder…")
                    .clicked()
                {
                    *ask = Some(Ask::Import(target));
                }
            });
    });
}

/// The variant selector of `owner`'s material slot, or the ticks that make
/// one.
fn variants(
    ui: &mut egui::Ui,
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
                    if ui.checkbox(&mut ticked, format!("Offer {name}")).changed() {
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
        if ui.radio(shown, text).clicked() && !shown {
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
            ui.text_edit_singleline(&mut new.name);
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
        if matches!(entity, Entity::Opening(_) | Entity::Occurrence(_)) {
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
        ui.separator();
        ui.strong("Materials");
        match entity {
            Entity::Wall(wall) => {
                let layers = doc
                    .walls
                    .get(&wall)
                    .and_then(|w| doc.layer_sets.get(&w.layer_set))
                    .map(|s| s.layers.as_slice())
                    .unwrap_or_default();
                for (index, layer) in layers.iter().enumerate() {
                    let core = if layer.core { " (core)" } else { "" };
                    let label = format!("Layer {}{core}", index + 1);
                    let target = Target::Layer { wall, index };
                    let now = Some(layer.material);
                    picker(ui, &doc, &list, &label, target, now, &mut ask);
                }
            }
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
                        picker(ui, &doc, &list, label, target, now, &mut ask);
                    }
                }
            }
            Entity::Roof(roof) => {
                if let Some(r) = doc.roofs.get(&roof) {
                    let now = r.material_slots.get(ROOF_SLOT).copied();
                    let target = Target::Roof { roof };
                    picker(ui, &doc, &list, "Roof material", target, now, &mut ask);
                }
            }
            Entity::Slab(_) => {
                ui.label("The floor finish is set on the room.");
            }
            Entity::Ceiling(_) => {
                ui.label("The ceiling finish is set on the room.");
            }
            Entity::Opening(_) | Entity::Occurrence(_) => {}
        }
        if !matches!(entity, Entity::Space(_)) {
            variants(ui, &doc, &list, id, &mut self.materials.offered, &mut ask);
        }
        let (mut create, mut cancel) = (false, false);
        if let Some(new) = &mut self.materials.new {
            create = form(ui, new, &mut cancel);
        }
        match ask {
            Some(Ask::Propose(what, action)) => self.propose_actions(&what, vec![*action]),
            Some(Ask::New(target)) => {
                self.materials.new = Some(NewMaterial::for_target(target));
                self.materials.import = None;
            }
            Some(Ask::Import(target)) => {
                self.materials.import = Some(texture_import_ui::Form::for_target(target));
                self.materials.new = None;
            }
            None => {}
        }
        let (mut import, mut dropped) = (false, false);
        let converting = self.texture_job.is_some();
        if let Some(f) = &mut self.materials.import {
            import = texture_import_ui::form(ui, f, converting, &mut dropped);
        }
        if dropped {
            self.materials.import = None;
            // What is still converting is not proposed.
            self.texture_job = None;
        }
        if import {
            self.start_texture_import(ui.ctx());
        }
        if cancel {
            self.materials.new = None;
        }
        if create {
            self.create_material_and_use(&doc);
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
        self.propose(what, vec![create, apply]);
        if self.pending.is_some() {
            self.materials.new = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::model3d::{Item, Model};
    use crate::scene::Entity;
    use crate::session::Session;
    use crate::test_support::{
        click_on, confirm_offscreen, context, document, texts, under_review,
    };
    use archviz_cli::ExportFormat;
    use archviz_core::{
        Action, Boundary, CreateCeiling, CreateRoof, CreateSlab, CreateSpace, Direction, Length,
        Point, Source, Sourced, Uuid, catalog_materials,
    };
    use eframe::egui::Context;

    const FT: i64 = 304_800_000;

    fn open(tag: &str) -> (Context, App) {
        let ctx = context();
        let mut app = App::new();
        let dir = crate::session::dimension_tests::bare_room(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        (ctx, app)
    }

    fn commit(app: &mut App, what: &str, action: Action) {
        app.propose_actions(what, vec![action]);
        confirm_offscreen(app);
    }

    fn select(ctx: &Context, app: &mut App, entity: Entity) {
        app.plan.selected = Some(entity);
        let _ = texts(ctx, app);
    }

    fn first_wall(app: &App) -> Uuid {
        let doc = document(app);
        *doc.walls.keys().next().unwrap_or_else(|| panic!("a wall"))
    }

    /// The colors the 3D view gives element `id`, each once.
    fn colors(app: &App, id: Uuid) -> std::collections::BTreeSet<Option<[u8; 3]>> {
        let model = Model::build(&document(app)).unwrap_or_else(|e| panic!("{e}"));
        let item: &Item = model
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("no item"));
        assert_eq!(item.colors.len(), item.triangles.len());
        item.colors.iter().copied().collect()
    }

    fn scene_json(app: &mut App, tag: &str) -> serde_json::Value {
        let folder = std::env::temp_dir().join(format!("archviz-app-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
        app.export_to(ExportFormat::ScenePackage, &folder);
        let mut found = None;
        let mut dirs = vec![folder];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{e}")) {
                let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.ends_with("scene.json") {
                    found = std::fs::read(&path).ok();
                }
            }
        }
        let bytes = found.unwrap_or_else(|| panic!("no scene.json: {}", app.message));
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Done when 1: a new Proxy material given to a wall layer in the app
    /// appears on that wall in the 3D view and in the Scene Package.
    #[test]
    fn a_new_proxy_material_on_a_wall_layer_shows_in_3d_and_the_package() {
        let (ctx, mut app) = open("mat-new");
        let wall = first_wall(&app);
        select(&ctx, &mut app, Entity::Wall(wall));
        click_on(&ctx, &mut app, "Gypsum board");
        click_on(&ctx, &mut app, "New material…");
        let form = app
            .materials
            .new
            .as_mut()
            .unwrap_or_else(|| panic!("no form"));
        form.name = "Teal".to_string();
        form.color = [10, 120, 130];
        form.roughness = 300;
        form.metallic = 50;
        click_on(&ctx, &mut app, "Create and use");
        let (echo, _, _) = under_review(&app);
        assert!(echo.iter().any(|l| l.contains("\"Teal\"")), "{echo:?}");
        confirm_offscreen(&mut app);

        let doc = document(&app);
        let (teal, material) = doc
            .materials
            .iter()
            .find(|(_, m)| m.name == "Teal")
            .unwrap_or_else(|| panic!("no Teal"));
        assert_eq!(material.proxy.base_color, [10, 120, 130]);
        assert_eq!(u16::from(material.proxy.roughness), 300);
        assert_eq!(u16::from(material.proxy.metallic), 50);
        let set = &doc.layer_sets[&doc.walls[&wall].layer_set];
        assert_eq!(set.layers[0].material, *teal);
        assert!(colors(&app, wall).contains(&Some([10, 120, 130])));

        let scene = scene_json(&mut app, "mat-new-out");
        let id = teal.to_string();
        let element = scene["elements"]
            .as_array()
            .and_then(|a| a.iter().find(|e| e["id"] == wall.to_string()))
            .unwrap_or_else(|| panic!("no wall in scene.json"));
        assert_eq!(element["material_slots"]["left"], id);
        let row = scene["materials"]
            .as_array()
            .and_then(|a| a.iter().find(|m| m["id"] == id))
            .unwrap_or_else(|| panic!("no material row"));
        assert_eq!(row["name"], "Teal");
        assert_eq!(row["base_color"], serde_json::json!([10, 120, 130]));
    }

    #[test]
    fn a_new_material_without_a_name_proposes_nothing() {
        let (ctx, mut app) = open("mat-noname");
        let wall = first_wall(&app);
        select(&ctx, &mut app, Entity::Wall(wall));
        click_on(&ctx, &mut app, "Gypsum board");
        click_on(&ctx, &mut app, "New material…");
        click_on(&ctx, &mut app, "Create and use");
        assert!(app.pending.is_none());
        assert!(app.message.contains("name"), "{}", app.message);
    }

    /// Done when 2: the variant selector changes the selected option of a
    /// slot through the review panel, and the 3D view follows it.
    #[test]
    fn the_variant_selector_changes_the_selected_option_through_review() {
        let (ctx, mut app) = open("mat-variant");
        let wall = first_wall(&app);
        select(&ctx, &mut app, Entity::Wall(wall));
        let [(gypsum, _), (stud, _)] = catalog_materials(document(&app).project.id);
        click_on(&ctx, &mut app, "Material options");
        click_on(&ctx, &mut app, "Offer Gypsum board");
        click_on(&ctx, &mut app, "Offer Wood stud");
        click_on(&ctx, &mut app, "Add material options");
        confirm_offscreen(&mut app);
        let doc = document(&app);
        let (id, slot) = doc
            .variant_slots
            .iter()
            .next()
            .map(|(i, s)| (*i, s.clone()))
            .unwrap_or_else(|| panic!("no slot: {}", app.message));
        assert_eq!(slot.owner, wall);
        assert_eq!(slot.options.len(), 2);
        assert_eq!(slot.selected, slot.options[0]);

        let other = slot.options[1];
        let name = &doc.materials[&other].name;
        click_on(&ctx, &mut app, &format!("Show {name}"));
        // Nothing changes until the review is confirmed.
        assert!(app.pending.is_some(), "{}", app.message);
        assert_eq!(document(&app).variant_slots[&id].selected, slot.selected);
        confirm_offscreen(&mut app);
        let doc = document(&app);
        assert_eq!(doc.variant_slots[&id].selected, other);
        assert!(other == gypsum || other == stud);
        // The selected option covers the whole wall (DEC-50).
        assert_eq!(
            colors(&app, wall),
            [Some(doc.materials[&other].proxy.base_color)].into()
        );

        click_on(&ctx, &mut app, "Remove material options");
        confirm_offscreen(&mut app);
        assert!(document(&app).variant_slots.is_empty());
    }

    /// A space with a slab, a ceiling and a shed roof in the bare room.
    fn furnish(app: &mut App) {
        let doc = document(app);
        let storey = *doc
            .storeys
            .keys()
            .next()
            .unwrap_or_else(|| panic!("storey"));
        commit(
            app,
            "Space",
            Action::CreateSpace(CreateSpace {
                storey,
                name: "Office".into(),
                seed: Point {
                    x: Length::from_nanometers(5 * FT),
                    y: Length::from_nanometers(5 * FT),
                },
                finishes: None,
            }),
        );
        let space = *document(app)
            .spaces
            .keys()
            .next()
            .unwrap_or_else(|| panic!("space: {}", app.message));
        let boundary = Boundary::FromSpace { space };
        // As the app's Add room makes it (DEC-5).
        commit(
            app,
            "Slab",
            Action::CreateSlab(CreateSlab {
                storey,
                boundary: Boundary::FromSpaces {
                    spaces: vec![space],
                },
                thickness: None,
                elevation: None,
            }),
        );
        commit(
            app,
            "Ceiling",
            Action::CreateCeiling(CreateCeiling {
                storey,
                boundary: boundary.clone(),
                thickness: None,
                elevation: None,
            }),
        );
        commit(
            app,
            "Roof",
            Action::CreateRoof(CreateRoof {
                storey,
                footprint: boundary,
                slope_direction: Some(Direction::PosY),
                high_edge_height: Some(Sourced {
                    value: Length::from_nanometers(12 * FT),
                    source: Source::UserStated,
                }),
                low_edge_height: None,
                pitch: None,
                ledger: None,
                overhang: None,
                thickness: None,
                fascia_depth: None,
                material_slots: Default::default(),
            }),
        );
    }

    #[test]
    fn an_existing_rooms_floor_finish_is_picked_and_shows_on_its_slab() {
        let (ctx, mut app) = open("mat-finish");
        furnish(&mut app);
        let doc = document(&app);
        let space = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
        let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
        let [_, (stud, _)] = catalog_materials(doc.project.id);
        select(&ctx, &mut app, Entity::Space(space));
        // The first "None" is the floor finish's.
        click_on(&ctx, &mut app, "None");
        click_on(&ctx, &mut app, "Wood stud");
        confirm_offscreen(&mut app);
        let doc = document(&app);
        assert_eq!(doc.spaces[&space].finishes.floor, Some(stud));
        assert_eq!(doc.spaces[&space].finishes.ceiling, None);
        assert_eq!(
            colors(&app, slab),
            [Some(doc.materials[&stud].proxy.base_color)].into()
        );
    }

    #[test]
    fn an_existing_roofs_material_is_picked_and_shows_on_it() {
        let (ctx, mut app) = open("mat-roof");
        furnish(&mut app);
        let doc = document(&app);
        let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("roof"));
        let [(gypsum, _), _] = catalog_materials(doc.project.id);
        select(&ctx, &mut app, Entity::Roof(roof));
        click_on(&ctx, &mut app, "None");
        click_on(&ctx, &mut app, "Gypsum board");
        confirm_offscreen(&mut app);
        let doc = document(&app);
        assert_eq!(doc.roofs[&roof].material_slots.get("roof"), Some(&gypsum));
        assert_eq!(
            colors(&app, roof),
            [Some(doc.materials[&gypsum].proxy.base_color)].into()
        );
    }
}
