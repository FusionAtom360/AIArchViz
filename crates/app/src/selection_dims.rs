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
        let on_plan: Vec<Uuid> = scene.dimensions.iter().map(|d| d.constraint).collect();
        if sizes.is_empty() && rows.is_empty() && self.view3d {
            return;
        }
        ui.separator();
        ui.strong("Dimensions");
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
            if on_plan.contains(&id) {
                self.plan.selected_dimension = Some(id);
                self.plan.selected = None;
            } else {
                self.message = "Select: that dimension is not drawn on the plan".to_string();
            }
        }
        if let Some(id) = retype {
            self.edit_dimension(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Row;
    use super::rows;
    use crate::App;
    use crate::scene::Entity;
    use crate::scene::Scene;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::Uuid;
    use archviz_core::describe_constraint;
    use archviz_core::format_length;
    use std::collections::BTreeSet;

    fn room(tag: &str) -> (App, archviz_core::Document, Scene) {
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        (app, doc, scene)
    }

    /// T-226 Done when: selecting a wall of the T-203 room lists exactly the
    /// constraints naming it, with its own sizes.
    #[test]
    fn selecting_a_wall_of_the_t203_room_lists_exactly_the_constraints_naming_it() {
        let ctx = context();
        let (mut app, doc, scene) = room("selection-dims-list");
        texts(&ctx, &mut app);
        let mut listed_any = false;
        let mut left_out_any = false;
        for wall in &scene.walls {
            // Independently of `rows`: a constraint names the wall when the
            // echo's sentence for it names the wall's label.
            let expected: BTreeSet<Uuid> = doc
                .constraints
                .iter()
                .filter(|(_, c)| {
                    describe_constraint(&doc, &c.kind)
                        .split(|ch: char| !(ch.is_alphanumeric() || ch == '-'))
                        .any(|word| word == wall.label)
                })
                .map(|(id, _)| *id)
                .collect();
            app.plan.selected = Some(Entity::Wall(wall.id));
            let found: Vec<Row> = rows(&doc, &scene, Entity::Wall(wall.id));
            let ids: BTreeSet<Uuid> = found.iter().map(|r| r.id).collect();
            assert_eq!(ids, expected, "{}", wall.label);
            assert_eq!(found.len(), ids.len(), "{}: no row twice", wall.label);
            listed_any |= !ids.is_empty();
            left_out_any |= ids.len() < doc.constraints.len();
            let drawn = texts(&ctx, &mut app);
            for row in &found {
                let text = row.text();
                assert!(drawn.iter().any(|(t, _)| *t == text), "{text} not drawn");
                assert!(text.contains("Driving"), "{text}");
                assert!(text.contains("UserStated"), "{text}");
            }
            let shown = drawn
                .iter()
                .filter(|(t, _)| t.contains(" (Driving, ") || t.contains(" (Reference, "))
                .count();
            assert_eq!(shown, found.len(), "{}: only its own rows", wall.label);
            // Its own sizes: length from its ends, then thickness and top.
            let [a, b] = wall.ends;
            let length = format_length(archviz_core::Length::from_nanometers(
                (a.0 - b.0).abs() + (a.1 - b.1).abs(),
            ));
            let length = format!("Length: {length} (derived)");
            assert!(drawn.iter().any(|(t, _)| *t == length), "{length}");
            assert!(
                drawn
                    .iter()
                    .any(|(t, _)| t.starts_with("Thickness: 0'-6\"")),
                "{drawn:?}"
            );
            assert!(
                drawn.iter().any(|(t, _)| t.starts_with("Top: ")),
                "{drawn:?}"
            );
        }
        assert!(listed_any, "some wall is named by a dimension");
        assert!(left_out_any, "a wall is not named by every dimension");
    }

    /// T-226 Done when: retyping a value in the panel gives the same
    /// proposal as double-clicking the dimension on the plan.
    #[test]
    fn retyping_a_row_gives_the_same_proposal_as_double_clicking_the_dimension() {
        let ctx = context();
        let (mut app, doc, scene) = room("selection-dims-retype");
        let east = scene
            .walls
            .iter()
            .find(|w| w.label == "W-002")
            .unwrap_or_else(|| panic!("W-002"));
        let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
        app.plan.selected = Some(Entity::Wall(east.id));
        let found = rows(&doc, &scene, Entity::Wall(east.id));
        let nth = found
            .iter()
            .filter(|r| r.retypable)
            .position(|r| r.id == width)
            .unwrap_or_else(|| panic!("the 14'-6 1/2\" row is listed: {found:?}"));

        // The panel's Retype button opens the value with the parser echo.
        let retype_buttons = texts(&ctx, &mut app)
            .into_iter()
            .filter(|(t, _)| t == "Retype")
            .map(|(_, r)| r)
            .collect::<Vec<_>>();
        assert_eq!(
            retype_buttons.len(),
            found.iter().filter(|r| r.retypable).count()
        );
        click_at(&ctx, &mut app, retype_buttons[nth].center());
        assert_eq!(
            app.editing,
            Some((width, "14'-6 1/2\"".to_string())),
            "{}",
            app.message
        );
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "reads as 15'-0\""),
            "{drawn:?}"
        );
        click_on(&ctx, &mut app, "Propose");
        let (what, review) = app
            .pending
            .clone()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(
            distance_value(&doc_of(&app), 14 * FT + 6 * INCH + INCH / 2),
            width,
            "nothing commits before Confirm"
        );
        click_on(&ctx, &mut app, "Discard");
        assert!(app.pending.is_none());

        // Double-clicking the dimension on the plan of an same project, with a fresh input context so the
        // two clicks count as a double-click.
        let ctx = context();
        app.plan.selected = None;
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(
            app.editing.as_ref().map(|(id, _)| *id),
            Some(width),
            "{}",
            app.message
        );
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }
        click_on(&ctx, &mut app, "Propose");
        let (what2, review2) = app
            .pending
            .clone()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, what2);
        assert!(!review.echo.is_empty());
        assert_eq!(review.echo, review2.echo);
        assert_eq!(review.diff, review2.diff);
        assert_eq!(review.violations, review2.violations);
        assert_eq!(review.proposed, review2.proposed);
        assert_eq!(review.alternatives, review2.alternatives);
    }

    /// Clicking a row selects that dimension on the plan.
    #[test]
    fn clicking_a_row_selects_that_dimension_on_the_plan() {
        let ctx = context();
        let (mut app, doc, scene) = room("selection-dims-select");
        let east = scene
            .walls
            .iter()
            .find(|w| w.label == "W-002")
            .unwrap_or_else(|| panic!("W-002"));
        let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
        app.plan.selected = Some(Entity::Wall(east.id));
        let row = rows(&doc, &scene, Entity::Wall(east.id))
            .into_iter()
            .find(|r| r.id == width)
            .unwrap_or_else(|| panic!("listed"));
        click_on(&ctx, &mut app, &row.text());
        assert_eq!(app.plan.selected_dimension, Some(width));
        assert_eq!(app.plan.selected, None);
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn
                .iter()
                .any(|(t, _)| t.starts_with("Selection: dimension")),
            "{drawn:?}"
        );
    }

    /// A wall's own sizes: length from its ends, thickness with its source,
    /// and where its top comes from.
    #[test]
    fn a_wall_lists_its_length_thickness_and_top() {
        let (_, doc, scene) = room("selection-dims-sizes");
        let east = scene
            .walls
            .iter()
            .find(|w| w.label == "W-002")
            .unwrap_or_else(|| panic!("W-002"));
        let lines = super::wall_sizes(&doc, &scene, east.id);
        let [a, b] = east.ends;
        let length = format_length(archviz_core::Length::from_nanometers(
            (a.0 - b.0).abs() + (a.1 - b.1).abs(),
        ));
        assert_eq!(lines[0], format!("Length: {length} (derived)"));
        assert!(lines[1].starts_with("Thickness: 0'-6\" ("), "{lines:?}");
        assert!(
            lines[2].starts_with("Top: the storey's floor-to-floor height, 10'-0\""),
            "{lines:?}"
        );
        assert_eq!(lines.len(), 3);
    }
}
