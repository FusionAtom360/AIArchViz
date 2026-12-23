//! T-584: the Scene Package carries the face of a wall slot, and each face of
//! a wall is its own primitive of the wall's mesh (DEC-200).

use serde_json::{Value, json};

use archviz_core::{Direction, Material, Uuid, VariantKind, VariantSlot, WallSide};

use super::*;
use crate::gltf::tests::{chunks, l_room, uid};

/// The L-room with options on each face of its first wall.
fn doc() -> (Document, Uuid) {
    let mut doc = l_room(true);
    let wall = *doc.walls.keys().next().unwrap();
    // 0 is the material the walls' layers name.
    for n in [0u8, 1, 2] {
        doc.materials.insert(
            uid(6, n),
            Material {
                name: format!("M{n}"),
                asset: None,
                tile_size: None,
                fidelity: Fidelity::Proxy,
                proxy: Default::default(),
                transparency: None,
                properties: Default::default(),
            },
        );
    }
    let faces = [(60u8, WallSide::Left), (61, WallSide::Right)];
    for (n, face) in faces {
        doc.variant_slots.insert(
            uid(20, n),
            VariantSlot {
                owner: wall,
                kind: VariantKind::Material,
                face: Some(face),
                options: vec![uid(6, 1), uid(6, 2)],
                selected: uid(6, 1),
            },
        );
    }
    (doc, wall)
}

/// The unit left normal of a wall running `direction`, in world x and y.
fn left_of(direction: Direction) -> (f32, f32) {
    match direction {
        Direction::PosX => (0.0, 1.0),
        Direction::NegX => (0.0, -1.0),
        Direction::PosY => (-1.0, 0.0),
        Direction::NegY => (1.0, 0.0),
    }
}

/// The world points of each triangle of a primitive.
fn triangles(json: &Value, bin: &[u8], primitive: &Value) -> Vec<[[f32; 3]; 3]> {
    let bytes = |accessor: &Value| {
        let a = &json["accessors"][accessor.as_u64().unwrap() as usize];
        let v = &json["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let at = v["byteOffset"].as_u64().unwrap() as usize;
        &bin[at..at + v["byteLength"].as_u64().unwrap() as usize]
    };
    let points: Vec<[f32; 3]> = bytes(&primitive["attributes"]["POSITION"])
        .chunks(12)
        .map(|p| {
            let c = |i: usize| f32::from_le_bytes(p[4 * i..4 * i + 4].try_into().unwrap());
            // glTF (x, up, -north).
            [c(0), -c(2), c(1)]
        })
        .collect();
    let indices: Vec<usize> = bytes(&primitive["indices"])
        .chunks(4)
        .map(|i| u32::from_le_bytes(i.try_into().unwrap()) as usize)
        .collect();
    indices
        .chunks(3)
        .map(|t| [points[t[0]], points[t[1]], points[t[2]]])
        .collect()
}

#[test]
fn a_wall_slot_and_the_walls_mesh_carry_the_face() {
    let (doc, wall) = doc();
    let files = write_scene_package(&doc).unwrap_or_else(|e| panic!("{e}"));
    let scene: Value = serde_json::from_slice(&files[SCENE_FILE]).unwrap();
    let slots = scene["variant_slots"].as_array().unwrap();
    let faces: Vec<&Value> = slots.iter().map(|s| &s["face"]).collect();
    assert_eq!(faces, [&json!("left"), &json!("right")]);

    let direction = doc.walls[&wall].direction;
    let (lx, ly) = left_of(direction);
    for id in doc.walls.keys() {
        let (json, _) = chunks(&files[&format!("assets/{id}.glb")]);
        let primitives = json["meshes"][0]["primitives"].as_array().unwrap();
        let names: Vec<&Value> = primitives.iter().map(|p| &p["extras"]["face"]).collect();
        assert_eq!(names, [&json!("left"), &json!("right"), &Value::Null]);
    }
    let (json, bin) = chunks(&files[&format!("assets/{wall}.glb")]);
    let primitives = json["meshes"][0]["primitives"].as_array().unwrap();
    for (primitive, side) in primitives.iter().zip([1.0f32, -1.0]) {
        let found = triangles(&json, &bin, primitive);
        assert!(!found.is_empty());
        for [a, b, c] in found {
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            // The face looks straight out of its side.
            let along = n[0] * ly - n[1] * lx;
            assert!(n[2].abs() < 1e-5 && along.abs() < 1e-5, "{n:?}");
            assert!((n[0] * lx + n[1] * ly) * side > 0.0, "{n:?}");
        }
    }
}
