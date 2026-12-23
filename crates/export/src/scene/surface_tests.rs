//! T-585: the floor and ceiling materials exported for a document made
//! before slabs and ceilings could hold one are what they were.

use archviz_core::{Boundary, Uuid};

use super::*;
use crate::gltf::tests::{l_room, uid};

/// The L-room's one space, with a second beside it, and finishes set the
/// only way they could be before: on the rooms.
fn doc(floors: [Option<Uuid>; 2], ceiling: Option<Uuid>) -> Document {
    let mut doc = l_room(false);
    let first = uid(11, 0);
    let mut second = doc.spaces[&first].clone();
    second.name = "Second".into();
    doc.spaces.insert(uid(11, 1), second);
    for (space, floor) in [first, uid(11, 1)].into_iter().zip(floors) {
        let finishes = &mut doc.spaces.get_mut(&space).unwrap().finishes;
        finishes.floor = floor;
        finishes.ceiling = ceiling;
    }
    doc
}

fn slots(doc: &Document, id: Uuid, kind: &str) -> Vec<(String, Uuid)> {
    material_slots(doc, id, kind).into_iter().collect()
}

fn floor(m: Uuid) -> Vec<(String, Uuid)> {
    vec![("floor".to_string(), m)]
}

/// The rule before T-585, for each boundary a slab or a ceiling can have.
#[test]
fn an_existing_documents_floor_and_ceiling_materials_are_unchanged() {
    let (slab, lid) = (uid(12, 0), uid(15, 0));
    let (a, b, c) = (uid(6, 1), uid(6, 2), uid(6, 3));
    let one = Boundary::FromSpace { space: uid(11, 0) };
    let both = Boundary::FromSpaces {
        spaces: vec![uid(11, 0), uid(11, 1)],
    };
    let drawn = Boundary::Explicit { points: Vec::new() };
    type Case<'a> = (&'a Boundary, [Option<Uuid>; 2], Vec<(String, Uuid)>);
    let slabs: [Case<'_>; 6] = [
        (&one, [Some(a), Some(b)], floor(a)),
        (&one, [None, Some(b)], vec![]),
        (&both, [Some(a), Some(a)], floor(a)),
        (&both, [Some(a), Some(b)], vec![]),
        (&both, [Some(a), None], vec![]),
        (&drawn, [Some(a), Some(a)], vec![]),
    ];
    for (n, (boundary, floors, expected)) in slabs.into_iter().enumerate() {
        let mut doc = doc(floors, Some(c));
        doc.slabs.get_mut(&slab).unwrap().boundary = boundary.clone();
        assert_eq!(slots(&doc, slab, "slab"), expected, "slab case {n}");
    }
    // A ceiling reads a finish only when it is made from one room.
    for (boundary, expected) in [(&one, Some(c)), (&both, None), (&drawn, None)] {
        let mut doc = doc([Some(a), Some(a)], Some(c));
        doc.ceilings.get_mut(&lid).unwrap().boundary = boundary.clone();
        let expected: Vec<_> = expected
            .map(|m| ("ceiling".to_string(), m))
            .into_iter()
            .collect();
        assert_eq!(slots(&doc, lid, "ceiling"), expected, "{boundary:?}");
    }
}

#[test]
fn a_drawn_slabs_and_ceilings_own_material_is_exported() {
    let (slab, lid) = (uid(12, 0), uid(15, 0));
    let (a, b) = (uid(6, 1), uid(6, 2));
    let mut doc = doc([None, None], None);
    let drawn = Boundary::Explicit { points: Vec::new() };
    let s = doc.slabs.get_mut(&slab).unwrap();
    (s.boundary, s.material) = (drawn.clone(), Some(a));
    let c = doc.ceilings.get_mut(&lid).unwrap();
    (c.boundary, c.material) = (drawn, Some(b));
    assert_eq!(slots(&doc, slab, "slab"), floor(a));
    assert_eq!(slots(&doc, lid, "ceiling"), [("ceiling".to_string(), b)]);
}
