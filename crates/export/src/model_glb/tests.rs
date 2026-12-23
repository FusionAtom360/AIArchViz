use std::io::Cursor;

use super::*;
use archviz_core::{ContentHash, Length, parse_model_text};

/// A stored box of `size` millimeters with a base color texture `texture`.
pub(crate) fn stored_box(size: [i64; 3], texture: Option<ContentHash>) -> StoredModel {
    let [x, y, z] = size;
    let p = |i: usize| {
        format!(
            "{} {} {}",
            if i & 1 == 0 { 0 } else { x },
            if i & 2 == 0 { 0 } else { y },
            if i & 4 == 0 { 0 } else { z }
        )
    };
    let mut text = String::from("m 0.5 0.5 0.5 0.25 0.75\n");
    if texture.is_some() {
        text.push_str("t base_color 0\n");
    }
    for t in [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ] {
        for i in t {
            text.push_str(&format!("v {} 0 0 1 0 0\n", p(i)));
        }
    }
    let images: Vec<ContentHash> = texture.into_iter().collect();
    let parsed = parse_model_text(text.as_bytes()).unwrap();
    parsed.store(None, &images).unwrap().0
}

#[test]
fn a_stored_model_of_any_triangle_count_reads_back_for_display() {
    let mut text = String::from("m 1 1 1 0 0\n");
    text.push_str(&"v 0 0 0 0 0 1\nv 1 0 0 0 0 1\nv 0 1 1 0 0 1\n".repeat(500_001));
    let parsed = parse_model_text(text.as_bytes()).unwrap();
    let glb = write_model_glb(&parsed.store(None, &[]).unwrap().0).unwrap();
    let primitives = read_model_mesh(&glb).unwrap();
    assert_eq!(primitives[0].indices.len(), 1_500_003);
}

#[test]
fn the_same_model_gives_identical_bytes() {
    let m = stored_box([1000, 500, 250], None);
    assert_eq!(write_model_glb(&m).unwrap(), write_model_glb(&m).unwrap());
}

#[test]
fn the_glb_has_indexed_positions_normals_and_one_uv_set_per_material() {
    let glb = write_model_glb(&stored_box([1000, 500, 250], None)).unwrap();
    let g = gltf::Gltf::from_reader(Cursor::new(&glb)).unwrap();
    assert_eq!(g.extensions_used().count(), 0);
    let mesh = g.meshes().next().unwrap();
    assert_eq!(mesh.primitives().count(), 1);
    let p = mesh.primitives().next().unwrap();
    assert!(p.indices().is_some());
    for s in [
        gltf::Semantic::Positions,
        gltf::Semantic::Normals,
        gltf::Semantic::TexCoords(0),
    ] {
        assert!(p.get(&s).is_some(), "{s:?}");
    }
    assert_eq!(p.attributes().count(), 3);
    // glTF is Y up in meters: (x, z, -y) of a box centered on the floor.
    let b = p.bounding_box();
    assert_eq!(b.min, [-0.5, 0.0, -0.25]);
    assert_eq!(b.max, [0.5, 0.25, 0.25]);
    let m = p.material().pbr_metallic_roughness();
    assert_eq!(m.base_color_factor(), [0.5, 0.5, 0.5, 1.0]);
    assert_eq!((m.metallic_factor(), m.roughness_factor()), (0.25, 0.75));
}

#[test]
fn a_texture_is_named_by_its_hash_beside_the_model() {
    let hash = ContentHash::from_digest([0xab; 32]);
    let glb = write_model_glb(&stored_box([1000, 500, 250], Some(hash))).unwrap();
    let file = read_model_glb(&glb).unwrap();
    assert_eq!(file.textures, ["ab".repeat(32)]);
    // Width (x), depth (y), height (z), back from glTF axes.
    assert_eq!(file.extents, [1.0, 0.5, 0.25]);
    let json = String::from_utf8_lossy(&glb);
    assert!(json.contains(&format!("textures/{}.png", "ab".repeat(32))));
    assert_eq!(Length::from_nanometers(0).nanometers(), 0);
}

#[test]
fn a_file_that_is_not_a_stored_model_is_refused() {
    assert!(read_model_glb(b"not a glb").is_none());
    let glb = write_model_glb(&stored_box([1, 1, 1], None)).unwrap();
    assert!(read_model_glb(&glb[..glb.len() / 2]).is_none());
}

#[test]
fn the_triangles_read_back_as_they_were_written() {
    let hash = ContentHash::from_digest([0xab; 32]);
    let glb = write_model_glb(&stored_box([1000, 500, 250], Some(hash))).unwrap();
    let mesh = read_model_mesh(&glb).unwrap();
    assert_eq!(mesh.len(), 1);
    let p = &mesh[0];
    assert_eq!(p.indices.len(), 36);
    assert_eq!(p.positions.len(), p.normals.len());
    assert_eq!(p.positions.len(), p.uvs.len());
    assert_eq!(p.base_color, [0.5, 0.5, 0.5]);
    assert_eq!((p.metallic, p.roughness), (0.25, 0.75));
    assert_eq!(p.base_color_texture, Some("ab".repeat(32)));
    // Every shorter file is refused, not read past its end.
    for length in 0..glb.len() {
        assert_eq!(read_model_mesh(&glb[..length]), None, "{length}");
    }
}
