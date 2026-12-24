//! T-584: the L-room with other material options inside and outside its west
//! and south walls.
//!
//! `cargo test -p archviz-xtask -- --ignored g23_package --nocapture` writes
//! `target/g23`, the room the owner looks at for the gate. The UE automation
//! run loads the same room (`ArchViz.WallFacesRoom`).

use std::path::Path;

use archviz_core::{
    Direction, Document, Fixture, Length, Material, ProxyValues, Uuid, VariantKind, VariantSlot,
    Wall, WallSide,
};

use super::color_temperature::add;
use super::glass::{IN, bookmark, l_room, scratch, write};

fn id(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

/// A plain material of one color.
pub(super) fn paint(doc: &mut Document, n: u8, name: &str, color: [u8; 3]) -> Result<Uuid, String> {
    let proxy = ProxyValues::new(color, 800, 0).ok_or("values out of range")?;
    doc.materials.insert(
        id(n),
        Material {
            name: name.to_string(),
            asset: None,
            tile_size: None,
            fidelity: archviz_core::Fidelity::Proxy,
            proxy,
            transparency: None,
            properties: Default::default(),
        },
    );
    Ok(id(n))
}

/// The wall along the given line: at `x = 0` (west) or `y = 0` (south).
pub(super) fn wall_on_axis(doc: &Document, west: bool) -> Result<(Uuid, Wall), String> {
    let zero = |n: &Uuid| {
        doc.nodes
            .get(n)
            .is_some_and(|n| (if west { n.x } else { n.y }).nanometers() == 0)
    };
    doc.walls
        .iter()
        .find(|(_, w)| zero(&w.node_a) && zero(&w.node_b))
        .map(|(id, w)| (*id, w.clone()))
        .ok_or_else(|| "the L-room has no such wall".to_string())
}

/// Two options on each face of the west and south walls, the first shown:
/// white or green inside, red or blue outside.
fn room(mut doc: Document) -> Result<Document, String> {
    let inside = [
        paint(&mut doc, 220, "White paint", [225, 222, 215])?,
        paint(&mut doc, 221, "Sage green", [120, 160, 110])?,
    ];
    let outside = [
        paint(&mut doc, 222, "Brick red", [165, 70, 50])?,
        paint(&mut doc, 223, "Siding blue", [55, 95, 160])?,
    ];
    for (n, west) in [(230, true), (232, false)] {
        let (wall, w) = wall_on_axis(&doc, west)?;
        // The room is east of the west wall and north of the south one.
        let into = if west {
            Direction::NegY
        } else {
            Direction::PosX
        };
        let (in_face, out_face) = if w.direction == into {
            (WallSide::Left, WallSide::Right)
        } else {
            (WallSide::Right, WallSide::Left)
        };
        for (at, face, options) in [(n, in_face, inside), (n + 1, out_face, outside)] {
            doc.variant_slots.insert(
                id(at),
                VariantSlot {
                    owner: wall,
                    kind: VariantKind::Material,
                    face: Some(face),
                    options: options.to_vec(),
                    selected: options[0],
                },
            );
        }
    }
    let can = Fixture::can_light(Length::from_nanometers(6 * IN)).map_err(|e| e.to_string())?;
    add(&mut doc, can, 101, &[(60, 48), (180, 48)])?;
    doc.camera_bookmarks.clear();
    // Keys 1 to 4, in feet, the heading counterclockwise from east.
    bookmark(&mut doc, 1, "1 Inside, facing the west wall", (6, 3), 180);
    bookmark(&mut doc, 2, "2 Outside the west wall", (-8, 3), 0);
    bookmark(&mut doc, 3, "3 Inside, facing the south wall", (14, 6), 270);
    bookmark(&mut doc, 4, "4 Outside the south wall", (14, -8), 90);
    doc.default_walk_start = Some(id(1));
    Ok(doc)
}

pub(super) fn package(root: &Path, work: &Path, dir: &Path) -> Result<(), String> {
    write(&room(l_room(root, work)?)?, dir)
}

/// Four face slots, and both walls with a GLB primitive named for each face.
#[test]
fn the_faces_room_exports() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("faces-export");
    let dir = out.join("g23");
    package(&root, &out.join("work"), &dir)?;
    let text = std::fs::read_to_string(dir.join("scene.json")).map_err(|e| e.to_string())?;
    let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut faces: Vec<&str> = scene["variant_slots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["face"].as_str())
        .collect();
    faces.sort_unstable();
    assert_eq!(faces, ["left", "left", "right", "right"]);
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

#[test]
#[ignore = "writes target/g23 for the owner's gate"]
fn g23_package() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = root.join("target").join("g23");
    // Not overwritten: an earlier gate's package is the owner's record.
    if out.exists() {
        return Err(format!("{} is there already", out.display()));
    }
    let work = scratch("g23");
    package(&root, &work, &out)?;
    println!("{}", out.display());
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
