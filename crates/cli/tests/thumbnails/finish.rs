//! A model's emission and alpha in its thumbnail (T-630), one of each.

use std::path::Path;

use archviz_core::{ContentHash, parse_model_text};
use archviz_export::write_model_glb;

use super::{model, pixel, put, scratch, thumbnails};

/// A stored box of one dark material with `lines` added to it, its map `map`.
fn finished(dir: &Path, lines: &str, map: Option<&ContentHash>) -> ContentHash {
    let text = super::files::glb_text([500, 500, 500]);
    let text = text.replacen(
        "m 0.6 0.4 0.2 0.1 0.6\n",
        &format!("m 0.01 0.01 0.01 0 1\n{lines}"),
        1,
    );
    let images: Vec<ContentHash> = map.cloned().into_iter().collect();
    let parsed = parse_model_text(text.as_bytes()).unwrap();
    let (stored, _) = parsed.store(None, &images).unwrap();
    put(dir, &write_model_glb(&stored).unwrap(), "glb")
}

/// The middle and the corner of the thumbnail of a model.
fn seen(dir: &Path, hash: ContentHash) -> ([u8; 4], [u8; 4]) {
    let t = thumbnails(dir).thumbnail(&model(hash, 128));
    assert_eq!(t.placeholder, None);
    (pixel(&t, 64, 64), pixel(&t, 4, 124))
}

#[test]
fn an_emissive_model_glows() {
    let dir = scratch("glow");
    let ([dark, ..], _) = seen(&dir, finished(&dir, "", None));
    let ([r, g, _, _], _) = seen(&dir, finished(&dir, "e 1 0 0 1\n", None));
    assert!(r > 240 && r > dark + 150 && g < 100, "{r} {g} {dark}");
}

#[test]
fn a_cut_out_model_shows_what_is_behind_its_holes() {
    let dir = scratch("cutout");
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 255, 255, 0]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let map = put(&dir, &png.into_inner(), "png");
    let lines = "a mask 1 0.5\nt base_color 0\n";
    let (middle, ground) = seen(&dir, finished(&dir, lines, Some(&map)));
    assert_eq!(middle, ground);
    let (whole, ground) = seen(&dir, finished(&dir, "a mask 1 0.5\n", None));
    assert_ne!(whole, ground);
}

#[test]
fn a_blended_model_is_seen_through() {
    let dir = scratch("blend");
    let (solid, ground) = seen(&dir, finished(&dir, "", None));
    let (half, _) = seen(&dir, finished(&dir, "a blend 0.3\n", None));
    for k in 0..3 {
        assert!(solid[k] < half[k] && half[k] < ground[k], "{k}: {half:?}");
    }
    let (gone, _) = seen(&dir, finished(&dir, "a blend 0\n", None));
    assert_eq!(gone, ground);
}
