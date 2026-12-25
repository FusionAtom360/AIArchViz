//! The Inspect tab of a selected equipment item, laid out as the wall is
//! (T-333q, DEC-60 (4)): a header, Geometry as rows of label, field and tag
//! (X and Y propose a move, Rotation a turn, each on a choice or Enter),
//! rows that only show what core holds, the dimensions on the item, the
//! Operators row, and Select host wall (a wall-mounted item) and Delete.

use crate::App;
use crate::inspect_rows::COORDINATE;
use crate::inspect_rows::FIELD;
use crate::inspect_rows::header;
use crate::inspect_rows::length_field;
use crate::inspect_rows::read_only_row;
use crate::inspect_rows::source_tag;
use crate::inspect_rows::tag_cell;
use crate::scene::Entity;
use crate::scene::OccurrenceShape;
use archviz_core::Action;
use archviz_core::Axis;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Motion;
use archviz_core::MoveOccurrence;
use archviz_core::Placement;
use archviz_core::RotateOccurrence;
use archviz_core::Turns;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

/// The wall a wall-mounted item stands on.
pub(crate) fn host_wall(placement: &Placement) -> Option<Uuid> {
    match placement {
        Placement::WallMounted { wall, .. } => Some(*wall),
        Placement::Floor { .. } | Placement::CeilingMounted { .. } => None,
    }
}

/// "0°", "90°", "180°" or "270°" for quarter turns counterclockwise.
fn degrees(turns: u8) -> String {
    format!("{}°", u32::from(turns) * 90)
}

fn yes(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}

/// What a choice or an entered value on the item asks for.
#[derive(Default)]
struct Asked {
    x: Option<Length>,
    y: Option<Length>,
    /// The quarter turns, 0 to 3, the rotation drop-down was set to.
    rotation: Option<u8>,
}

impl App {
    /// The whole Inspect section of the selected item `id`.
    pub(crate) fn equipment_inspect(&mut self, ui: &mut egui::Ui, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(o) = doc.occurrences.get(&id) else {
            return;
        };
        let storey = doc.storeys.get(&o.storey).map_or("", |s| s.name.as_str());
        // An item is named by its type and label wherever the panel speaks
        // of it (T-251).
        let title = self
            .item_shape(id)
            .map_or_else(|| o.label.to_string(), |item| crate::names::title(&item));
        header(ui, &title, &format!("Equipment, {storey}"));
        self.equipment_name(ui, &doc, id);
        self.equipment_type(ui, &doc, id);
        self.equipment_geometry(ui, &doc, id);
        self.equipment_variants(ui, &doc, id);
        self.color_temperature_rows(ui, &doc, id);
        if !self.view3d {
            self.dimension_rows(ui, &doc, Entity::Occurrence(id), "Dimensions on this item");
        }
        self.no_operators_row(ui, &doc, id);
        self.equipment_actions(ui, &doc, id);
    }

    /// The item as the plan draws it.
    fn item_shape(&self, id: Uuid) -> Option<OccurrenceShape> {
        let Some((_, Ok(scene))) = &self.scene else {
            return None;
        };
        scene.occurrences.iter().find(|o| o.id == id).cloned()
    }

    /// Geometry: X, Y and Rotation, then Elevation, the clearances, Fixed and
    /// Overlap allowed, which core has no command to change (DEC-60).
    fn equipment_geometry(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let (Some(o), Some(item)) = (doc.occurrences.get(&id), self.item_shape(id)) else {
            return;
        };
        let unit = doc.project.default_unit;
        let at = |v: i64| format_length(Length::from_nanometers(v));
        let (x_tag, y_tag, elevation, turns) = match &o.placement {
            Placement::Floor {
                x,
                y,
                rotation,
                elevation,
            } => (
                source_tag(x.source),
                source_tag(y.source),
                Some(elevation),
                Some(rotation.turns()),
            ),
            Placement::WallMounted { elevation, .. } => {
                ("Derived", "Derived", Some(elevation), None)
            }
            Placement::CeilingMounted { x, y, .. } => {
                (source_tag(x.source), source_tag(y.source), None, None)
            }
        };
        // A Fixed item never moves as a consequence of an edit and is not
        // dragged (6.3); a wall-mounted one moves along its host only.
        let editable = |axis: Axis| !item.fixed && item.along.is_none_or(|a| a == axis);
        let locked = if item.fixed { "Fixed" } else { "Derived" };
        let mut asked = Asked::default();
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("equipment-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for (name, axis, value, tag) in [
                    ("X", Axis::X, item.center.0, x_tag),
                    ("Y", Axis::Y, item.center.1, y_tag),
                ] {
                    ui.label(name);
                    let shown = at(value);
                    if editable(axis) {
                        let key = format!("{id}/{}", name.to_lowercase());
                        let (entered, warning) =
                            length_field(ui, &mut self.typed, &key, &shown, (COORDINATE, unit));
                        match axis {
                            Axis::X => asked.x = entered,
                            Axis::Y => asked.y = entered,
                        }
                        tag_cell(ui, tag, warning);
                    } else {
                        let mut text = shown;
                        crate::widgets::value_box(
                            ui,
                            egui::TextEdit::singleline(&mut text).interactive(false),
                        );
                        tag_cell(ui, locked, None);
                    }
                    ui.end_row();
                }
                if let Some(now) = turns {
                    ui.label("Rotation");
                    egui::ComboBox::from_id_salt("equipment-rotation")
                        .selected_text(degrees(now))
                        .width(FIELD)
                        .show_ui(ui, |ui| {
                            for to in 0..4u8 {
                                if ui.selectable_label(to == now, degrees(to)).clicked()
                                    && to != now
                                {
                                    asked.rotation = Some(to);
                                }
                            }
                        });
                    ui.end_row();
                }
                if let Some(elevation) = elevation {
                    read_only_row(
                        ui,
                        "Elevation",
                        &format_length(elevation.value),
                        source_tag(elevation.source),
                    );
                }
                for (name, side) in [
                    ("Clearance front", &o.clearance.front),
                    ("Clearance back", &o.clearance.back),
                    ("Clearance left", &o.clearance.left),
                    ("Clearance right", &o.clearance.right),
                ] {
                    read_only_row(
                        ui,
                        name,
                        &format_length(side.value),
                        source_tag(side.source),
                    );
                }
                read_only_row(ui, "Fixed", yes(o.fixed), "Read-only");
                read_only_row(ui, "Overlap allowed", yes(o.overlap_allowed), "Read-only");
            });
        self.propose_item_edit(id, &o.label.to_string(), turns, asked);
    }

    /// The proposal an entered X or Y, or a chosen rotation, asks for.
    fn propose_item_edit(&mut self, id: Uuid, label: &str, turns: Option<u8>, asked: Asked) {
        for (key, axis, target) in [("x", Axis::X, asked.x), ("y", Axis::Y, asked.y)] {
            let Some(target) = target else {
                continue;
            };
            let what = format!("Move {label}");
            if self.refused_by_pending(&what) {
                return;
            }
            self.typed.remove(&format!("{id}/{key}"));
            let action = Action::MoveOccurrence(MoveOccurrence {
                occurrence: id,
                axis,
                motion: Motion::Target {
                    target,
                    source: None,
                },
                edit: None,
                absorb: Vec::new(),
            });
            self.propose_actions(&what, vec![action]);
            return;
        }
        let (Some(to), Some(now)) = (asked.rotation, turns) else {
            return;
        };
        let Some(by) = Turns::new((to + 4 - now) % 4) else {
            return;
        };
        self.propose_actions(
            &format!("Rotate {label} to {}", degrees(to)),
            vec![Action::RotateOccurrence(RotateOccurrence {
                occurrence: id,
                turns: by,
            })],
        );
    }

    /// Select host wall (for an item on a wall) and Delete; Delete proposes
    /// what the Delete key does.
    fn equipment_actions(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let host = doc
            .occurrences
            .get(&id)
            .and_then(|o| host_wall(&o.placement));
        ui.add_space(8.0);
        let (mut select, mut delete) = (false, false);
        ui.horizontal_wrapped(|ui| {
            if host.is_some() {
                select = ui
                    .button("Select host wall")
                    .on_hover_text("Select the wall this item is mounted on")
                    .clicked();
            }
            delete = ui
                .button("Delete")
                .on_hover_text("Propose removing this item and what depends on it")
                .clicked();
        });
        if delete {
            self.delete(id);
        } else if let (true, Some(wall)) = (select, host) {
            self.plan.selected = Some(Entity::Wall(wall));
            self.plan.selected_dimension = None;
        }
    }
}

mod color_temperature;
#[cfg(test)]
mod color_temperature_tests;
mod name;
#[cfg(test)]
mod name_tests;
#[cfg(test)]
mod tests;
mod types;
