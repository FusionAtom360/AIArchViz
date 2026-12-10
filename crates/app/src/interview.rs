//! The interview panel (T-203, spec 7.4, 6.1, 6.4; Q-78 (x)).
//!
//! The panel lists every required parameter with its proposed default (the
//! command API's `required-parameters`). Walls are grouped by their layers:
//! walls whose layers are the same (material, thickness, core flag, in
//! order) form one group, so four catalog walls are one row. Typing a total
//! thickness for a group sets the core layer to the total less the non-core
//! layers; typing one layer sets that layer alone. Either way every wall in
//! the group gets the new layers through SetWallLayers, the typed thickness
//! with source UserStated, and its left extent set so the reference line
//! stays on the core center (source Derived: it follows from the layers).

use crate::opening;
use crate::scene::Entity;
use archviz_core::{
    Action, Document, Layer, Length, SetWallLayers, Source, Sourced, Uuid, catalog_materials,
    format_length, interior_wall,
};

/// Walls with the same layers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallGroup {
    /// (wall, label), in label order.
    pub walls: Vec<(Uuid, String)>,
    /// Left to right.
    pub layers: Vec<Layer>,
}

/// Every wall, grouped by layers; groups in the order of their first label.
pub fn wall_groups(doc: &Document) -> Vec<WallGroup> {
    let mut walls: Vec<(String, Uuid, Vec<Layer>)> = doc
        .walls
        .iter()
        .filter_map(|(id, w)| {
            let set = doc.layer_sets.get(&w.layer_set)?;
            Some((w.label.to_string(), *id, set.layers.clone()))
        })
        .collect();
    walls.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    let mut groups: Vec<WallGroup> = Vec::new();
    for (label, id, layers) in walls {
        match groups.iter_mut().find(|g| g.layers == layers) {
            Some(g) => g.walls.push((id, label)),
            None => groups.push(WallGroup {
                walls: vec![(id, label)],
                layers,
            }),
        }
    }
    groups
}

fn sum(layers: &[Layer]) -> Result<Length, String> {
    layers
        .iter()
        .try_fold(Length::from_nanometers(0), |acc, l| {
            acc.checked_add(l.thickness.value)
                .map_err(|e| format!("{e:?}"))
        })
}

/// The total thickness of `layers`.
pub fn total(layers: &[Layer]) -> Result<Length, String> {
    sum(layers)
}

/// Whether any layer still holds a Proposed value.
pub fn proposed(layers: &[Layer]) -> bool {
    layers
        .iter()
        .any(|l| l.thickness.source == Source::Proposed)
}

fn core_index(layers: &[Layer]) -> Result<usize, String> {
    let mut cores = layers.iter().enumerate().filter(|(_, l)| l.core);
    match (cores.next(), cores.next()) {
        (Some((i, _)), None) => Ok(i),
        _ => Err("a total thickness needs exactly one core layer".to_string()),
    }
}

/// `layers` with the core set to `total` less the other layers, UserStated.
pub fn with_total(layers: &[Layer], total: Length) -> Result<Vec<Layer>, String> {
    let i = core_index(layers)?;
    let others: Vec<Layer> = layers
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, l)| l.clone())
        .collect();
    let core = total
        .checked_sub(sum(&others)?)
        .map_err(|e| format!("{e:?}"))?;
    if core.nanometers() <= 0 {
        return Err(format!(
            "the total must exceed the other layers, {}",
            format_length(sum(&others)?)
        ));
    }
    with_layer(layers, i, core)
}

/// `layers` with layer `index` set to `thickness`, UserStated.
pub fn with_layer(layers: &[Layer], index: usize, thickness: Length) -> Result<Vec<Layer>, String> {
    if thickness.nanometers() <= 0 {
        return Err("a layer must be thicker than zero".to_string());
    }
    let mut out = layers.to_vec();
    let layer = out
        .get_mut(index)
        .ok_or_else(|| "no such layer".to_string())?;
    layer.thickness = Sourced {
        value: thickness,
        source: Source::UserStated,
    };
    Ok(out)
}

/// The left extent that puts the reference line on the core center: the
/// layers left of the core plus half the core (6.1). Derived.
pub fn core_center(layers: &[Layer]) -> Result<Sourced<Length>, String> {
    let i = core_index(layers)?;
    let left = sum(layers.get(..i).unwrap_or_default())?;
    let half = layers
        .get(i)
        .map(|l| l.thickness.value)
        .ok_or_else(|| "no core layer".to_string())?
        .checked_div(2)
        .map_err(|e| format!("{e:?}"))?;
    Ok(Sourced {
        value: left.checked_add(half).map_err(|e| format!("{e:?}"))?,
        source: Source::Derived,
    })
}

/// One SetWallLayers per wall of `group`, giving it `layers` with the
/// reference line on the core center.
pub fn set_layers(group: &WallGroup, layers: &[Layer]) -> Result<Vec<Action>, String> {
    let left_extent = core_center(layers)?;
    Ok(group
        .walls
        .iter()
        .map(|(wall, _)| {
            Action::SetWallLayers(SetWallLayers {
                wall: *wall,
                layers: layers.to_vec(),
                left_extent: left_extent.clone(),
            })
        })
        .collect())
}

/// The catalog wall at `total` thickness: the catalog layers with the core
/// taking the total less the finishes, UserStated, and the reference line
/// on the core center (T-227, the T-203 rule). `project` is the project id
/// the catalog materials derive from.
pub fn catalog_wall(project: Uuid, total: Length) -> Result<(Vec<Layer>, Sourced<Length>), String> {
    let [(gypsum, _), (stud, _)] = catalog_materials(project);
    let (layers, _) = interior_wall(gypsum, stud);
    let layers = with_total(&layers, total)?;
    let left = core_center(&layers)?;
    Ok((layers, left))
}

/// One row of the Required parameters panel: a sentence, and what its
/// Select button selects (T-227).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub sentence: String,
    pub select: Option<Entity>,
}

/// One row for each `required-parameters` item, in the order given. A wall
/// layer or reference line reads "W-003 layer 1 thickness: 0'-0 1/2"
/// proposed, type a value to confirm it"; Select picks the wall (the first
/// wall of a shared layer set). A door's sill has no row: the app has no
/// box to type it in (T-248, Q-102).
pub fn items(doc: &Document, result: &serde_json::Value) -> Vec<Row> {
    result["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| !door_sill(doc, p))
        .map(|p| row(doc, p))
        .collect()
}

fn door_sill(doc: &Document, p: &serde_json::Value) -> bool {
    p["collection"] == "openings"
        && p["field"] == "/sill"
        && serde_json::from_value::<Uuid>(p["entity"].clone())
            .ok()
            .and_then(|id| doc.openings.get(&id))
            .is_some_and(|o| !opening::has_sill(o.kind))
}

fn row(doc: &Document, p: &serde_json::Value) -> Row {
    let collection = p["collection"].as_str().unwrap_or("");
    let field = p["field"].as_str().unwrap_or("");
    let entity: Option<Uuid> = p["entity"]
        .as_str()
        .and_then(|s| serde_json::from_value(serde_json::Value::String(s.to_string())).ok());
    let confirm = if collection == "nodes" {
        // A node's position has no box to type in: a move states it.
        "move it an exact distance to confirm it"
    } else {
        "type a value to confirm it"
    };
    let what = match p["proposed_display"].as_str() {
        Some(shown) => format!("{shown} proposed, {confirm}"),
        None => "needs a value".to_string(),
    };
    if let Some(row) = entity.and_then(|id| match collection {
        "nodes" => node_row(doc, id, field, &what),
        "constraints" => doc.constraints.get(&id).map(|c| Row {
            sentence: format!(
                "{}: {what}",
                archviz_core::describe_constraint(doc, &c.kind)
            ),
            select: None,
        }),
        _ => None,
    }) {
        return row;
    }
    let walls: Vec<(String, Uuid)> = match (collection, entity) {
        ("walls", Some(id)) => doc
            .walls
            .get(&id)
            .map(|w| vec![(w.label.to_string(), id)])
            .unwrap_or_default(),
        ("layer_sets", Some(set)) => {
            let mut v: Vec<(String, Uuid)> = doc
                .walls
                .iter()
                .filter(|(_, w)| w.layer_set == set)
                .map(|(id, w)| (w.label.to_string(), *id))
                .collect();
            v.sort();
            v
        }
        _ => Vec::new(),
    };
    let select = walls.first().map(|(_, id)| Entity::Wall(*id)).or_else(|| {
        let id = entity?;
        match collection {
            "roofs" => Some(Entity::Roof(id)),
            "slabs" => Some(Entity::Slab(id)),
            "ceilings" => Some(Entity::Ceiling(id)),
            "spaces" => Some(Entity::Space(id)),
            "openings" => Some(Entity::Opening(id)),
            "occurrences" => Some(Entity::Occurrence(id)),
            _ => None,
        }
    });
    let names: Vec<&str> = walls.iter().map(|(l, _)| l.as_str()).collect();
    let name = if names.is_empty() {
        p["label"]
            .as_str()
            .map_or_else(|| collection.to_string(), str::to_string)
    } else {
        names.join(", ")
    };
    let part = match (collection, field) {
        ("walls", "/left_extent") => "reference line".to_string(),
        ("layer_sets", f) => layer_part(doc, entity, f),
        (_, f) => f.trim_start_matches('/').replace(['/', '_'], " "),
    };
    Row {
        sentence: format!("{name} {part}: {what}"),
        select,
    }
}

/// "W-001 end position along X" for a node, by the walls that end there.
fn node_row(doc: &Document, node: Uuid, field: &str, what: &str) -> Option<Row> {
    let mut walls: Vec<(String, Uuid)> = doc
        .walls
        .iter()
        .filter(|(_, w)| w.node_a == node || w.node_b == node)
        .map(|(id, w)| (w.label.to_string(), *id))
        .collect();
    walls.sort();
    let select = walls.first().map(|(_, id)| Entity::Wall(*id))?;
    let names: Vec<&str> = walls.iter().map(|(label, _)| label.as_str()).collect();
    let axis = if field == "/x" { "X" } else { "Y" };
    Some(Row {
        sentence: format!("{} end position along {axis}: {what}", names.join(", ")),
        select: Some(select),
    })
}

/// "layer 2 (core) thickness" for `/layers/1/thickness` of layer set `set`.
fn layer_part(doc: &Document, set: Option<Uuid>, field: &str) -> String {
    let index = field
        .strip_prefix("/layers/")
        .and_then(|r| r.split('/').next())
        .and_then(|n| n.parse::<usize>().ok());
    let core = index
        .zip(set.and_then(|s| doc.layer_sets.get(&s)))
        .and_then(|(i, s)| s.layers.get(i))
        .is_some_and(|l| l.core);
    match (index, field.ends_with("/thickness")) {
        (Some(i), true) => format!(
            "layer {}{} thickness",
            i + 1,
            if core { " (core)" } else { "" }
        ),
        _ => field.trim_start_matches('/').replace('/', " "),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::draw::tests::empty_project;
    use crate::draw::{Run, run_commands, setup_actions, storey_for};
    use crate::session::Session;
    use archviz_core::Command;

    const IN: i64 = 25_400_000;

    fn l(n: i64) -> Length {
        Length::from_nanometers(n)
    }

    fn layer(n: i64, core: bool) -> Layer {
        Layer {
            material: Uuid::from_bytes([u8::from(core); 16]),
            thickness: Sourced {
                value: l(n),
                source: Source::Proposed,
            },
            core,
        }
    }

    /// 1/2" gypsum, 3 1/2" stud (core), 1/2" gypsum, as the catalog wall.
    fn catalog() -> Vec<Layer> {
        vec![
            layer(IN / 2, false),
            layer(7 * IN / 2, true),
            layer(IN / 2, false),
        ]
    }

    /// A project with a storey, the origin datum and four catalog walls,
    /// all committed through the command API.
    pub(crate) fn four_walls() -> Document {
        let (dir, _) = empty_project("interview");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let wrap = |actions: Vec<Action>| -> Vec<Command> {
            actions
                .into_iter()
                .map(|action| {
                    let (id, idempotency_key) = session.ids();
                    Command {
                        id,
                        idempotency_key,
                        action,
                    }
                })
                .collect()
        };
        let p = session
            .propose_commands(wrap(setup_actions(&session.document())))
            .unwrap_or_else(|e| panic!("{e}"));
        session
            .commit(&crate::session::confirmed(&session, p.clone()))
            .unwrap_or_else(|e| panic!("{e}"));
        let storey = storey_for(&session.document()).unwrap_or_else(|| panic!());
        let ft = 12 * IN;
        let run = Run {
            points: vec![(0, 0), (8 * ft, 0), (8 * ft, 6 * ft), (0, 6 * ft)],
            nodes: Vec::new(),
            closed: true,
        };
        let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
        let p = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        session
            .commit(&crate::session::confirmed(&session, p.clone()))
            .unwrap_or_else(|e| panic!("{e}"));
        session.document()
    }

    #[test]
    fn a_total_sets_the_core_and_keeps_the_finishes() {
        let six = with_total(&catalog(), l(6 * IN)).unwrap_or_else(|e| panic!("{e}"));
        let t: Vec<(i64, Source)> = six
            .iter()
            .map(|x| (x.thickness.value.nanometers(), x.thickness.source))
            .collect();
        assert_eq!(
            t,
            [
                (IN / 2, Source::Proposed),
                (5 * IN, Source::UserStated),
                (IN / 2, Source::Proposed)
            ]
        );
        assert_eq!(total(&six), Ok(l(6 * IN)));
        let center = core_center(&six).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(center.value, l(3 * IN));
        assert_eq!(center.source, Source::Derived);
        assert_eq!(
            core_center(&catalog()).map(|c| c.value),
            Ok(l(9 * IN / 4)),
            "the catalog's 2 1/4 in"
        );
    }

    #[test]
    fn an_odd_core_puts_the_reference_line_off_the_grid() {
        // 4 1/16" total: core 3 1/16", center 2 1/32" from the left face.
        let odd = with_total(&catalog(), l(65 * IN / 16)).unwrap_or_else(|e| panic!("{e}"));
        let c = core_center(&odd).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(c.value, l(IN / 2 + 49 * IN / 32));
        assert_eq!(format_length(c.value), "~0'-2\"");
    }

    #[test]
    fn refused_thicknesses() {
        assert_eq!(
            with_total(&catalog(), l(IN)),
            Err("the total must exceed the other layers, 0'-1\"".to_string())
        );
        assert!(with_total(&catalog(), l(-IN)).is_err());
        let two_cores = vec![layer(IN, true), layer(IN, true)];
        assert_eq!(
            with_total(&two_cores, l(4 * IN)),
            Err("a total thickness needs exactly one core layer".to_string())
        );
        assert!(with_total(&[layer(IN, false)], l(4 * IN)).is_err());
        assert!(with_layer(&catalog(), 0, l(0)).is_err());
        assert!(with_layer(&catalog(), 3, l(IN)).is_err());
    }

    #[test]
    fn one_layer_stays_editable_on_its_own() {
        let five_eighths =
            with_layer(&catalog(), 2, l(5 * IN / 8)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(five_eighths[1], catalog()[1], "the core is untouched");
        assert_eq!(five_eighths[2].thickness.source, Source::UserStated);
        assert_eq!(total(&five_eighths), Ok(l(4 * IN + 5 * IN / 8)));
        // The reference line stays on the core center: 1/2 + 1 3/4.
        assert_eq!(
            core_center(&five_eighths).map(|c| c.value),
            Ok(l(9 * IN / 4))
        );
    }

    #[test]
    fn walls_with_the_same_layers_are_one_group() {
        let mut doc = four_walls();
        let groups = wall_groups(&doc);
        assert_eq!(groups.len(), 1);
        let labels: Vec<&str> = groups[0].walls.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["W-001", "W-002", "W-003", "W-004"]);
        assert!(proposed(&groups[0].layers));
        // Give W-003 its own layer set with a thicker core: two groups.
        let (w3, _) = groups[0].walls[2].clone();
        let set = doc.walls[&w3].layer_set;
        let mut own = doc.layer_sets[&set].clone();
        own.layers[1].thickness.value = l(11 * IN / 2);
        let id = Uuid::from_bytes([77; 16]);
        doc.layer_sets.insert(id, own);
        if let Some(w) = doc.walls.get_mut(&w3) {
            w.layer_set = id;
        }
        let groups = wall_groups(&doc);
        let labels: Vec<Vec<&str>> = groups
            .iter()
            .map(|g| g.walls.iter().map(|(_, l)| l.as_str()).collect())
            .collect();
        assert_eq!(labels, [vec!["W-001", "W-002", "W-004"], vec!["W-003"]]);
        let actions = set_layers(&groups[0], &groups[0].layers).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(actions.len(), 3);
        assert!(actions.iter().all(|a| a.kind() == "set_wall_layers"));
    }

    #[test]
    fn the_catalog_wall_at_a_total() {
        let project = Uuid::from_bytes([5; 16]);
        let (layers, left) = catalog_wall(project, l(6 * IN)).unwrap_or_else(|e| panic!("{e}"));
        let t: Vec<(i64, Source, bool)> = layers
            .iter()
            .map(|x| (x.thickness.value.nanometers(), x.thickness.source, x.core))
            .collect();
        assert_eq!(
            t,
            [
                (IN / 2, Source::Proposed, false),
                (5 * IN, Source::UserStated, true),
                (IN / 2, Source::Proposed, false)
            ]
        );
        assert_eq!((left.value, left.source), (l(3 * IN), Source::Derived));
        assert!(catalog_wall(project, l(IN)).is_err());
    }

    /// T-382: an approximate move leaves a node or a dimension Proposed.
    #[test]
    fn a_proposed_node_or_dimension_is_named_by_what_it_is() {
        let mut doc = four_walls();
        let w = doc.walls.iter().next().map(|(i, w)| (*i, w.clone()));
        let (id, wall) = w.unwrap_or_else(|| panic!("a wall"));
        let constraint = Uuid::from_bytes([77; 16]);
        let kind = archviz_core::ConstraintKind::Fixed {
            reference: archviz_core::Reference::WallCenter { wall: id },
            axis: archviz_core::Axis::X,
            value: l(12 * IN),
        };
        doc.constraints.insert(
            constraint,
            archviz_core::Constraint {
                kind: kind.clone(),
                status: archviz_core::ConstraintStatus::Driving,
                source: Source::Proposed,
                provenance: None,
            },
        );
        let result = serde_json::json!({"parameters": [
            {"collection": "nodes", "entity": wall.node_a, "label": null,
             "field": "/x", "proposed_display": "1'-0\""},
            {"collection": "constraints", "entity": constraint, "label": null,
             "field": "/kind/value", "proposed_display": "1'-0\""},
        ]});
        let rows = items(&doc, &result);
        let first = rows.first().unwrap_or_else(|| panic!("a row"));
        assert!(
            first.sentence.contains(&wall.label.to_string())
                && first
                    .sentence
                    .contains("end position along X: 1'-0\" proposed")
                && first
                    .sentence
                    .ends_with("move it an exact distance to confirm it"),
            "{}",
            first.sentence
        );
        assert!(matches!(first.select, Some(Entity::Wall(_))));
        assert_eq!(
            rows.get(1).map(|r| r.sentence.clone()),
            Some(format!(
                "{}: 1'-0\" proposed, type a value to confirm it",
                archviz_core::describe_constraint(&doc, &kind)
            ))
        );
    }

    #[test]
    fn a_row_is_a_sentence_with_what_to_select() {
        let doc = four_walls();
        let w = doc.walls.iter().next().map(|(i, w)| (*i, w.clone()));
        let (id, wall) = w.unwrap_or_else(|| panic!("a wall"));
        let result = serde_json::json!({"parameters": [
            {"collection": "layer_sets", "entity": wall.layer_set, "label": null,
             "field": "/layers/1/thickness", "proposed_display": "0'-3 1/2\""},
            {"collection": "walls", "entity": id, "label": wall.label.to_string(),
             "field": "/left_extent", "proposed_display": "0'-2 1/4\""},
            {"collection": "roofs", "entity": id, "label": null,
             "field": "/pitch", "proposed_display": null},
        ]});
        let rows = items(&doc, &result);
        let name = wall.label.to_string();
        assert_eq!(
            rows,
            [
                Row {
                    sentence: format!(
                        "{name} layer 2 (core) thickness: 0'-3 1/2\" proposed, type a value to confirm it"
                    ),
                    select: Some(Entity::Wall(id)),
                },
                Row {
                    sentence: format!(
                        "{name} reference line: 0'-2 1/4\" proposed, type a value to confirm it"
                    ),
                    select: Some(Entity::Wall(id)),
                },
                Row {
                    sentence: "roofs pitch: needs a value".to_string(),
                    select: Some(Entity::Roof(id)),
                },
            ]
        );
    }
}
