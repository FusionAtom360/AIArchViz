//! The GLB of a stored model (spec 11.3, 12.3; Q-146): one node and mesh, one
//! indexed primitive per material with positions, normals and one set of
//! texture coordinates, no extensions, in glTF axes and meters (5.4). Its
//! textures are files beside it, `textures/<sha256>.png`.
//!
//! [`write_model_glb`] is pure: the same model gives the same bytes.

use archviz_core::{
    ContentHash, MODEL_UNIT, ModelAlpha, ModelMaterial, ModelTextureSlot, StoredModel,
};
use serde_json::{Map, Value, json};

use crate::gltf::GltfError;

const NM_PER_M: f64 = 1e9;
const GLB_MAGIC: &[u8; 4] = b"glTF";
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
/// The one extension the stored form has: an emissive strength above 1.
const EMISSIVE_STRENGTH: &str = "KHR_materials_emissive_strength";

fn unit(millionths: i64) -> f64 {
    millionths as f64 / MODEL_UNIT as f64
}

/// The binary chunk and the tables that describe it.
#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    /// Appends `bytes` and an accessor over them; returns the accessor.
    fn add(&mut self, bytes: &[u8], target: u32, mut accessor: Value) -> usize {
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": self.bytes.len(),
            "byteLength": bytes.len(),
            "target": target,
        }));
        self.bytes.extend_from_slice(bytes);
        accessor["bufferView"] = json!(self.views.len() - 1);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn floats<const N: usize>(&mut self, values: &[[f32; N]], kind: &str, bounds: bool) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let mut accessor = json!({
            "componentType": FLOAT, "count": values.len(), "type": kind,
        });
        if bounds {
            let fold = |pick: fn(f32, f32) -> f32| {
                let first = values.first().copied().unwrap_or([0.0; N]);
                values.iter().fold(first, |mut acc, v| {
                    for (a, v) in acc.iter_mut().zip(v) {
                        *a = pick(*a, *v);
                    }
                    acc
                })
            };
            accessor["min"] = json!(fold(f32::min).to_vec());
            accessor["max"] = json!(fold(f32::max).to_vec());
        }
        self.add(&bytes, ARRAY_BUFFER, accessor)
    }
}

/// Local nanometer axes (z up) to glTF meters: (x, z, -y).
fn position(p: &[archviz_core::Length; 3]) -> [f32; 3] {
    let [x, y, z] = p.map(|l| l.nanometers() as f64 / NM_PER_M);
    // Adding zero turns -0.0 into 0.0.
    [x, z, -y + 0.0].map(|v| v as f32)
}

fn direction(n: [i32; 3]) -> [f32; 3] {
    let [x, y, z] = n.map(|v| unit(i64::from(v)));
    [x, z, -y + 0.0].map(|v| v as f32)
}

/// The images of the file, by hash, in order of first use.
struct Textures(Vec<ContentHash>);

impl Textures {
    fn index(&mut self, hash: &ContentHash) -> usize {
        self.0.iter().position(|h| h == hash).unwrap_or_else(|| {
            self.0.push(hash.clone());
            self.0.len() - 1
        })
    }
}

fn material(m: &ModelMaterial, textures: &mut Textures) -> Value {
    let [r, g, b] = m.base_color.map(|v| unit(i64::from(v)));
    let mut pbr = Map::new();
    let opacity = match m.alpha {
        ModelAlpha::Opaque => 1.0,
        ModelAlpha::Mask { opacity, .. } | ModelAlpha::Blend { opacity } => {
            unit(i64::from(opacity))
        }
    };
    pbr.insert("baseColorFactor".into(), json!([r, g, b, opacity]));
    pbr.insert("metallicFactor".into(), json!(unit(i64::from(m.metallic))));
    pbr.insert(
        "roughnessFactor".into(),
        json!(unit(i64::from(m.roughness))),
    );
    let mut out = Map::new();
    for (slot, hash) in &m.textures {
        let at = json!({ "index": textures.index(hash) });
        let (table, key) = match slot {
            ModelTextureSlot::BaseColor => (&mut pbr, "baseColorTexture"),
            ModelTextureSlot::MetallicRoughness => (&mut pbr, "metallicRoughnessTexture"),
            ModelTextureSlot::Normal => (&mut out, "normalTexture"),
            ModelTextureSlot::Occlusion => (&mut out, "occlusionTexture"),
            ModelTextureSlot::Emissive => (&mut out, "emissiveTexture"),
        };
        table.insert(key.into(), at);
    }
    if let Some(glow) = m.emission {
        // glTF's factor stops at 1; what is above goes into the strength.
        let strength = unit(i64::from(glow.strength));
        let factor = glow.color.map(|v| unit(i64::from(v)) * strength.min(1.0));
        out.insert("emissiveFactor".into(), json!(factor));
        if strength > 1.0 {
            let mut extensions = Map::new();
            extensions.insert(
                EMISSIVE_STRENGTH.into(),
                json!({ "emissiveStrength": strength }),
            );
            out.insert("extensions".into(), Value::Object(extensions));
        }
    }
    match m.alpha {
        ModelAlpha::Opaque => {}
        ModelAlpha::Mask { cutoff, .. } => {
            out.insert("alphaMode".into(), json!("MASK"));
            out.insert("alphaCutoff".into(), json!(unit(i64::from(cutoff))));
        }
        ModelAlpha::Blend { .. } => {
            out.insert("alphaMode".into(), json!("BLEND"));
        }
    }
    out.insert("pbrMetallicRoughness".into(), Value::Object(pbr));
    Value::Object(out)
}

/// The GLB of `model`.
pub fn write_model_glb(model: &StoredModel) -> Result<Vec<u8>, GltfError> {
    write_named_model_glb(model, &[])
}

/// [`write_model_glb`] with a name on each material, in primitive order: the
/// material slots of a procedural model (T-554).
pub(crate) fn write_named_model_glb(
    model: &StoredModel,
    names: &[&str],
) -> Result<Vec<u8>, GltfError> {
    let mut buffer = Buffer::default();
    let mut textures = Textures(Vec::new());
    let mut primitives = Vec::new();
    let mut materials = Vec::new();
    for p in &model.primitives {
        let positions: Vec<[f32; 3]> = p.positions.iter().map(position).collect();
        let normals: Vec<[f32; 3]> = p.normals.iter().map(|n| direction(*n)).collect();
        let uvs: Vec<[f32; 2]> = p.uvs.iter().map(|uv| uv.map(|v| unit(v) as f32)).collect();
        let attributes = json!({
            "POSITION": buffer.floats(&positions, "VEC3", true),
            "NORMAL": buffer.floats(&normals, "VEC3", false),
            "TEXCOORD_0": buffer.floats(&uvs, "VEC2", false),
        });
        let indices: Vec<u8> = p.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let indices = buffer.add(
            &indices,
            ELEMENT_ARRAY_BUFFER,
            json!({ "componentType": UNSIGNED_INT, "count": p.indices.len(), "type": "SCALAR" }),
        );
        primitives.push(json!({
            "attributes": attributes, "indices": indices, "material": materials.len(),
        }));
        let mut drawn = material(&p.material, &mut textures);
        if let Some(name) = names.get(materials.len()) {
            drawn["name"] = json!(name);
        }
        materials.push(drawn);
    }
    let mut root = json!({
        "asset": { "version": "2.0", "generator": "ArchViz" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": primitives }],
        "materials": materials,
        "accessors": buffer.accessors,
        "bufferViews": buffer.views,
        "buffers": [{ "byteLength": buffer.bytes.len() }],
    });
    if materials_use(&root, EMISSIVE_STRENGTH) {
        root["extensionsUsed"] = json!([EMISSIVE_STRENGTH]);
    }
    if !textures.0.is_empty() {
        let images: Vec<Value> = textures
            .0
            .iter()
            .map(|h| {
                let hex = h.as_str().trim_start_matches("sha256:");
                json!({ "uri": format!("textures/{hex}.png") })
            })
            .collect();
        let uses: Vec<Value> = (0..images.len())
            .map(|i| json!({ "sampler": 0, "source": i }))
            .collect();
        root["images"] = json!(images);
        root["textures"] = json!(uses);
        // The default sampler repeats.
        root["samplers"] = json!([{}]);
    }
    container(&root, buffer.bytes)
}

fn materials_use(root: &Value, extension: &str) -> bool {
    root["materials"]
        .as_array()
        .is_some_and(|m| m.iter().any(|m| m["extensions"].get(extension).is_some()))
}

/// The GLB container: header, JSON chunk padded with spaces, binary chunk
/// padded with zeros.
fn container(root: &Value, mut bin: Vec<u8>) -> Result<Vec<u8>, GltfError> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    bin.resize(bin.len().next_multiple_of(4), 0);
    let size = |n: usize| u32::try_from(n).map_err(|_| GltfError::Overflow);
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(GLB_MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&size(total)?.to_le_bytes());
    for (kind, chunk) in [(JSON_CHUNK, &text), (BIN_CHUNK, &bin)] {
        out.extend_from_slice(&size(chunk.len())?.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(chunk);
    }
    Ok(out)
}

/// What the Scene Package needs to know about a stored model file.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFile {
    /// Width, depth and height, in meters.
    pub extents: [f64; 3],
    /// The SHA-256 (hex) of each texture file the model names.
    pub textures: Vec<String>,
}

/// Reads a stored model; None when the bytes are not one.
pub fn read_model_glb(bytes: &[u8]) -> Option<ModelFile> {
    let word = |at: usize| {
        let b = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(b.try_into().ok()?))
    };
    if bytes.get(..4)? != GLB_MAGIC || word(8)? as usize != bytes.len() || word(16)? != JSON_CHUNK {
        return None;
    }
    let json = bytes.get(20..20usize.checked_add(word(12)? as usize)?)?;
    let root: Value = serde_json::from_slice(json).ok()?;
    let accessors = root.get("accessors")?.as_array()?;
    let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
    for mesh in root.get("meshes")?.as_array()? {
        for primitive in mesh.get("primitives")?.as_array()? {
            let at = primitive.get("attributes")?.get("POSITION")?.as_u64()?;
            let accessor = accessors.get(usize::try_from(at).ok()?)?;
            for (key, out, pick) in [
                ("min", &mut min, f64::min as fn(f64, f64) -> f64),
                ("max", &mut max, f64::max),
            ] {
                let values = accessor.get(key)?.as_array()?;
                for (o, v) in out.iter_mut().zip(values) {
                    *o = pick(*o, v.as_f64()?);
                }
            }
        }
    }
    let [dx, dy, dz] = [0, 1, 2].map(|i| {
        let side = |v: &[f64; 3]| v.get(i).copied().unwrap_or(0.0);
        side(&max) - side(&min)
    });
    if dx < 0.0 {
        return None;
    }
    let mut textures = Vec::new();
    if let Some(images) = root.get("images") {
        for image in images.as_array()? {
            let uri = image.get("uri")?.as_str()?;
            let hex = uri.strip_prefix("textures/")?.strip_suffix(".png")?;
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            textures.push(hex.to_string());
        }
    }
    // glTF y is up and its z is the model's depth.
    Some(ModelFile {
        extents: [dx, dz, dy],
        textures,
    })
}

mod read;
pub use read::{MeshAlpha, MeshPrimitive, read_model_mesh};
mod shift;
pub(crate) use shift::shift_model_glb;

#[cfg(test)]
mod finish_tests;
#[cfg(test)]
pub(crate) mod tests;
