use super::*;
use crate::canonical::to_canonical_json;
use crate::document::{Building, Project, Source, VariantKind, VariantSlot};

pub(crate) fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

pub(crate) fn genesis() -> Document {
    let mut doc = Document::new(
        Project {
            id: uid(1),
            name: "Shop".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: uid(2),
            name: "Main".into(),
        },
    );
    doc.variant_slots.insert(
        uid(10),
        VariantSlot {
            owner: uid(1),
            kind: VariantKind::Material,
            face: None,
            options: vec![uid(11), uid(12)],
            selected: uid(11),
        },
    );
    doc
}

pub(crate) fn cmd(n: u8, action: Action) -> Command {
    Command {
        id: Uuid::derive(uid(0xC0), "id", &n.to_string()),
        idempotency_key: Uuid::derive(uid(0xC0), "key", &n.to_string()),
        action,
    }
}

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: Length::from_nanometers(nm),
        source: Source::UserStated,
    }
}

pub(crate) fn set_storey(storey: Option<Uuid>, name: &str) -> Action {
    Action::SetStorey(SetStorey {
        storey,
        name: name.into(),
        elevation: sourced(0),
        floor_to_floor: sourced(3_048_000_000),
        default_ceiling_height: sourced(2_743_200_000),
    })
}

pub(crate) fn create_node(x: i64, y: i64) -> Action {
    Action::CreateNode(CreateNode {
        x: Length::from_nanometers(x),
        y: Length::from_nanometers(y),
    })
}

#[test]
fn create_node_uses_the_derived_id() {
    let c = cmd(1, create_node(5, -7));
    let doc = apply(&genesis(), &c);
    let expected_id = Uuid::derive(c.idempotency_key, "command", "0");
    let node = doc
        .as_ref()
        .ok()
        .and_then(|d| d.nodes.get(&expected_id))
        .cloned();
    assert_eq!(
        node,
        Some(Node {
            x: Length::from_nanometers(5),
            y: Length::from_nanometers(-7),
            join: JoinType::Isolated,
            x_source: None,
            y_source: None,
        })
    );
    // The same command again collides with its own earlier result.
    let again = doc.and_then(|d| apply(&d, &c));
    assert_eq!(again, Err(CommandError::IdCollision(expected_id)));
}

#[test]
fn set_storey_creates_then_updates() {
    let c = cmd(1, set_storey(None, "Ground"));
    let id = Uuid::derive(c.idempotency_key, "command", "0");
    let created = apply(&genesis(), &c);
    assert_eq!(
        created
            .as_ref()
            .map(|d| d.storeys.get(&id).map(|s| s.name.clone())),
        Ok(Some("Ground".to_string()))
    );
    let renamed = created.and_then(|d| apply(&d, &cmd(2, set_storey(Some(id), "Level 1"))));
    assert_eq!(
        renamed
            .as_ref()
            .map(|d| (d.storeys.len(), d.storeys.get(&id).map(|s| s.name.clone()))),
        Ok((1, Some("Level 1".to_string())))
    );
    assert_eq!(
        apply(&genesis(), &cmd(3, set_storey(Some(uid(99)), "Nope"))),
        Err(CommandError::UnknownEntity(uid(99)))
    );
}

#[test]
fn set_variant_selection_checks_the_options() {
    let select = |slot, selected| {
        cmd(
            1,
            Action::SetVariantSelection(SetVariantSelection { slot, selected }),
        )
    };
    let doc = apply(&genesis(), &select(uid(10), uid(12)));
    assert_eq!(
        doc.map(|d| d.variant_slots.get(&uid(10)).map(|s| s.selected)),
        Ok(Some(uid(12)))
    );
    assert_eq!(
        apply(&genesis(), &select(uid(10), uid(13))),
        Err(CommandError::InvalidOption {
            slot: uid(10),
            option: uid(13)
        })
    );
    assert_eq!(
        apply(&genesis(), &select(uid(9), uid(12))),
        Err(CommandError::UnknownEntity(uid(9)))
    );
}

#[test]
fn set_project_units() {
    let c = cmd(
        1,
        Action::SetProjectUnits(SetProjectUnits {
            default_unit: ProjectUnit::Feet,
        }),
    );
    assert_eq!(
        apply(&genesis(), &c).map(|d| d.project.default_unit),
        Ok(ProjectUnit::Feet)
    );
}

/// A document with one storey and a solved +X wall from (0,0) to (20 ft, 0).
pub(crate) fn with_wall() -> (Document, Uuid, Uuid) {
    use crate::document::{
        Axis, Constraint, ConstraintKind, ConstraintStatus, Direction, Function, Layer, LayerSet,
        Wall, WallTop,
    };
    let mut doc = genesis();
    let ft = |n: i64| Length::from_nanometers(n * 304_800_000);
    let (a, b, wall, storey, layers) = (uid(20), uid(21), uid(22), uid(23), uid(24));
    doc.storeys.insert(
        storey,
        Storey {
            name: "Ground".into(),
            elevation: sourced(0),
            floor_to_floor: sourced(3_048_000_000),
            default_ceiling_height: sourced(2_743_200_000),
        },
    );
    doc.nodes.insert(
        a,
        Node {
            x: ft(0),
            y: ft(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.nodes.insert(
        b,
        Node {
            x: ft(20),
            y: ft(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.layer_sets.insert(
        layers,
        LayerSet {
            name: "Stud".into(),
            layers: vec![Layer {
                material: uid(25),
                thickness: sourced(114_300_000),
                core: true,
            }],
        },
    );
    let mut labels = crate::identity::LabelAllocator::new();
    doc.walls.insert(
        wall,
        Wall {
            label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
            storey,
            node_a: a,
            node_b: b,
            direction: Direction::PosX,
            layer_set: layers,
            left_extent: sourced(57_150_000),
            base_offset: sourced(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::New,
        },
    );
    for (n, node, axis, value) in [
        (26, a, Axis::X, ft(0)),
        (27, a, Axis::Y, ft(0)),
        (28, b, Axis::X, ft(20)),
    ] {
        doc.constraints.insert(
            uid(n),
            Constraint {
                kind: ConstraintKind::Fixed {
                    reference: Reference::Node { node },
                    axis,
                    value,
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
    }
    (doc, wall, a)
}

fn create_opening(kind: OpeningKind, host: Uuid, from: Uuid, sizes: Option<i64>) -> Action {
    Action::CreateOpening(CreateOpening {
        kind,
        host,
        reference: Reference::Node { node: from },
        anchor: OpeningEdge::Start,
        offset: sourced(1_219_200_000),
        width: sizes.map(sourced),
        height: sizes.map(sourced),
        sill: sizes.map(|_| sourced(0)),
        centered: false,
    })
}

#[test]
fn create_opening_applies_proposed_defaults() -> Result<(), CommandError> {
    let (doc, wall, a) = with_wall();
    let c = cmd(1, create_opening(OpeningKind::Window, wall, a, None));
    let id = Uuid::derive(c.idempotency_key, "command", "0");
    let doc = apply(&doc, &c)?;
    let o = doc.openings.get(&id).cloned();
    let defaults = crate::defaults::opening_size(OpeningKind::Window);
    let proposed = |value| Sourced {
        value,
        source: Source::Proposed,
    };
    assert_eq!(
        o.as_ref().map(|o| o.width.clone()),
        Some(proposed(defaults.width))
    );
    assert_eq!(
        o.as_ref().map(|o| o.height.clone()),
        Some(proposed(defaults.height))
    );
    assert_eq!(
        o.as_ref().map(|o| o.sill.clone()),
        Some(proposed(defaults.sill))
    );
    // Placed and solved: start is 4 ft from the wall's start node.
    assert_eq!(
        o.map(|o| o.start),
        Some(Length::from_nanometers(1_219_200_000))
    );
    Ok(())
}

#[test]
fn create_opening_keeps_stated_sizes_and_checks_the_host() -> Result<(), CommandError> {
    let (doc, wall, a) = with_wall();
    let c = cmd(
        1,
        create_opening(OpeningKind::Door, wall, a, Some(762_000_000)),
    );
    let id = Uuid::derive(c.idempotency_key, "command", "0");
    let after = apply(&doc, &c)?;
    let o = after.openings.get(&id).cloned();
    assert_eq!(
        o.as_ref().map(|o| o.width.clone()),
        Some(sourced(762_000_000))
    );
    assert_eq!(o.map(|o| (o.kind, o.host)), Some((OpeningKind::Door, wall)));
    assert_eq!(
        apply(
            &doc,
            &cmd(2, create_opening(OpeningKind::Door, uid(99), a, None))
        ),
        Err(CommandError::UnknownEntity(uid(99)))
    );
    Ok(())
}

/// T-506: the last two commands of 8.2 are implemented, so every one of
/// the 20 is, and a command's own errors replace NotYetImplemented.
#[test]
fn every_v1_command_is_implemented() {
    let apply_operator = Action::ApplyOperator(ApplyOperator {
        operator: "baseboard".into(),
        version: 1,
        parameters: Default::default(),
        targets: vec![uid(99)],
    });
    let remove_operator = Action::RemoveOperator(RemoveOperator { feature: uid(98) });
    assert_eq!(
        apply(&genesis(), &cmd(1, apply_operator)),
        Err(CommandError::UnknownEntity(uid(99)))
    );
    assert_eq!(
        apply(&genesis(), &cmd(2, remove_operator)),
        Err(CommandError::UnknownEntity(uid(98)))
    );
}

/// Q-82 (a): RemoveConstraint removes exactly that constraint, refuses
/// an unknown id, and refuses while an Equal names it.
#[test]
fn remove_constraint_removes_it_unless_an_equal_names_it() -> Result<(), CommandError> {
    use crate::document::{Axis, Constraint, ConstraintKind, ConstraintStatus};
    let (mut doc, wall, a) = with_wall();
    let remove = |n: u8, id: Uuid| {
        cmd(
            n,
            Action::RemoveConstraint(RemoveConstraint { constraint: id }),
        )
    };
    let after = apply(&doc, &remove(1, uid(28)))?;
    assert!(!after.constraints.contains_key(&uid(28)));
    let mut expected = doc.clone();
    expected.constraints.remove(&uid(28));
    assert_eq!(after, expected, "nothing else changes");
    assert_eq!(
        apply(&doc, &remove(2, uid(99))),
        Err(CommandError::UnknownEntity(uid(99)))
    );
    // Two distances and an Equal naming them.
    let distance = |value: i64| Constraint {
        kind: ConstraintKind::Distance {
            a: Reference::Node { node: a },
            b: Reference::WallCenter { wall },
            axis: Axis::X,
            value: Length::from_nanometers(value),
            tolerance: None,
        },
        status: ConstraintStatus::Driving,
        source: Source::UserStated,
        provenance: None,
    };
    doc.constraints.insert(uid(40), distance(0));
    doc.constraints.insert(uid(41), distance(0));
    doc.constraints.insert(
        uid(42),
        Constraint {
            kind: ConstraintKind::Equal {
                first: uid(40),
                second: uid(41),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    for id in [uid(40), uid(41)] {
        assert_eq!(
            apply(&doc, &remove(3, id)),
            Err(CommandError::ConstraintInUse {
                constraint: id,
                by: uid(42)
            })
        );
    }
    // Remove the Equal first, then either distance goes.
    let without_equal = apply(&doc, &remove(4, uid(42)))?;
    let without = apply(&without_equal, &remove(5, uid(40)))?;
    assert!(!without.constraints.contains_key(&uid(40)));
    assert!(without.constraints.contains_key(&uid(41)));
    Ok(())
}

#[test]
fn remove_constraint_wire_form() -> Result<(), String> {
    let c = cmd(
        1,
        Action::RemoveConstraint(RemoveConstraint { constraint: uid(7) }),
    );
    let text = to_canonical_json(&c).map_err(|e| e.to_string())?;
    assert!(
        text.contains(&format!(r#""args":{{"constraint":"{}"}}"#, uid(7))),
        "{text}"
    );
    assert!(text.contains(r#""kind":"remove_constraint""#), "{text}");
    let back: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(back, c);
    let empty = text.replace(&format!(r#"{{"constraint":"{}"}}"#, uid(7)), "{}");
    assert!(serde_json::from_str::<Command>(&empty).is_err());
    Ok(())
}

#[test]
fn wire_form_is_flat_and_round_trips() -> Result<(), String> {
    let c = cmd(1, create_node(1, 2));
    let text = to_canonical_json(&c).map_err(|e| e.to_string())?;
    assert_eq!(
        text,
        format!(
            r#"{{"args":{{"x":1,"y":2}},"id":"{}","idempotency_key":"{}","kind":"create_node"}}"#,
            c.id, c.idempotency_key
        )
    );
    let back: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(back, c);
    let empty = cmd(
        2,
        Action::SetProjectUnits(SetProjectUnits {
            default_unit: ProjectUnit::Feet,
        }),
    );
    let text = to_canonical_json(&empty).map_err(|e| e.to_string())?;
    assert!(
        text.contains(r#""args":{"default_unit":"feet"},"#),
        "{text}"
    );
    let back: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(back, empty);
    Ok(())
}

#[test]
fn wire_form_rejects_bad_commands() {
    let base = serde_json::json!({
        "id": uid(1), "idempotency_key": uid(2), "kind": "create_node", "args": {"x": 1, "y": 2}
    });
    let parse = |v: Value| serde_json::from_value::<Command>(v).is_ok();
    assert!(parse(base.clone()));
    let mut extra = base.clone();
    extra["extra"] = 1.into();
    assert!(!parse(extra));
    let mut kind = base.clone();
    kind["kind"] = "teleport".into();
    assert!(!parse(kind));
    let mut args = base.clone();
    args["args"]["z"] = 3.into();
    assert!(!parse(args));
    let mut missing = base;
    if let Some(o) = missing.as_object_mut() {
        o.remove("idempotency_key");
    }
    assert!(!parse(missing));
}

/// The canonical document after one fixed command. A golden file makes
/// the result identical across runs, processes and machines.
#[test]
fn apply_result_golden() -> Result<(), String> {
    let doc = apply(&genesis(), &cmd(1, create_node(25_400_000, -12_700_000)))
        .map_err(|e| e.to_string())?;
    let text = to_canonical_json(&doc).map_err(|e| e.to_string())?;
    insta::assert_binary_snapshot!("create_node_result.json", text.into_bytes());
    Ok(())
}

#[test]
fn same_command_twice_in_one_process_agrees() -> Result<(), String> {
    let c = cmd(1, set_storey(None, "Ground"));
    let a = apply(&genesis(), &c).map_err(|e| e.to_string())?;
    let b = apply(&genesis(), &c).map_err(|e| e.to_string())?;
    assert_eq!(
        to_canonical_json(&a).map_err(|e| e.to_string())?,
        to_canonical_json(&b).map_err(|e| e.to_string())?
    );
    Ok(())
}
