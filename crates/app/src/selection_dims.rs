//! Dimensions in the selection panel (T-226, Q-94 (8)): a selected wall's
//! own sizes, and for every selected element each constraint that names one
//! of its references, retypable through the same path as double-clicking
//! the dimension on the plan (T-214).

use crate::App;
use crate::dimension;
use crate::info_ui::entity_id;
use crate::scene::Entity;
use crate::scene::Scene;
use archviz_core::ConstraintKind;
use archviz_core::ConstraintStatus;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Reference;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::WallTop;
use archviz_core::describe_constraint;
use archviz_core::describe_reference;
use archviz_core::format_length;
use eframe::egui;

/// One constraint naming the selected element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) id: Uuid,
    /// The kind and the other reference: `Distance to W-003 left face`.
    pub(crate) label: String,
    /// The value as the plan shows it; empty for a constraint with none.
    pub(crate) value: String,
    pub(crate) status: ConstraintStatus,
    pub(crate) source: Source,
    /// Only a Distance or Fixed has a value to retype.
    pub(crate) retypable: bool,
    /// For a Reference with a value: typed, computed and residual (7.2).
    pub(crate) check: Option<String>,
}

impl Row {
    /// The row as the panel writes it.
    pub(crate) fn text(&self) -> String {
        let status = match self.status {
            ConstraintStatus::Driving => "Driving",
            ConstraintStatus::Reference => "Reference",
        };
        let value = if self.value.is_empty() {
            String::new()
        } else {
            format!(" = {}", self.value)
        };
        format!("{}{value} ({status}, {:?})", self.label, self.source)
    }
}

/// Whether `reference` is one of the references of the entity `id`: a wall's
/// faces, center and two ends (T-225), an opening's edges, an item's edges
/// and center.
fn names_reference(doc: &Document, id: Uuid, reference: &Reference) -> bool {
    match reference {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => *wall == id,
        Reference::OpeningEdge { opening, .. } => *opening == id,
        Reference::ItemEdge { item, .. } | Reference::ItemCenter { item } => *item == id,
        Reference::Node { node } => doc
            .walls
            .get(&id)
            .is_some_and(|w| w.node_a == *node || w.node_b == *node),
        Reference::Datum { .. } => false,
    }
}

/// Whether the constraint `kind` names a reference of the entity `id`. An
/// Equal names the element its two distances name.
fn names(doc: &Document, id: Uuid, kind: &ConstraintKind) -> bool {
    let distance_names = |c: &Uuid| {
        matches!(doc.constraints.get(c).map(|c| &c.kind),
            Some(ConstraintKind::Distance { a, b, .. })
                if names_reference(doc, id, a) || names_reference(doc, id, b))
    };
    match kind {
        ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
            names_reference(doc, id, a) || names_reference(doc, id, b)
        }
        ConstraintKind::Fixed { reference, .. } => names_reference(doc, id, reference),
        ConstraintKind::Equal { first, second } => distance_names(first) || distance_names(second),
        ConstraintKind::MinClearance { object, other, .. } => *object == id || *other == id,
        ConstraintKind::Diagonal { a, b, .. } => [&a.x, &a.y, &b.x, &b.y]
            .into_iter()
            .any(|r| names_reference(doc, id, r)),
    }
}

/// What the row says about the constraint besides its value.
fn label(doc: &Document, id: Uuid, kind: &ConstraintKind) -> String {
    let other = |a: &Reference, b: &Reference| match (
        names_reference(doc, id, a),
        names_reference(doc, id, b),
    ) {
        (true, false) => describe_reference(doc, b),
        (false, true) => describe_reference(doc, a),
        _ => format!(
            "{} and {}",
            describe_reference(doc, a),
            describe_reference(doc, b)
        ),
    };
    match kind {
        ConstraintKind::Distance { a, b, .. } => format!("Distance to {}", other(a, b)),
        ConstraintKind::Align { a, b, .. } => format!("Align with {}", other(a, b)),
        ConstraintKind::Fixed { reference, .. } => format!(
            "Fixed, {}, from the origin datum",
            describe_reference(doc, reference)
        ),
        ConstraintKind::Equal { first, second } => {
            let tied = |c: &Uuid| {
                doc.constraints.get(c).map_or_else(
                    || "a missing dimension".to_string(),
                    |c| describe_constraint(doc, &c.kind),
                )
            };
            format!("Equal: {} and {}", tied(first), tied(second))
        }
        ConstraintKind::MinClearance { .. } => {
            format!("Clearance: {}", describe_constraint(doc, kind))
        }
        ConstraintKind::Diagonal { .. } => {
            format!("Check: {}", describe_constraint(doc, kind))
        }
    }
}

/// Every constraint naming the entity, in an order that does not depend on
/// ids: kind and wording first.
pub(crate) fn rows(doc: &Document, scene: &Scene, entity: Entity) -> Vec<Row> {
    let id = entity_id(entity);
    let mut rows: Vec<Row> = doc
        .constraints
        .iter()
        .filter(|(_, c)| names(doc, id, &c.kind))
        .map(|(cid, c)| {
            let shown = dimension::shown_value(doc, *cid);
            let value = match (shown, &c.kind) {
                (Some(v), _) => scene
                    .dimensions
                    .iter()
                    .find(|d| d.constraint == *cid)
                    .map_or_else(|| format_length(v), |d| d.text.clone()),
                (None, ConstraintKind::MinClearance { value, .. }) => format_length(*value),
                (None, _) => String::new(),
            };
            Row {
                id: *cid,
                label: label(doc, id, &c.kind),
                value,
                status: c.status,
                source: c.source,
                retypable: shown.is_some(),
                check: dimension::reference_check(doc, *cid),
            }
        })
        .collect();
    rows.sort_by(|a, b| (&a.label, &a.value, a.id).cmp(&(&b.label, &b.value, b.id)));
    rows
}

/// A selected wall's own sizes: length (derived), thickness, and height or
/// top, each as a line of the panel.
pub(crate) fn wall_sizes(doc: &Document, scene: &Scene, id: Uuid) -> Vec<String> {
    let (Some(wall), Some(shape)) = (doc.walls.get(&id), scene.walls.iter().find(|w| w.id == id))
    else {
        return Vec::new();
    };
    let [a, b] = shape.ends;
    let length = Length::from_nanometers((a.0 - b.0).abs() + (a.1 - b.1).abs());
    let mut lines = vec![format!("Length: {} (derived)", format_length(length))];
    if let Some(set) = doc.layer_sets.get(&wall.layer_set) {
        let total = set
            .layers
            .iter()
            .try_fold(Length::from_nanometers(0), |sum, l| {
                sum.checked_add(l.thickness.value)
            });
        let sources: std::collections::BTreeSet<String> = set
            .layers
            .iter()
            .map(|l| format!("{:?}", l.thickness.source))
            .collect();
        let sources = sources.into_iter().collect::<Vec<_>>().join(", ");
        lines.push(match total {
            Ok(total) => format!("Thickness: {} ({sources})", format_length(total)),
            Err(_) => "Thickness: too large to add".to_string(),
        });
    }
    lines.push(match &wall.top {
        WallTop::Storey => match doc.storeys.get(&wall.storey) {
            Some(s) => format!(
                "Top: the storey's floor-to-floor height, {} ({:?})",
                format_length(s.floor_to_floor.value),
                s.floor_to_floor.source
            ),
            None => "Top: the storey's floor-to-floor height".to_string(),
        },
        WallTop::Height { height } => format!(
            "Height: {} ({:?})",
            format_length(height.value),
            height.source
        ),
        WallTop::Roof { .. } => "Top: the underside of a roof (derived)".to_string(),
    });
    lines
}

impl App {
    /// The selected element's own sizes and the constraints naming it. A
    /// row selects its dimension on the plan; Retype opens the value as a
    /// double-click does. Rows are for the plan; the 3D view has no
    /// dimensions to select.
    pub(crate) fn selection_dimensions(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(entity), Some((_, Ok(scene)))) =
            (&self.session, self.plan.selected, &self.scene)
        else {
            return;
        };
        let doc = session.document();
        let sizes = match entity {
            Entity::Wall(id) => wall_sizes(&doc, scene, id),
            _ => Vec::new(),
        };
        let rows = if self.view3d {
            Vec::new()
        } else {
            rows(&doc, scene, entity)
        };
        if sizes.is_empty() && rows.is_empty() && self.view3d {
            return;
        }
        crate::widgets::section(ui, "Dimensions");
        for line in sizes {
            ui.label(line);
        }
        if rows.is_empty() && !self.view3d {
            ui.label("No dimension names it.");
        }
        let (mut select, mut retype) = (None, None);
        for row in &rows {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(crate::names::name_items(&scene.occurrences, &row.text()))
                    .on_hover_text("Select this dimension on the plan")
                    .clicked()
                {
                    select = Some(row.id);
                }
                if row.retypable && ui.button("Retype").clicked() {
                    retype = Some(row.id);
                }
            });
            if let Some(check) = &row.check {
                ui.label(check);
            }
        }
        if let Some(id) = select {
            self.select_dimension_row(id);
        }
        if let Some(id) = retype {
            self.edit_dimension(id);
        }
    }

    /// Selects the dimension `id` on the plan, or says it is not drawn there.
    pub(crate) fn select_dimension_row(&mut self, id: Uuid) {
        let on_plan = match &self.scene {
            Some((_, Ok(scene))) => scene.dimensions.iter().any(|d| d.constraint == id),
            _ => false,
        };
        if on_plan {
            self.plan.selected_dimension = Some(id);
            self.plan.selected = None;
        } else {
            self.message = "Select: that dimension is not drawn on the plan".to_string();
        }
    }
}

#[cfg(test)]
mod tests;
