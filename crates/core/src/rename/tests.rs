use super::*;
use crate::command::tests::{cmd, genesis, set_storey};
use crate::command::{Action, Command, apply};
use crate::create::{CreateElementType, CreateMaterial, PlaceOccurrence};
use crate::document::{
    Authority, Clearance, DeclaredDimensions, Document, Placement, Properties, QuarterTurns,
    Source, Sourced,
};
use crate::grid::check_user_grid;
use crate::identity::Uuid;
use crate::length::Length;
use crate::log::{Event, History, LogEntry};
use crate::proposal::{ProposedAction, propose};
use crate::query::{QueryError, ReferenceRequest, resolve_reference};
use crate::view::{ViewContext, ViewFrame};

const IN: i64 = 25_400_000;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * IN)
}

fn stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn made(command: &Command) -> Uuid {
    Uuid::derive(command.idempotency_key, "command", "0")
}

struct Shop {
    doc: Document,
    material: Uuid,
    kind: Uuid,
    item: Uuid,
    commands: Vec<Command>,
}

/// A storey, the material "Oak", the type "Band saw" and one item of it.
fn shop() -> Shop {
    let storey = cmd(1, set_storey(None, "Ground"));
    let material = cmd(
        2,
        Action::CreateMaterial(CreateMaterial {
            name: "Oak".into(),
            tile_size: None,
            proxy: None,
            properties: Properties::new(),
        }),
    );
    let kind = cmd(
        3,
        Action::CreateElementType(CreateElementType {
            name: "Band saw".into(),
            declared_dimensions: DeclaredDimensions {
                width: inches(30),
                depth: inches(26),
                height: inches(68),
                authority: Authority::UserStatedExact,
            },
            fidelity: None,
            properties: Properties::new(),
            source: String::new(),
            license: String::new(),
        }),
    );
    let none = stated(inches(0));
    let item = cmd(
        4,
        Action::PlaceOccurrence(PlaceOccurrence {
            storey: made(&storey),
            element_type: made(&kind),
            placement: Placement::Floor {
                x: stated(inches(60)),
                y: stated(inches(36)),
                rotation: QuarterTurns::new(0).unwrap(),
                elevation: none.clone(),
            },
            clearance: Some(Clearance {
                front: none.clone(),
                back: none.clone(),
                left: none.clone(),
                right: none,
            }),
            fixed: false,
            overlap_allowed: false,
            light: None,
        }),
    );
    let commands = vec![storey, material, kind, item];
    let doc = commands
        .iter()
        .fold(genesis(), |doc, c| apply(&doc, c).unwrap());
    Shop {
        doc,
        material: made(&commands[1]),
        kind: made(&commands[2]),
        item: made(&commands[3]),
        commands,
    }
}

fn rename(n: u8, entity: Uuid, name: Option<&str>) -> Command {
    cmd(
        n,
        Action::RenameEntity(RenameEntity {
            entity,
            name: name.map(str::to_string),
        }),
    )
}

#[test]
fn a_type_and_a_material_take_the_new_name() {
    let s = shop();
    let doc = apply(&s.doc, &rename(9, s.kind, Some("Resaw"))).unwrap();
    assert_eq!(doc.element_types[&s.kind].name, "Resaw");
    let doc = apply(&doc, &rename(10, s.material, Some("White oak"))).unwrap();
    assert_eq!(doc.materials[&s.material].name, "White oak");
    // The item has no name of its own and follows its type.
    assert_eq!(doc.item_name(s.item), Some("Resaw"));
    check_user_grid(&rename(9, s.kind, Some("Resaw")).action).unwrap();
}

#[test]
fn an_items_own_name_overrides_its_types() {
    let s = shop();
    assert_eq!(s.doc.item_name(s.item), Some("Band saw"));
    let doc = apply(&s.doc, &rename(9, s.item, Some("Grandpa's saw"))).unwrap();
    assert_eq!(doc.item_name(s.item), Some("Grandpa's saw"));
    // Renaming the type leaves it, and the label is what it was.
    let doc = apply(&doc, &rename(10, s.kind, Some("Resaw"))).unwrap();
    assert_eq!(doc.item_name(s.item), Some("Grandpa's saw"));
    assert_eq!(
        doc.occurrences[&s.item].label,
        s.doc.occurrences[&s.item].label
    );
    // Null takes the own name off again.
    let doc = apply(&doc, &rename(11, s.item, None)).unwrap();
    assert_eq!(doc.occurrences[&s.item].name, None);
    assert_eq!(doc.item_name(s.item), Some("Resaw"));
}

#[test]
fn an_item_without_a_name_is_stored_as_before() {
    let s = shop();
    let json = crate::canonical::to_canonical_json(&s.doc).unwrap();
    let stored: serde_json::Value = serde_json::from_str(&json).unwrap();
    let item = &stored["occurrences"][s.item.to_string()];
    assert!(item.is_object());
    assert!(item.get("name").is_none(), "{item}");
}

#[test]
fn a_blank_name_an_unnamed_kind_and_an_unknown_entity_are_refused() {
    let s = shop();
    for (entity, name) in [
        (s.item, Some("")),
        (s.kind, Some("  ")),
        (s.kind, None),
        (s.material, None),
        (Uuid::from_bytes([9; 16]), Some("x")),
        // A storey is not renamed here: set_storey does that.
        (made(&s.commands[0]), Some("x")),
    ] {
        assert!(
            apply(&s.doc, &rename(9, entity, name)).is_err(),
            "{entity} {name:?}"
        );
    }
    let long = "n".repeat(201);
    let history = History::new(s.doc);
    let action = ProposedAction::Commands {
        commands: vec![rename(9, s.item, Some(&long))],
    };
    assert!(propose(&history, &action).is_err());
}

#[test]
fn a_rename_is_undone_and_redone() {
    let s = shop();
    let mut history = History::new(s.doc.clone());
    let mut sequence = 0;
    let mut apply_event = |history: &mut History, event: Event| {
        sequence += 1;
        history
            .apply_entry(&LogEntry {
                sequence,
                timestamp_ms: 1,
                actor: "u".into(),
                event,
            })
            .unwrap();
    };
    for command in [
        rename(9, s.item, Some("Mine")),
        rename(10, s.kind, Some("Resaw")),
    ] {
        let commit = Event::Commit {
            commands: vec![command],
            demoted: Vec::new(),
            group: None,
        };
        apply_event(&mut history, commit);
    }
    let renamed = history.document().clone();
    for _ in 0..2 {
        apply_event(&mut history, Event::Undo);
    }
    assert_eq!(history.document(), &s.doc);
    for _ in 0..2 {
        apply_event(&mut history, Event::Redo);
    }
    assert_eq!(history.document(), &renamed);
}

#[test]
fn an_item_is_found_by_its_own_name() -> Result<(), QueryError> {
    let s = shop();
    let doc = apply(&s.doc, &rename(9, s.item, Some("Grandpa"))).unwrap();
    let find = |name: &str| {
        resolve_reference(
            &doc,
            &ReferenceRequest {
                label: None,
                kind: None,
                name: Some(name.into()),
                pointed: false,
                selected: false,
                region: None,
                nearest_to: None,
                context: ViewContext {
                    frame: ViewFrame::Plan,
                    selection: Vec::new(),
                    hovered: None,
                },
                cursor: None,
            },
        )
    };
    let found = find("grandpa")?;
    assert_eq!(found.total, 1);
    // Its type still names it too.
    assert_eq!(find("band saw")?.total, 1);
    Ok(())
}
