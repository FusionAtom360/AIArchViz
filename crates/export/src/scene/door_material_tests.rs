//! A door's material in the Scene Package, and the textures of the built-in
//! finishes (T-627).

use archviz_core::*;
use serde_json::{Value, json};

use super::door_textures::door_texture;
use super::opening_material_tests::{doc, hinged, row, scene_json, slots};
use super::*;

fn set_material(document: &mut Document, material: Uuid) {
    for o in document.openings.values_mut() {
        if o.kind == OpeningKind::Door {
            o.material = Some(material);
        }
    }
}

/// The door element's `slot`.
fn door_slot(scene: &Value, slot: &str) -> Value {
    let elements = scene["elements"].as_array().unwrap();
    let door = elements.iter().find(|e| e["kind"] == "door").unwrap();
    door["material_slots"][slot].clone()
}

#[test]
fn a_door_finish_packages_its_texture() {
    let document = doc(Some(hinged()));
    let files = write_scene_package(&document).unwrap();
    let scene = scene_json(&document);
    let painted = row(&scene, OpeningMaterial::PaintedWoodDoor.id());
    assert_eq!(painted["fidelity"], "library");
    assert_eq!(
        painted["tile_size"],
        json!({ "width": 609_600_000, "height": 1_219_200_000 })
    );
    let path = painted["textures"]["base_color"].as_str().unwrap();
    let bytes = &files[path];
    assert_eq!(
        bytes,
        &door_texture(OpeningMaterial::PaintedWoodDoor).unwrap()
    );
    assert_eq!(path, format!("assets/textures/{}.png", sha256_hex(bytes)));
    let manifest = String::from_utf8(files[MANIFEST_FILE].clone()).unwrap();
    assert!(manifest.contains(path), "{manifest}");
    // The window's materials have no texture, and the two other finishes,
    // which nothing uses, are not packaged.
    let textures = files.keys().filter(|p| p.starts_with("assets/textures/"));
    assert_eq!(textures.count(), 1);
}

#[test]
fn a_set_material_is_the_leaf_of_the_door_only() {
    use OpeningMaterial::*;
    let mut document = doc(Some(hinged()));
    set_material(&mut document, WoodVeneerDoor.id());
    let scene = scene_json(&document);
    let named = slots(&scene, "door");
    assert_eq!(named["leaf"], WoodVeneerDoor);
    assert_eq!(named["frame"], PaintedWoodDoor);
    let veneer = row(&scene, WoodVeneerDoor.id());
    assert_eq!(veneer["name"], "Wood veneer");
    assert!(veneer["textures"]["base_color"].is_string(), "{veneer}");
}

#[test]
fn a_door_can_take_a_project_material() {
    let mut document = doc(Some(hinged()));
    let stud = *document.materials.keys().next().unwrap();
    set_material(&mut document, stud);
    let scene = scene_json(&document);
    assert_eq!(door_slot(&scene, "leaf"), json!(stud));
}

/// Width, height and RGB rows of a PNG.
fn pixels(png: &[u8]) -> (usize, usize, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(png));
    let mut reader = decoder.read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    (info.width as usize, info.height as usize, out)
}

#[test]
fn every_finish_texture_fits_its_tile_and_repeats_without_a_seam() {
    for finish in OpeningMaterial::DOOR_FINISHES {
        let png = door_texture(finish).unwrap();
        assert_eq!(png, door_texture(finish).unwrap(), "{finish:?}");
        let (width, height, rgb) = pixels(&png);
        let m = finish.material();
        let tile = m.tile_size.unwrap();
        // Square pixels on the tile.
        assert_eq!(
            tile.width.nanometers() * height as i64,
            tile.height.nanometers() * width as i64,
            "{finish:?}"
        );
        // Neighbors across each edge are as alike as neighbors inside.
        let at = |x: usize, y: usize| i32::from(rgb[(y * width + x) * 3]);
        let step = |a: (usize, usize), b: (usize, usize)| (at(a.0, a.1) - at(b.0, b.1)).abs();
        let across = (0..height).map(|y| step((width - 1, y), (0, y))).max();
        let down = (0..width).map(|x| step((x, height - 1), (x, 0))).max();
        let inside_x = (0..height)
            .flat_map(|y| (1..width).map(move |x| step((x - 1, y), (x, y))))
            .max();
        let inside_y = (1..height)
            .flat_map(|y| (0..width).map(move |x| step((x, y - 1), (x, y))))
            .max();
        assert!(across <= inside_x, "{finish:?} {across:?} {inside_x:?}");
        assert!(down <= inside_y, "{finish:?} {down:?} {inside_y:?}");
        // The mean is the color the app draws the finish in.
        for (channel, want) in m.proxy.base_color.into_iter().enumerate() {
            let sum: u64 = rgb
                .iter()
                .skip(channel)
                .step_by(3)
                .map(|&v| u64::from(v))
                .sum();
            let mean = sum / (width * height) as u64;
            assert!(
                mean.abs_diff(u64::from(want)) <= 6,
                "{finish:?} {channel}: {mean}"
            );
        }
    }
    assert_eq!(door_texture(OpeningMaterial::ClearGlass), None);
}

/// The same bytes on every machine and run; a change here is a change to how
/// doors look, to be seen in a screenshot first.
#[test]
fn the_finish_textures_are_unchanged() {
    let hashes: Vec<String> = OpeningMaterial::DOOR_FINISHES
        .into_iter()
        .map(|f| sha256_hex(&door_texture(f).unwrap()))
        .collect();
    insta::assert_debug_snapshot!(hashes);
}
