//! The model budget package (T-517): 50 placements of one 100,000-triangle
//! model, for the packaged build to load and draw. Developer tooling, run as
//! `cargo test -p archviz-xtask -- --ignored model_budget`; it writes
//! `target/model-budget/` and nothing in the repository.

use std::collections::BTreeMap;
use std::path::Path;

use archviz_core::{Length, MODEL_UNIT, ModelAlpha, ModelMaterial, StoredModel, StoredPrimitive};
use archviz_export::scene::sha256_hex;
use archviz_export::write_model_glb;

/// Cells on a side of the model's grid; two triangles each, 100,352 in all.
const CELLS: u32 = 224;
/// Placements of the model, ten to a row, 2 m apart.
const PLACEMENTS: usize = 50;
const METER: i64 = 1_000_000_000;

/// A 1 m square of 100,352 triangles with a stepped surface, centered on its footprint.
fn model() -> StoredModel {
    let side = CELLS + 1;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    for j in 0..side {
        for i in 0..side {
            let at = |n: u32| i64::from(n) * METER / i64::from(CELLS) - METER / 2;
            // A 20 mm step every 16 cells, so the surface is not one plane.
            let step = i64::from(((i / 16) + (j / 16)) % 2) * 20_000_000;
            positions.push([
                Length::from_nanometers(at(i)),
                Length::from_nanometers(at(j)),
                Length::from_nanometers(step),
            ]);
            normals.push([0, 0, i32::try_from(MODEL_UNIT).unwrap_or(i32::MAX)]);
            // Four repeats across.
            uvs.push([
                i64::from(i) * 4 * MODEL_UNIT / i64::from(CELLS),
                i64::from(j) * 4 * MODEL_UNIT / i64::from(CELLS),
            ]);
        }
    }
    let mut indices = Vec::new();
    for j in 0..CELLS {
        for i in 0..CELLS {
            let a = j * side + i;
            let (b, c, d) = (a + 1, a + 1 + side, a + side);
            indices.extend([a, b, c, a, c, d]);
        }
    }
    StoredModel {
        primitives: vec![StoredPrimitive {
            material: ModelMaterial {
                base_color: [800_000, 300_000, 200_000],
                metallic: 0,
                roughness: 600_000,
                textures: BTreeMap::new(),
                emission: None,
                alpha: ModelAlpha::Opaque,
            },
            positions,
            normals,
            uvs,
            indices,
        }],
    }
}

/// Writes the package into `dir`.
pub fn write(dir: &Path) -> Result<(), String> {
    let glb = write_model_glb(&model()).map_err(|e| format!("{e:?}"))?;
    let file = format!("assets/{}.glb", sha256_hex(&glb));
    let elements: Vec<String> = (0..PLACEMENTS)
        .map(|n| {
            format!(
                r#"{{"id":"e{n:02}","kind":"occurrence","label":"EQ-{:03}","mesh":"{file}","translation":[{},{},0],"rotation":{},"material_slots":{{}}}}"#,
                n + 1,
                (n % 10) as i64 * 2 * METER,
                (n / 10) as i64 * 2 * METER,
                n % 4
            )
        })
        .collect();
    // Six lights 3 m up over the two rows' middles, so the packaged build has
    // something to light the models with.
    let lights: Vec<String> = (0..6_i64)
        .map(|n| {
            format!(
                r#"{{"id":"l{n}","kind":"point","lumens":20000,"kelvin":4000,"position":[{},{},3000000000]}}"#,
                (n % 3) * 6 * METER + 3 * METER,
                (n / 3) * 4 * METER + METER
            )
        })
        .collect();
    let scene = format!(
        r#"{{"schema_version":1,"unit":"nanometer","coordinate_system":{{"handedness":"right"}},"project":{{"id":"budget","name":"Model budget"}},"fiducials":[],"elements":[{}],"lights":[{}]}}"#,
        elements.join(","),
        lights.join(",")
    );
    let _ = std::fs::remove_dir_all(dir);
    for (path, bytes) in [("scene.json", scene.as_bytes()), (file.as_str(), &glb)] {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
        std::fs::write(&at, bytes).map_err(|e| format!("{}: {e}", at.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_has_about_a_hundred_thousand_triangles() {
        let m = model();
        assert_eq!(m.primitives[0].indices.len() / 3, 100_352);
        assert_eq!(m.primitives[0].positions.len(), 225 * 225);
    }

    #[test]
    fn the_package_names_one_file_fifty_times() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("archviz-budget-{}", std::process::id()));
        write(&dir)?;
        let scene: serde_json::Value = serde_json::from_slice(
            &std::fs::read(dir.join("scene.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let meshes: std::collections::BTreeSet<_> = scene["elements"]
            .as_array()
            .ok_or("no elements")?
            .iter()
            .filter_map(|e| e["mesh"].as_str())
            .collect();
        assert_eq!(scene["elements"].as_array().map(Vec::len), Some(PLACEMENTS));
        assert_eq!(meshes.len(), 1);
        let file = dir.join(meshes.iter().next().ok_or("no mesh")?);
        assert!(file.is_file());
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
    }

    /// `target/model-budget/`, for `cargo xtask ue-spike` style runs by hand.
    #[test]
    #[ignore = "writes target/model-budget"]
    fn model_budget_package_is_written() -> Result<(), String> {
        write(&crate::workspace_root().join("target").join("model-budget"))
    }
}
