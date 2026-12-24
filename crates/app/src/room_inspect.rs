//! The Inspect tab of a selected space, slab or ceiling, laid out as the wall
//! is (T-333r, DEC-60 (4)): a header, Geometry as rows of label, field and
//! tag (each proposes SetSpace, SetSlab or SetCeiling on Enter, the other
//! fields left alone), the materials, the Operators row, and the buttons:
//! Create floor and Create ceiling where one is lacking (T-607), Shed roof
//! and Select roof for a space, and Delete.

use crate::App;
use crate::info_ui::entity_id;
use crate::inspect_rows::COORDINATE;
use crate::inspect_rows::LENGTH;
use crate::inspect_rows::Parser;
use crate::inspect_rows::derived_tag;
use crate::inspect_rows::header;
use crate::inspect_rows::tag_cell;
use crate::inspect_rows::text_field;
use crate::roof;
use crate::room;
use crate::room_parts;
use crate::scene::Entity;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Sourced;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

/// The typed-text key of the field `name` of the element `id`.
pub(crate) fn typed_key(id: Uuid, name: &str) -> String {
    format!("{id}/{name}")
}

/// A field for a length whose typed text, as typed, is returned on Enter: the
/// edit builders parse it again, so an off-grid value keeps every digit.
fn length_text(
    ui: &mut egui::Ui,
    typed: &mut std::collections::BTreeMap<String, String>,
    key: &str,
    shown: &str,
    (parse, unit): (Parser, archviz_core::ProjectUnit),
) -> (Option<String>, Option<String>) {
    text_field(ui, typed, key, (shown, ""), &|text| {
        parse(text, unit).map(|_| ())
    })
}

/// The bold title and the line beside it.
fn title_and_line(doc: &Document, entity: Entity) -> Option<(String, String)> {
    let storey = |id: &Uuid| doc.storeys.get(id).map_or("", |s| s.name.as_str());
    match entity {
        Entity::Space(id) => {
            let s = doc.spaces.get(&id)?;
            Some((s.name.clone(), format!("Space, {}", storey(&s.storey))))
        }
        Entity::Slab(id) => {
            let s = doc.slabs.get(&id)?;
            Some(("Slab".to_string(), format!("Slab, {}", storey(&s.storey))))
        }
        Entity::Ceiling(id) => {
            let c = doc.ceilings.get(&id)?;
            Some((
                "Ceiling".to_string(),
                format!("Ceiling, {}", storey(&c.storey)),
            ))
        }
        _ => None,
    }
}

impl App {
    /// The whole Inspect section of the selected space, slab or ceiling.
    pub(crate) fn room_inspect(&mut self, ui: &mut egui::Ui, entity: Entity) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some((title, line)) = title_and_line(&doc, entity) else {
            return;
        };
        let id = entity_id(entity);
        header(ui, &title, &line);
        match entity {
            Entity::Space(_) => self.space_geometry(ui, &doc, id),
            _ => self.surface_geometry(ui, &doc, entity),
        }
        self.material_boxes(ui);
        self.operators_row(ui, &doc, id);
        self.room_buttons(ui, &doc, entity);
    }

    /// Geometry of a space: Name, Seed X and Seed Y.
    fn space_geometry(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(space) = doc.spaces.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        let mut asked: Option<(usize, String)> = None;
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("space-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Name");
                let (entered, _) = text_field(
                    ui,
                    &mut self.typed,
                    &typed_key(id, "name"),
                    (&space.name, ""),
                    &|_| Ok(()),
                );
                if let Some(text) = entered {
                    asked = Some((0, text));
                }
                ui.end_row();
                for (at, label, key, value) in [
                    (1, "Seed X", "seed-x", space.seed.x),
                    (2, "Seed Y", "seed-y", space.seed.y),
                ] {
                    ui.label(label);
                    let (entered, warning) = length_text(
                        ui,
                        &mut self.typed,
                        &typed_key(id, key),
                        &format_length(value),
                        (COORDINATE, unit),
                    );
                    if let Some(text) = entered {
                        asked = Some((at, text));
                    }
                    tag_cell(ui, "stated", warning);
                    ui.end_row();
                }
            });
        let Some((at, text)) = asked else {
            return;
        };
        let mut boxes: [String; 3] = Default::default();
        boxes[at] = text;
        let built = room::space_action(id, space.seed, &boxes, unit);
        let what = format!("Edit space {}", space.name);
        self.propose_room_edit(id, &what, built, &["name", "seed-x", "seed-y"]);
    }

    /// Geometry of a slab or a ceiling: Thickness and Elevation.
    fn surface_geometry(&mut self, ui: &mut egui::Ui, doc: &Document, entity: Entity) {
        let id = entity_id(entity);
        let (kind, thickness, elevation) = match entity {
            Entity::Slab(_) => match doc.slabs.get(&id) {
                Some(s) => ("slab", s.thickness.clone(), s.elevation.clone()),
                None => return,
            },
            _ => {
                let Some(c) = doc.ceilings.get(&id) else {
                    return;
                };
                match doc.ceiling_elevation(c) {
                    Some(e) => ("ceiling", c.thickness.clone(), e),
                    None => return,
                }
            }
        };
        let unit = doc.project.default_unit;
        let mut asked: Option<(usize, String)> = None;
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("surface-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                let rows: [(usize, &str, &str, &Sourced<Length>, Parser); 2] = [
                    (0, "Thickness", "thickness", &thickness, LENGTH),
                    (1, "Elevation", "elevation", &elevation, COORDINATE),
                ];
                for (at, label, key, value, parse) in rows {
                    ui.label(label);
                    let (entered, warning) = length_text(
                        ui,
                        &mut self.typed,
                        &typed_key(id, key),
                        &format_length(value.value),
                        (parse, unit),
                    );
                    if let Some(text) = entered {
                        asked = Some((at, text));
                    }
                    tag_cell(ui, derived_tag(value.source), warning);
                    ui.end_row();
                }
            });
        let Some((at, text)) = asked else {
            return;
        };
        let mut boxes: [String; 3] = Default::default();
        boxes[at] = text;
        let built = room::surface_action(entity, &boxes, unit);
        self.propose_room_edit(
            id,
            &format!("Edit {kind}"),
            built,
            &["thickness", "elevation"],
        );
    }

    /// Proposes `built` as `what` (nothing for a blank field, a message for
    /// text that does not read) and drops what was typed in `keys`.
    fn propose_room_edit(
        &mut self,
        id: Uuid,
        what: &str,
        built: Result<Option<archviz_core::Action>, String>,
        keys: &[&str],
    ) {
        match built {
            Ok(Some(action)) => {
                if self.refused_by_pending(what) {
                    return;
                }
                for key in keys {
                    self.typed.remove(&typed_key(id, key));
                }
                self.propose_actions(what, vec![action]);
            }
            Ok(None) => {
                for key in keys {
                    self.typed.remove(&typed_key(id, key));
                }
            }
            Err(e) => self.refuse(format!("{what}: {e}")),
        }
    }

    /// What Delete removes with a space, Create floor and Create ceiling
    /// where one is lacking, Shed roof and Select roof for a space, and
    /// Delete.
    fn room_buttons(&mut self, ui: &mut egui::Ui, doc: &Document, entity: Entity) {
        let id = entity_id(entity);
        ui.add_space(8.0);
        // What Delete removes with a space (T-247), as the status line says.
        if let (Entity::Space(_), Some((version, of, text)), Some(session)) =
            (entity, &self.delete_preview, &self.session)
            && *version == session.version()
            && *of == entity
        {
            ui.label(text);
        }
        let over = match entity {
            Entity::Space(space) => self.roof_over(doc, space),
            _ => None,
        };
        let offers = room_parts::offers(doc, entity);
        let mut part = None;
        let (mut shed, mut select, mut delete) = (false, false, false);
        ui.horizontal_wrapped(|ui| {
            part = room_parts::buttons(ui, &offers);
            if matches!(entity, Entity::Space(_)) && self.roof.is_none() {
                shed = ui
                    .button("Shed roof")
                    .on_hover_text("Open the form that proposes a shed roof over this space")
                    .clicked();
                // The roof over the room, without click cycling (T-249).
                select = over.is_some()
                    && ui
                        .button("Select roof")
                        .on_hover_text("Select the roof over this space")
                        .clicked();
            }
            delete = ui
                .button("Delete")
                .on_hover_text("Propose removing this and what depends on it")
                .clicked();
        });
        if let Some((part, space)) = part {
            self.create_part(doc, part, space);
        } else if delete {
            self.delete(id);
        } else if shed && let Entity::Space(space) = entity {
            self.roof = Some(roof::Draft::new(space));
        } else if let (true, Some(over)) = (select, over) {
            self.plan.selected = Some(over);
        }
    }
}

#[cfg(test)]
mod tests;
