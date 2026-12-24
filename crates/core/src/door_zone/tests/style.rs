//! The advisory `opening_style` violation (T-651).

use super::*;
use crate::document::ViolationKind;
use crate::query::{ViolationItem, list_violations};
use crate::validity::{Detail, Violation, blocks_commit, validate};

fn styles(doc: &Document) -> Vec<Violation> {
    validate(doc, defaults::MIN_JAMB_DISTANCE)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|v| v.key.kind == ViolationKind::OpeningStyle)
        .collect()
}

/// [`base`] with one opening of `kind`, `width` by `height` inches.
fn one(kind: OpeningKind, style: OpeningStyle, width: i64, height: i64) -> (Document, Uuid) {
    let mut doc = base();
    let id = door_nm(&mut doc, 1, WALL, 60 * IN, width * IN, Some(style));
    if let Some(o) = doc.openings.get_mut(&id) {
        o.kind = kind;
        o.height = sourced(height * IN);
    }
    (doc, id)
}

fn why(found: &[Violation]) -> &str {
    match found {
        [
            Violation {
                detail: Detail::StyleDoesNotFit { why },
                ..
            },
        ] => why,
        other => panic!("{other:?}"),
    }
}

/// REVIEW-5 H-6: each commits, and each is now said.
#[test]
fn an_opening_that_does_not_fit_its_style_is_advisory() {
    let door = OpeningKind::Door;
    let swing = || hinged(HostEnd::NodeA, WallSide::Left, 90);
    let mut rail = barn(HostEnd::NodeB, WallSide::Left);
    if let OpeningStyle::Barn { rail_height, .. } = &mut rail {
        rail_height.value = len(IN / 16);
    }
    let cases = [
        (one(door, swing(), 12, 80), "six panels"),
        (one(door, swing(), 32, 30), "six panels"),
        (
            one(OpeningKind::Window, OpeningStyle::Slider2, 4, 4),
            "too narrow",
        ),
        (one(door, rail, 36, 80), "below the top of the leaf"),
    ];
    for ((doc, id), expected) in cases {
        let found = styles(&doc);
        let said = why(&found);
        assert!(said.contains(expected), "{said}");
        assert_eq!(found[0].key.entities, [id]);
        assert!(!blocks_commit(&found));

        let listed = list_violations(&doc, None).unwrap_or_else(|e| panic!("{e}"));
        let named = listed.items.iter().any(|item| {
            matches!(
                item,
                ViolationItem::Violation {
                    kind: ViolationKind::OpeningStyle,
                    entities,
                    ..
                } if entities[0].label == Some(crate::describe_opening(&doc, id))
            )
        });
        assert!(named, "{:?}", listed.items);
    }
}

#[test]
fn a_style_that_fits_or_is_not_drawn_is_not_reported() {
    let swing = hinged(HostEnd::NodeA, WallSide::Left, 90);
    let (fits, _) = one(OpeningKind::Door, swing.clone(), 36, 80);
    assert_eq!(styles(&fits), []);
    let (mut gone, _) = one(OpeningKind::Door, swing, 12, 80);
    if let Some(w) = gone.walls.get_mut(&WALL) {
        w.function = crate::document::Function::Demolished;
    }
    assert_eq!(styles(&gone), []);
    // No room to slide is `barn_slide`'s alone.
    let (mut tight, _) = one(
        OpeningKind::Door,
        barn(HostEnd::NodeB, WallSide::Left),
        36,
        80,
    );
    if let Some(OpeningStyle::Barn { overlap, .. }) = tight
        .openings
        .values_mut()
        .next()
        .and_then(|o| o.style.as_mut())
    {
        overlap.value = len(200 * IN);
    }
    assert_eq!(styles(&tight), []);
}
