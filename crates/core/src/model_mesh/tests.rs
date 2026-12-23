use super::*;
use proptest::prelude::*;

/// A tetrahedron with corners at the origin and `x`, `y`, `z` millimeters,
/// shifted by `at`, as the converter writes it: a material and one vertex
/// line per triangle corner.
fn tetra(at: [i64; 3], size: [i64; 3], uv: bool) -> String {
    let [x, y, z] = size;
    let p = [[0, 0, 0], [x, 0, 0], [0, y, 0], [0, 0, z]];
    let tris = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let mut out = String::from("m 0.500000 0.250000 1.000000 0.000000 0.400000\n");
    for t in tris {
        for i in t {
            let v: Vec<String> = (0..3).map(|k| (p[i][k] + at[k]).to_string()).collect();
            out.push_str(&format!("v {} 0.000000 0.600000 0.800000", v.join(" ")));
            if uv {
                out.push_str(" 0.250000 0.750000");
            }
            out.push('\n');
        }
    }
    out
}

fn parse(text: &str) -> Result<ParsedModel, MeshError> {
    parse_model_text(text.as_bytes())
}

#[test]
fn a_model_has_no_triangle_limit() {
    let mut text = String::from("m 1 1 1 0 0\n");
    // Tilted: a flat mesh is refused.
    text.push_str(&"v 0 0 0 0 0 1\nv 1 0 0 0 0 1\nv 0 1 1 0 0 1\n".repeat(100_001));
    let parsed = parse(&text).unwrap();
    assert_eq!(parsed.blocks[0].corners.len(), 300_003);
}

fn mm(n: i64) -> Length {
    Length::from_nanometers(n * 1_000_000)
}

#[test]
fn a_model_text_gives_one_primitive_with_shared_corners() {
    let parsed = parse(&tetra([0, 0, 0], [10, 20, 30], true)).unwrap();
    assert_eq!(parsed.extents(), Some([mm(10), mm(20), mm(30)]));
    let (stored, log) = parsed.store(None, &[]).unwrap();
    assert!(log.is_empty(), "{log:?}");
    let [p] = &stored.primitives[..] else {
        panic!("{}", stored.primitives.len())
    };
    // Equal position, normal and texture coordinate make one vertex.
    assert_eq!(p.positions.len(), 4);
    assert_eq!(p.indices.len(), 12);
    assert_eq!(p.normals[0], [0, 600_000, 800_000]);
    assert_eq!(p.uvs[0], [250_000, 750_000]);
    assert_eq!(p.material.base_color, [500_000, 250_000, 1_000_000]);
    assert_eq!((p.material.metallic, p.material.roughness), (0, 400_000));
}

#[test]
fn the_stored_origin_is_the_footprint_center_on_the_floor() {
    let parsed = parse(&tetra([100, -7, 40], [10, 20, 30], true)).unwrap();
    let (stored, _) = parsed.store(None, &[]).unwrap();
    assert_eq!(
        stored.bounds(),
        Some(([mm(-5), mm(-10), mm(0)], [mm(5), mm(10), mm(30)]))
    );
}

#[test]
fn a_declared_size_is_reached_exactly_and_a_non_uniform_scale_is_logged() {
    let parsed = parse(&tetra([0, 0, 0], [10, 20, 30], true)).unwrap();
    // Uniform doubling.
    let (stored, log) = parsed.store(Some([mm(20), mm(40), mm(60)]), &[]).unwrap();
    assert_eq!(stored.extents(), Some([mm(20), mm(40), mm(60)]));
    assert!(log.is_empty(), "{log:?}");
    // 1% off on x: permitted, logged, and the normal is tilted the other way.
    let declared = [Length::from_nanometers(10_100_000), mm(20), mm(30)];
    let (stored, log) = parsed.store(Some(declared), &[]).unwrap();
    assert_eq!(stored.extents(), Some(declared));
    assert!(log.iter().any(|l| l.contains("non-uniform")), "{log:?}");
    let n = stored.primitives[0].normals[0].map(i64::from);
    let length_squared: i64 = n.iter().map(|v| v * v).sum();
    assert!(
        (length_squared - 1_000_000_000_000).abs() < 4_000_000,
        "{n:?}"
    );
}

#[test]
fn a_declared_size_beyond_two_percent_is_rejected() {
    let parsed = parse(&tetra([0, 0, 0], [10, 20, 30], true)).unwrap();
    let e = parsed
        .store(Some([mm(20), mm(20), mm(30)]), &[])
        .unwrap_err();
    assert!(
        matches!(
            e,
            ModelError::Normalize(NormalizeError::BeyondTolerance { .. })
        ),
        "{e:?}"
    );
}

#[test]
fn missing_texture_coordinates_are_box_projected_at_one_unit_per_meter() {
    let parsed = parse(&tetra([0, 0, 0], [1000, 2000, 3000], false)).unwrap();
    let (stored, log) = parsed.store(None, &[]).unwrap();
    assert!(log.iter().any(|l| l.contains("box projection")), "{log:?}");
    let p = &stored.primitives[0];
    // The bottom face (z = 0): u = x, v = y, in the stored coordinates.
    let [a, ..] = [p.indices[0], p.indices[1], p.indices[2]];
    let at = p.positions[a as usize];
    assert_eq!(
        p.uvs[a as usize],
        [at[0].nanometers() / 1000, at[1].nanometers() / 1000]
    );
}

#[test]
fn textures_name_images_by_their_hash() {
    let mut text = tetra([0, 0, 0], [10, 20, 30], true);
    text = text.replacen("\nv ", "\nt base_color 1\nt normal 0\nv ", 1);
    let parsed = parse(&text).unwrap();
    let hashes = [
        ContentHash::from_digest([1; 32]),
        ContentHash::from_digest([2; 32]),
    ];
    let (stored, _) = parsed.store(None, &hashes).unwrap();
    let t = &stored.primitives[0].material.textures;
    assert_eq!(t[&ModelTextureSlot::BaseColor], hashes[1]);
    assert_eq!(t[&ModelTextureSlot::Normal], hashes[0]);
    assert_eq!(
        parsed.store(None, &hashes[..1]),
        Err(ModelError::BadImage(1))
    );
}

#[test]
fn log_lines_are_carried_through() {
    let text = format!(
        "log one material default\n{}",
        tetra([0; 3], [1, 1, 1], true)
    );
    let (_, log) = parse(&text).unwrap().store(None, &[]).unwrap();
    assert_eq!(log, ["one material default"]);
}

#[test]
fn bad_text_is_refused() {
    let good = tetra([0, 0, 0], [10, 20, 30], true);
    assert_eq!(parse(""), Err(MeshError::NoTriangles));
    // A corner before any material.
    assert!(matches!(
        parse("v 0 0 0 0 0 1\n"),
        Err(MeshError::BadLine { line: 1 })
    ));
    assert!(matches!(
        parse("q 1\n"),
        Err(MeshError::UnknownDirective { line: 1 })
    ));
    // Two corners are not a triangle.
    let short = "m 1 1 1 0 0\nv 0 0 0 0 0 1\nv 1 0 0 0 0 1\n";
    assert!(matches!(parse(short), Err(MeshError::NotATriangle { .. })));
    // Three corners on one line have no area.
    let flat = "m 1 1 1 0 0\nv 0 0 0 0 0 1\nv 1 0 0 0 0 1\nv 2 0 0 0 0 1\n";
    assert!(matches!(
        parse(flat),
        Err(MeshError::DegenerateTriangle { .. })
    ));
    assert!(matches!(
        parse(&good.replace("0.400000", "1.400000")),
        Err(MeshError::OutOfRange { .. })
    ));
}

proptest! {
    #[test]
    fn a_uniformly_scaled_declared_size_is_always_exact(
        size in prop::array::uniform3(1i64..10_000),
        at in prop::array::uniform3(-10_000i64..10_000),
        k in 1i64..100,
    ) {
        let parsed = parse(&tetra(at, size, false)).unwrap();
        let declared = size.map(|v| mm(v * k));
        let (stored, _) = parsed.store(Some(declared), &[]).unwrap();
        prop_assert_eq!(stored.extents(), Some(declared));
        let (min, _) = stored.bounds().unwrap();
        prop_assert_eq!(min[2], mm(0));
        prop_assert_eq!(min[0].nanometers(), -crate::items::half(i128::from(declared[0].nanometers())) as i64);
    }
}
