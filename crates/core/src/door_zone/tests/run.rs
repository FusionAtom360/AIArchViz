//! A barn leaf slides past a junction where the wall carries straight on
//! (T-606, DEC-266). The geometry is that of the reported project: the
//! door's wall ends at a T with a wall behind it, and the next wall
//! continues the mount face.

use super::*;
use crate::defaults::MIN_JAMB_DISTANCE;
use crate::document::{Function, JoinType, Node, ViolationKind, Wall};
use crate::items::tests::{floor, put};
use crate::validity::validate;

const WEST: Uuid = wall_id(10);
const STEM: Uuid = wall_id(12);

const fn wall_id(n: u8) -> Uuid {
    Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, n])
}

fn node(doc: &mut Document, n: u8, x: i64, y: i64, join: JoinType) -> Uuid {
    let id = uid(1, n);
    doc.nodes.insert(
        id,
        Node {
            x: len(x * IN),
            y: len(y * IN),
            join,
            x_source: None,
            y_source: None,
        },
    );
    id
}

fn add_wall(doc: &mut Document, id: Uuid, label: usize, from: Uuid, to: Uuid, way: Direction) {
    let Some(mut w) = doc.walls.get(&WALL).cloned() else {
        panic!("no wall");
    };
    let mut labels = crate::identity::LabelAllocator::new();
    for _ in 0..label {
        w.label = labels.allocate("W").unwrap_or_else(|e| panic!("{e}"));
    }
    (w.node_a, w.node_b, w.direction) = (from, to, way);
    doc.walls.insert(id, w);
}

fn wall_of(doc: &mut Document, id: Uuid) -> &mut Wall {
    doc.walls.get_mut(&id).unwrap_or_else(|| panic!("no wall"))
}

/// The door's wall from x = 70 to 214 in at y = 118 in, the wall it
/// carries on into from x = 2 in, a stem going south from the junction, the
/// west walls, and the 60 by 80 in barn door at x = 90 in, sliding west on
/// the north face.
fn shop() -> (Document, Uuid) {
    let mut doc = base();
    let junction = node(&mut doc, 1, 70, 118, JoinType::T);
    node(&mut doc, 2, 214, 118, JoinType::T);
    let west = node(&mut doc, 20, 2, 118, JoinType::T);
    let south = node(&mut doc, 21, 70, 2, JoinType::T);
    let corner = node(&mut doc, 22, 2, 2, JoinType::L);
    let north = node(&mut doc, 23, 2, 430, JoinType::L);
    add_wall(&mut doc, WEST, 10, west, junction, Direction::PosX);
    add_wall(&mut doc, STEM, 12, south, junction, Direction::PosY);
    add_wall(&mut doc, wall_id(9), 9, west, corner, Direction::NegY);
    add_wall(&mut doc, wall_id(8), 8, north, west, Direction::NegY);
    let style = barn(HostEnd::NodeA, WallSide::Left);
    let door = door_nm(&mut doc, 1, WALL, 90 * IN, 60 * IN, Some(style));
    (doc, door)
}

/// The advisory violations of `doc`, each with its sorted entities.
fn found(doc: &Document) -> Vec<(ViolationKind, Vec<Uuid>)> {
    validate(doc, MIN_JAMB_DISTANCE)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|v| !v.key.kind.blocks_commit())
        .map(|v| (v.key.kind, v.key.entities))
        .collect()
}

fn key(kind: ViolationKind, mut ids: Vec<Uuid>) -> (ViolationKind, Vec<Uuid>) {
    ids.sort();
    (kind, ids)
}

/// The free wall beside the slide-side jamb, in nm.
fn free(doc: &Document, door: Uuid) -> i64 {
    barn_of(doc, door).free.nanometers()
}

#[test]
fn a_leaf_slides_on_along_the_wall_that_carries_the_face_on() {
    let (doc, door) = shop();
    assert_eq!(found(&doc), vec![]);
    // Up to the west wall's face at x = 4 in.
    assert_eq!(free(&doc, door), 86 * IN);
}

#[test]
fn a_continuing_wall_drawn_the_other_way_counts_too() {
    let (mut doc, door) = shop();
    let w = wall_of(&mut doc, WEST);
    std::mem::swap(&mut w.node_a, &mut w.node_b);
    w.direction = Direction::NegX;
    assert_eq!(found(&doc), vec![]);
    assert_eq!(free(&doc, door), 86 * IN);
    // An opening on it, its start the greater x, 24 to 48 in.
    let window = door_nm(&mut doc, 2, WEST, 48 * IN, 24 * IN, None);
    assert_eq!(
        found(&doc),
        vec![key(ViolationKind::BarnSlide, vec![door, window])]
    );
}

#[test]
fn an_item_and_an_opening_in_the_leafs_path_are_still_reported() {
    // A 48 x 24 in box against the north face of the continuing wall.
    let (mut doc, door) = shop();
    let item = put(&mut doc, 1, floor(0, 0, 0), (0, 0));
    if let Some(o) = doc.occurrences.get_mut(&item) {
        o.center = pt(54, 132);
    }
    assert_eq!(
        found(&doc),
        vec![key(ViolationKind::DoorClearance, vec![door, item])]
    );
    // An opening of the continuing wall where the leaf goes, x = 24 to 48.
    let (mut doc, door) = shop();
    let window = door_nm(&mut doc, 2, WEST, 24 * IN, 24 * IN, None);
    assert_eq!(
        found(&doc),
        vec![key(ViolationKind::BarnSlide, vec![door, window])]
    );
}

#[test]
fn a_wall_standing_out_from_the_mount_face_ends_the_free_wall() {
    let (mut doc, door) = shop();
    // A wall going north from the junction.
    let top = node(&mut doc, 24, 70, 200, JoinType::FreeEnd);
    let junction = uid(1, 1);
    add_wall(&mut doc, wall_id(13), 13, junction, top, Direction::PosY);
    assert_eq!(free(&doc, door), 20 * IN);
    assert_eq!(
        found(&doc),
        vec![
            key(ViolationKind::DoorClearance, vec![door, wall_id(13)]),
            key(ViolationKind::BarnSlide, vec![door]),
        ]
    );
}

#[test]
fn a_wall_that_cannot_carry_the_leaf_ends_the_free_wall() {
    let too_short = |change: &dyn Fn(&mut Wall)| {
        let (mut doc, door) = shop();
        change(wall_of(&mut doc, WEST));
        assert_eq!(free(&doc, door), 20 * IN);
        assert_eq!(found(&doc), vec![key(ViolationKind::BarnSlide, vec![door])]);
    };
    // Demolished.
    too_short(&|w| w.function = Function::Demolished);
    // Its face an inch behind the door wall's.
    too_short(&|w| w.left_extent = sourced(IN));
    // Starting above the sill.
    too_short(&|w| w.base_offset = sourced(12 * IN));
}
