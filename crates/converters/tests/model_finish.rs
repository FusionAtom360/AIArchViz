//! A model's emission and alpha survive the import (T-630), one model of
//! each. Needs the pinned Blender; skips loudly without it.

use std::path::{Path, PathBuf};

use archviz_converters::{ModelConfig, ModelImport, import_gltf_model};
use archviz_export::{MeshAlpha, MeshPrimitive, read_model_mesh, sha256_hex};

fn import(name: &str) -> Option<(ModelImport, Vec<MeshPrimitive>)> {
    let mut config = ModelConfig::discover();
    config.textures.worker = PathBuf::from(env!("CARGO_BIN_EXE_archviz-texture-worker"));
    if !config.tools.blender.exists() {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return None;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/models/finish")
        .join(name);
    let done = import_gltf_model(&config, &path, None).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !done.log.iter().any(|l| l.contains("dropped")),
        "{:?}",
        done.log
    );
    let mesh = read_model_mesh(&done.glb).unwrap();
    Some((done, mesh))
}

/// The stored texture a primitive names.
fn image(done: &ModelImport, hash: &str) -> image::DynamicImage {
    let bytes = done.textures.iter().find(|t| sha256_hex(t) == hash);
    image::load_from_memory(bytes.expect("the texture is kept")).unwrap()
}

#[test]
fn an_emissive_map_and_its_strength_are_kept() {
    let Some((done, mesh)) = import("glow.gltf") else {
        return;
    };
    let screen = mesh
        .iter()
        .find(|p| p.emissive_texture.is_some())
        .expect("the screen glows");
    assert_eq!(screen.emissive, [2.0; 3]);
    assert_eq!(screen.alpha, MeshAlpha::Opaque);
    let map = image(&done, screen.emissive_texture.as_ref().unwrap()).to_rgb8();
    // The third color bar.
    assert_eq!(map.get_pixel(40, 8).0, [40, 210, 220]);
    let body = mesh.iter().find(|p| p.emissive_texture.is_none()).unwrap();
    assert_eq!(body.emissive, [0.0; 3]);
}

#[test]
fn a_cut_out_keeps_its_cutoff_and_its_holes() {
    let Some((done, mesh)) = import("cutout.gltf") else {
        return;
    };
    let front = mesh
        .iter()
        .find(|p| p.base_color_texture.is_some())
        .expect("the perforated faces");
    assert_eq!(
        front.alpha,
        MeshAlpha::Mask {
            opacity: 1.0,
            cutoff: 0.5
        }
    );
    let map = image(&done, front.base_color_texture.as_ref().unwrap()).to_rgba8();
    // The middle of a hole, and between holes.
    assert_eq!(map.get_pixel(15, 15).0[3], 0);
    assert_eq!(map.get_pixel(0, 0).0, [190, 120, 60, 255]);
    let rim = mesh
        .iter()
        .find(|p| p.base_color_texture.is_none())
        .unwrap();
    assert_eq!(rim.alpha, MeshAlpha::Opaque);
}

#[test]
fn a_blended_material_keeps_its_opacity_and_alpha_map() {
    let Some((done, mesh)) = import("blend.gltf") else {
        return;
    };
    let pane = mesh
        .iter()
        .find(|p| p.base_color_texture.is_some())
        .expect("the tinted faces");
    assert_eq!(pane.alpha, MeshAlpha::Blend { opacity: 0.8 });
    let map = image(&done, pane.base_color_texture.as_ref().unwrap()).to_rgba8();
    assert_eq!(map.get_pixel(0, 0).0, [60, 120, 220, 80]);
    assert_eq!(map.get_pixel(0, 63).0, [60, 120, 220, 255]);
}
