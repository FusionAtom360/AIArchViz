//! T-630: a model's emission and alpha in the 3D view.

use super::*;

/// The wedge of one black material with `lines` added, its images `maps`.
fn finished(library: &Path, lines: &str, maps: &[ContentHash]) -> ContentHash {
    let mut text = format!("m 0 0 0 0 0.5\n{lines}");
    for p in wedge().into_iter().flatten() {
        let [x, y, z] = p.map(|v| v / 1_000_000);
        text.push_str(&format!("v {x} {y} {z} 0 -1 0 0.5 0.5\n"));
    }
    let parsed = parse_model_text(text.as_bytes()).expect("parsed");
    let (stored, _) = parsed.store(None, maps).expect("stored");
    let bytes = archviz_export::write_model_glb(&stored).expect("a GLB");
    keep(library, &bytes, "glb")
}

fn png(library: &Path, pixel: [u8; 4]) -> ContentHash {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba(pixel))
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("a PNG");
    keep(library, &out.into_inner(), "png")
}

/// The item drawn from that model.
fn drawn(tag: &str, lines: &str, map: Option<[u8; 4]>) -> Item {
    let (mut doc, library) = folder(tag);
    let maps: Vec<_> = map.into_iter().map(|p| png(&library, p)).collect();
    let hash = finished(&library, lines, &maps);
    let t = add_import(&mut doc, 1, hash, [40 * IN, 20 * IN, 40 * IN]);
    let machine = place(&mut doc, 1, t);
    item(&viewer(&doc, &library), machine)
}

#[test]
fn an_emissive_model_is_drawn_in_the_light_it_gives_off() {
    let lit = drawn("finish-glow", "e 1 0 0 1\n", None);
    assert_eq!(lit.colors[0], Some([255, 0, 0]));
    let lines = "e 1 1 1 1\nt emissive 0\n";
    let mapped = drawn("finish-glow-map", lines, Some([30, 200, 40, 255]));
    assert_eq!(mapped.colors[0], Some([30, 200, 40]));
}

#[test]
fn a_cut_out_is_drawn_where_it_is_solid_and_left_out_where_there_is_nothing() {
    let lines = "a mask 1 0.5\nt base_color 0\n";
    let solid = drawn("finish-solid", lines, Some([255, 255, 255, 255]));
    assert_eq!(solid.triangles.len(), wedge().len());
    let hole = drawn("finish-hole", lines, Some([255, 255, 255, 0]));
    assert!(hole.triangles.is_empty());
    let faint = drawn("finish-faint", "a mask 0.25 0.5\n", None);
    assert!(faint.triangles.is_empty());
}

#[test]
fn a_blended_model_is_drawn_unless_nothing_of_it_shows() {
    let half = drawn("finish-half", "a blend 0.5\n", None);
    assert_eq!(half.triangles.len(), wedge().len());
    let none = drawn("finish-none", "a blend 0\n", None);
    assert!(none.triangles.is_empty());
}
