//! The Inspect tab of a selected roof, laid out as the wall is (T-333r,
//! DEC-60 (4)): a header, Geometry as rows of label, field and tag (each
//! proposes one SetRoof on Enter, the other fields left alone), the slope
//! direction and the ledger as rows that only show what core holds, the
//! materials, the Operators row, and Delete.

use crate::App;
use crate::inspect_rows::derived_tag;
use crate::inspect_rows::header;
use crate::inspect_rows::read_only_row;
use crate::inspect_rows::tag_cell;
use crate::inspect_rows::text_field;
use crate::roof;
use crate::room_parts;
use crate::scene::Entity;
use crate::widgets::direction_label;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::ProjectUnit;
use archviz_core::Roof;
use archviz_core::Sourced;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

/// One editable row: the label, the typed-text key, what the field shows (or
/// its hint when that is empty) and the tag.
struct Field {
    label: &'static str,
    name: &'static str,
    shown: String,
    hint: &'static str,
    tag: &'static str,
}

/// The typed-text key of the box `name` of the roof `id`.
pub(crate) fn typed_key(id: Uuid, name: &str) -> String {
    format!("{id}/roof-{name}")
}

fn length_field(label: &'static str, name: &'static str, l: &Sourced<Length>) -> Field {
    Field {
        label,
        name,
        shown: format_length(l.value),
        hint: "",
        tag: derived_tag(l.source),
    }
}

/// The six editable fields, in the order of `roof::EDIT_BOXES`.
fn fields(roof: &Roof) -> Vec<Field> {
    let unset = |label, name| Field {
        label,
        name,
        shown: String::new(),
        hint: "not set",
        tag: "Not set",
    };
    let low = roof.low_edge_height.as_ref().map_or_else(
        || unset("Low edge", "low edge height"),
        |l| length_field("Low edge", "low edge height", l),
    );
    let pitch = roof.pitch.as_ref().map_or_else(
        || unset("Pitch", "pitch"),
        |p| Field {
            label: "Pitch",
            name: "pitch",
            shown: format!("{}:{}", p.value.rise, p.value.run),
            hint: "",
            tag: derived_tag(p.source),
        },
    );
    let o = &roof.overhang;
    let uniform = [&o.neg_x, &o.pos_y, &o.neg_y]
        .iter()
        .all(|s| s.value == o.pos_x.value && s.source == o.pos_x.source);
    let overhang = if uniform {
        length_field("Overhang", "overhang", &o.pos_x)
    } else {
        Field {
            label: "Overhang",
            name: "overhang",
            shown: String::new(),
            hint: "varies",
            tag: "Mixed",
        }
    };
    vec![
        length_field("High edge", "high edge height", &roof.high_edge_height),
        low,
        pitch,
        overhang,
        length_field("Thickness", "thickness", &roof.thickness),
        length_field("Fascia depth", "fascia depth", &roof.fascia_depth),
    ]
}

/// Whether `text` is something the box `name` can be proposed with: blank, a
/// pitch or a length.
fn accepts(name: &str, text: &str, unit: ProjectUnit) -> Result<(), String> {
    if text.trim().is_empty() {
        Ok(())
    } else if name == "pitch" {
        roof::parse_pitch(text).map(|_| ())
    } else {
        crate::dimension::parse_value(text, unit).map(|_| ())
    }
}

impl App {
    /// The whole Inspect section of the selected roof `id`.
    pub(crate) fn roof_inspect(&mut self, ui: &mut egui::Ui, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(roof) = doc.roofs.get(&id) else {
            return;
        };
        let storey = doc
            .storeys
            .get(&roof.storey)
            .map_or("", |s| s.name.as_str());
        header(ui, "Roof", &format!("Shed roof, {storey}"));
        self.roof_geometry(ui, &doc, id);
        self.material_boxes(ui);
        self.operators_row(ui, &doc, id);
        ui.add_space(8.0);
        let offers = room_parts::offers(&doc, Entity::Roof(id));
        let (mut part, mut delete) = (None, false);
        ui.horizontal_wrapped(|ui| {
            part = room_parts::buttons(ui, &offers);
            delete = ui
                .button("Delete")
                .on_hover_text(
                    "Propose removing this roof; walls that follow it get the storey height",
                )
                .clicked();
        });
        if let Some((part, space)) = part {
            self.create_part(&doc, part, space);
        } else if delete {
            self.delete(id);
        }
    }

    /// Geometry: a field proposes SetRoof of that field alone on Enter (a
    /// blank one proposes nothing); the slope direction and the ledger are
    /// rows that only show what core holds.
    fn roof_geometry(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(roof) = doc.roofs.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        let mut asked: Option<(&'static str, String)> = None;
        let ledger = self.ledger_text(doc, roof);
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("roof-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for field in fields(roof) {
                    ui.label(field.label);
                    let key = typed_key(id, field.name);
                    let (entered, warning) = text_field(
                        ui,
                        &mut self.typed,
                        &key,
                        (&field.shown, field.hint),
                        &|text| accepts(field.name, text, unit),
                    );
                    if let Some(text) = entered {
                        asked = Some((field.name, text));
                    }
                    tag_cell(ui, field.tag, warning);
                    ui.end_row();
                }
                let slope = format!(
                    "Down toward {}",
                    direction_label(roof.slope_direction.value)
                );
                read_only_row(
                    ui,
                    "Slope direction",
                    &slope,
                    derived_tag(roof.slope_direction.source),
                );
                read_only_row(ui, "Ledger", &ledger, "Read-only");
            });
        let o = &roof.overhang;
        if [&o.neg_x, &o.pos_y, &o.neg_y]
            .iter()
            .any(|s| s.value != o.pos_x.value || s.source != o.pos_x.source)
        {
            let at = |l: &Sourced<Length>| format_length(l.value);
            ui.label(
                egui::RichText::new(format!(
                    "Overhang by edge: +X {}, -X {}, +Y {}, -Y {}",
                    at(&o.pos_x),
                    at(&o.neg_x),
                    at(&o.pos_y),
                    at(&o.neg_y)
                ))
                .small()
                .weak(),
            );
        }
        if let Some((name, text)) = asked {
            self.propose_roof_edit(id, name, &text, unit);
        }
    }

    /// The face the roof rests on, in words.
    fn ledger_text(&self, doc: &Document, roof: &Roof) -> String {
        let Some(archviz_core::Reference::WallFace { wall, side, .. }) = &roof.ledger else {
            return "none".to_string();
        };
        match &self.scene {
            Some((_, Ok(scene))) => roof::ledger_faces(doc, scene)
                .into_iter()
                .find(|((w, s), _)| w == wall && s == side)
                .map(|(_, text)| text),
            _ => None,
        }
        .unwrap_or_else(|| "a wall face".to_string())
    }

    /// The proposal the entered box `name` asks for.
    fn propose_roof_edit(&mut self, id: Uuid, name: &str, text: &str, unit: ProjectUnit) {
        let mut boxes: [String; 6] = Default::default();
        if let Some(at) = roof::EDIT_BOXES.iter().position(|n| *n == name) {
            boxes[at] = text.to_string();
        }
        match roof::roof_action(id, &boxes, unit) {
            Ok(Some(action)) => {
                if self.refused_by_pending("Edit roof") {
                    return;
                }
                self.typed.remove(&typed_key(id, name));
                self.propose_actions("Edit roof", vec![action]);
            }
            Ok(None) => {
                self.typed.remove(&typed_key(id, name));
            }
            Err(e) => self.refuse(format!("Edit roof: {e}")),
        }
    }
}

#[cfg(test)]
mod tests;
