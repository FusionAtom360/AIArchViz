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
    let five_eighths = with_layer(&catalog(), 2, l(5 * IN / 8)).unwrap_or_else(|e| panic!("{e}"));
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
