use std::io::Cursor;

use archviz_core::{ContentHash, ModelAlpha, ModelEmission, ModelTextureSlot, StoredModel};
use serde_json::Value;

use super::tests::stored_box;
use super::*;

/// A box whose material has `emission` (with its map) and `alpha`.
fn finished(emission: Option<ModelEmission>, alpha: ModelAlpha) -> StoredModel {
    let mut model = stored_box([1000, 500, 250], None);
    let m = &mut model.primitives[0].material;
    m.emission = emission;
    m.alpha = alpha;
    if emission.is_some() {
        m.textures.insert(
            ModelTextureSlot::Emissive,
            ContentHash::from_digest([0xcd; 32]),
        );
    }
    model
}

fn json(glb: &[u8]) -> Value {
    let length = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + length]).unwrap()
}

#[test]
fn a_plain_material_writes_nothing_new() {
    let glb = write_model_glb(&finished(None, ModelAlpha::Opaque)).unwrap();
    let material = json(&glb)["materials"][0].clone();
    for key in ["emissiveFactor", "alphaMode", "alphaCutoff", "extensions"] {
        assert!(material.get(key).is_none(), "{key}");
    }
    assert!(json(&glb).get("extensionsUsed").is_none());
    let p = &read_model_mesh(&glb).unwrap()[0];
    assert_eq!(p.emissive, [0.0; 3]);
    assert_eq!(p.alpha, MeshAlpha::Opaque);
    assert_eq!(p.emissive_texture, None);
}

#[test]
fn an_emission_up_to_one_is_the_factor_alone() {
    let glow = ModelEmission {
        color: [1_000_000, 500_000, 0],
        strength: 500_000,
    };
    let glb = write_model_glb(&finished(Some(glow), ModelAlpha::Opaque)).unwrap();
    let root = json(&glb);
    assert!(root.get("extensionsUsed").is_none());
    let material = &root["materials"][0];
    assert_eq!(
        material["emissiveFactor"],
        serde_json::json!([0.5, 0.25, 0.0])
    );
    assert!(material.get("emissiveTexture").is_some());
    let p = &read_model_mesh(&glb).unwrap()[0];
    assert_eq!(p.emissive, [0.5, 0.25, 0.0]);
    assert_eq!(p.emissive_texture, Some("cd".repeat(32)));
    assert_eq!(read_model_glb(&glb).unwrap().textures, ["cd".repeat(32)]);
}

#[test]
fn a_stronger_emission_is_written_as_gltf_writes_it() {
    let glow = ModelEmission {
        color: [1_000_000, 500_000, 0],
        strength: 4_000_000,
    };
    let glb = write_model_glb(&finished(Some(glow), ModelAlpha::Opaque)).unwrap();
    let root = json(&glb);
    assert_eq!(
        root["extensionsUsed"],
        serde_json::json!(["KHR_materials_emissive_strength"])
    );
    let material = &root["materials"][0];
    assert_eq!(
        material["emissiveFactor"],
        serde_json::json!([1.0, 0.5, 0.0])
    );
    assert_eq!(
        material["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        serde_json::json!(4.0)
    );
    gltf::Gltf::from_reader(Cursor::new(&glb)).unwrap();
    assert_eq!(read_model_mesh(&glb).unwrap()[0].emissive, [4.0, 2.0, 0.0]);
}

#[test]
fn a_cut_out_and_a_blend_are_written_and_read_back() {
    let alpha = ModelAlpha::Mask {
        opacity: 750_000,
        cutoff: 250_000,
    };
    let glb = write_model_glb(&finished(None, alpha)).unwrap();
    let material = json(&glb)["materials"][0].clone();
    assert_eq!(material["alphaMode"], "MASK");
    assert_eq!(material["alphaCutoff"], serde_json::json!(0.25));
    assert_eq!(
        material["pbrMetallicRoughness"]["baseColorFactor"][3],
        serde_json::json!(0.75)
    );
    assert_eq!(
        read_model_mesh(&glb).unwrap()[0].alpha,
        MeshAlpha::Mask {
            opacity: 0.75,
            cutoff: 0.25
        }
    );
    let glb = write_model_glb(&finished(None, ModelAlpha::Blend { opacity: 500_000 })).unwrap();
    assert_eq!(json(&glb)["materials"][0]["alphaMode"], "BLEND");
    assert_eq!(
        read_model_mesh(&glb).unwrap()[0].alpha,
        MeshAlpha::Blend { opacity: 0.5 }
    );
}

#[test]
fn a_moved_model_keeps_its_finish() {
    let glow = ModelEmission {
        color: [1_000_000; 3],
        strength: 2_000_000,
    };
    let model = finished(Some(glow), ModelAlpha::Blend { opacity: 500_000 });
    let glb = write_model_glb(&model).unwrap();
    let moved =
        shift_model_glb(&glb, [archviz_core::Length::from_nanometers(1_000_000); 3]).unwrap();
    assert_eq!(json(&moved)["materials"], json(&glb)["materials"]);
    assert_eq!(json(&moved)["extensionsUsed"], json(&glb)["extensionsUsed"]);
}
