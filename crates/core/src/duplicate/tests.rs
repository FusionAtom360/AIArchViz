use super::*;
use crate::canonical::to_canonical_json;
use crate::color_temperature::color_temperature_id;
use crate::command::Command;
use crate::document::{Light, LightKind, Occurrence, WallSide};
use crate::items::footprint;
use crate::items::tests::{BOX, IN, base, floor, len, on_wall, pt, put, sourced, uid};
use crate::log::{Event, History, LogEntry};

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
}

fn entry(sequence: u64, event: Event) -> LogEntry {
    LogEntry {
        sequence,
        timestamp_ms: 1_764_000_000_000,
        actor: "user".into(),
        event,
    }
}

const KEY: Uuid = Uuid::from_bytes([77; 16]);

/// Commits what pasting `item` does, as one transaction, and returns the
/// history and the copy's id.
fn paste(doc: &Document, item: &CopiedItem, at: Option<Point>) -> (History, Uuid) {
    let actions = item.paste(doc, at, KEY).unwrap_or_else(|e| panic!("{e}"));
    let commands = actions
        .into_iter()
        .enumerate()
        .map(|(n, action)| {
            let n = u8::try_from(n).unwrap_or(u8::MAX);
            Command {
                id: uid(70, n),
                idempotency_key: if n == 0 { KEY } else { uid(71, n) },
                action,
            }
        })
        .collect();
    let mut history = History::new(doc.clone());
    let event = Event::Commit {
        commands,
        demoted: Vec::new(),
        group: None,
    };
    history
        .apply_entry(&entry(1, event))
        .unwrap_or_else(|e| panic!("{e}"));
    (history, Uuid::derive(KEY, "command", "0"))
}

fn copied(doc: &Document, id: Uuid) -> CopiedItem {
    CopiedItem::of(doc, id).unwrap_or_else(|| panic!("an item"))
}

fn got(history: &History, id: Uuid) -> Occurrence {
    history.document().occurrences[&id].clone()
}

/// A turned floor item with a light, flags, a model slot and a color
/// temperature slot.
fn furnished() -> (Document, Uuid) {
    let mut doc = base();
    let other = uid(13, 9);
    doc.element_types
        .insert(other, doc.element_types[&BOX].clone());
    let id = put(&mut doc, 1, floor(60, 60, 1), (60, 60));
    if let Some(o) = doc.occurrences.get_mut(&id) {
        o.fixed = true;
        o.overlap_allowed = true;
        o.clearance.front = sourced(6 * IN);
        o.light = Some(Light {
            kind: LightKind::Spot,
            lumens: Sourced {
                value: 1200,
                source: Source::UserStated,
            },
            kelvin: Sourced {
                value: 4000,
                source: Source::UserStated,
            },
            cone: Some(Sourced {
                value: 45,
                source: Source::UserStated,
            }),
            ies: None,
        });
    }
    let warm = color_temperature_id(2700);
    let cool = color_temperature_id(5000);
    for (slot, kind, options, selected) in [
        (1, VariantKind::Model, vec![BOX, other], other),
        (2, VariantKind::ColorTemperature, vec![warm, cool], cool),
    ] {
        doc.variant_slots.insert(
            uid(15, slot),
            crate::document::VariantSlot {
                owner: id,
                kind,
                face: None,
                options,
                selected,
            },
        );
    }
    (doc, id)
}

/// The options and choice of each of `owner`'s slots.
fn slots(doc: &Document, owner: Uuid) -> Vec<(VariantKind, Vec<Uuid>, Uuid)> {
    let mut found: Vec<_> = doc
        .variant_slots
        .values()
        .filter(|s| s.owner == owner)
        .map(|s| (s.kind, s.options.clone(), s.selected))
        .collect();
    found.sort_by_key(|s| s.2);
    found
}

#[test]
fn a_copy_keeps_the_items_own_name() {
    let (mut doc, id) = furnished();
    if let Some(o) = doc.occurrences.get_mut(&id) {
        o.name = Some("Old Reliable".into());
    }
    let (history, copy) = paste(&doc, &copied(&doc, id), Some(pt(150, 90)));
    assert_eq!(got(&history, copy).name.as_deref(), Some("Old Reliable"));
    assert_eq!(slots(history.document(), copy), slots(&doc, id));
}

#[test]
fn a_pasted_copy_keeps_type_rotation_mounting_and_choices_and_undoes() {
    let (doc, id) = furnished();
    let item = copied(&doc, id);
    let (mut history, copy) = paste(&doc, &item, Some(pt(150, 90)));
    let (old, new) = (doc.occurrences[&id].clone(), got(&history, copy));
    assert_eq!(new.element_type, old.element_type);
    assert_eq!(new.storey, old.storey);
    assert_eq!(new.clearance, old.clearance);
    assert_eq!(new.light, old.light);
    assert_eq!(
        (new.fixed, new.overlap_allowed),
        (old.fixed, old.overlap_allowed)
    );
    assert_eq!(new.center, pt(150, 90));
    let Placement::Floor {
        x,
        y,
        rotation,
        elevation,
    } = new.placement
    else {
        panic!("floor");
    };
    assert_eq!((x.value, x.source), (len(150 * IN), Source::Proposed));
    assert_eq!((y.value, y.source), (len(90 * IN), Source::Proposed));
    assert_eq!((rotation.turns(), elevation), (1, sourced(0)));
    let after = history.document();
    assert_eq!(slots(after, copy), slots(&doc, id));
    assert_eq!(after.occurrences[&id], old, "the original is untouched");

    history
        .apply_entry(&entry(2, Event::Undo))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(bytes(history.document()), bytes(&doc), "one undo, all gone");
}

#[test]
fn a_copy_outlives_its_original_and_keeps_a_ceiling_mount() {
    let mut doc = base();
    let id = put(
        &mut doc,
        1,
        Placement::CeilingMounted {
            x: sourced(50 * IN),
            y: sourced(50 * IN),
            rotation: crate::document::QuarterTurns::new(3).unwrap_or_default(),
        },
        (50, 50),
    );
    let item = copied(&doc, id);
    doc.occurrences.remove(&id);
    let (history, copy) = paste(&doc, &item, Some(pt(10, 20)));
    let new = got(&history, copy);
    assert!(matches!(
        new.placement,
        Placement::CeilingMounted { rotation, .. } if rotation.turns() == 3
    ));
    assert_eq!(new.center, pt(10, 20));
}

#[test]
fn a_duplicate_lands_beside_the_original_clear_of_other_items() {
    let mut doc = base();
    // 48 x 24 box, 6 in clear on its left: a step is 54 in.
    let id = put(&mut doc, 1, floor(60, 60, 0), (60, 60));
    if let Some(o) = doc.occurrences.get_mut(&id) {
        o.clearance.left = sourced(6 * IN);
    }
    let item = copied(&doc, id);
    let (history, first) = paste(&doc, &item, None);
    assert_eq!(got(&history, first).center, pt(114, 60));
    // An item already in that place: the copy goes one step further.
    put(&mut doc, 2, floor(114, 60, 0), (114, 60));
    let (history, second) = paste(&doc, &item, None);
    assert_eq!(got(&history, second).center, pt(168, 60));
    let after = history.document();
    let (a, b) = (footprint(after, id), footprint(after, second));
    assert!(a.is_ok_and(|a| b.is_ok_and(|b| a.max.x <= b.min.x)));
}

#[test]
fn a_wall_mounted_copy_stays_on_its_wall() {
    let mut doc = base();
    let id = put(&mut doc, 1, on_wall(WallSide::Left, 60, 40), (60, 14));
    let item = copied(&doc, id);
    // Only the pointer's place along the wall counts.
    let (history, copy) = paste(&doc, &item, Some(pt(150, 100)));
    let new = got(&history, copy);
    let Placement::WallMounted {
        wall,
        side,
        offset,
        elevation,
        ..
    } = new.placement
    else {
        panic!("on the wall");
    };
    assert_eq!((wall, side), (uid(2, 1), WallSide::Left));
    assert_eq!(offset.value, len(150 * IN));
    assert_eq!(elevation, sourced(40 * IN));
    assert_eq!(new.center, pt(150, 14));
    // Beside it: one width along the wall.
    let (history, copy) = paste(&doc, &item, None);
    assert_eq!(got(&history, copy).center, pt(108, 14));
}

#[test]
fn a_copy_whose_type_is_gone_is_refused() {
    let mut doc = base();
    let id = put(&mut doc, 1, floor(60, 60, 0), (60, 60));
    let item = copied(&doc, id);
    doc.occurrences.remove(&id);
    doc.element_types.remove(&BOX);
    let refused = item.paste(&doc, None, KEY);
    assert_eq!(refused, Err(CommandError::UnknownEntity(BOX)));
    assert_eq!(CopiedItem::of(&doc, id), None);
}
