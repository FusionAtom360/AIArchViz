//! The triangles of a stored model GLB, for drawing it (T-570). Reads the form
//! [`super::write_model_glb`] writes; anything else, or a damaged file, is
//! None and never a panic.

use serde_json::Value;

use super::{EMISSIVE_STRENGTH, FLOAT, GLB_MAGIC, JSON_CHUNK, UNSIGNED_INT};

/// How a primitive's alpha is read (T-630).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MeshAlpha {
    Opaque,
    Mask { opacity: f32, cutoff: f32 },
    Blend { opacity: f32 },
}

/// One material's triangles, in glTF axes (y up) and meters.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPrimitive {
    pub positions: Vec<[f32; 3]>,
    /// One per position.
    pub normals: Vec<[f32; 3]>,
    /// One per position.
    pub uvs: Vec<[f32; 2]>,
    /// Three per triangle, each below the number of positions.
    pub indices: Vec<u32>,
    /// The linear base color factor.
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    /// The SHA-256 (hex) of the base color texture file.
    pub base_color_texture: Option<String>,
    /// The linear color it gives off, its strength included, over the
    /// emissive texture where there is one.
    pub emissive: [f32; 3],
    pub emissive_texture: Option<String>,
    pub alpha: MeshAlpha,
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(b.try_into().ok()?))
}

fn index(value: &Value) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok()
}

struct File<'a> {
    root: Value,
    bin: &'a [u8],
}

impl<'a> File<'a> {
    /// The bytes of accessor `at`, which must hold `kind` of `component`,
    /// `width` numbers of four bytes each.
    fn accessor(&self, at: &Value, kind: &str, component: u32, width: usize) -> Option<&'a [u8]> {
        let accessor = self.root.get("accessors")?.get(index(at)?)?;
        if accessor.get("type")?.as_str()? != kind
            || accessor.get("componentType")?.as_u64()? != u64::from(component)
        {
            return None;
        }
        let count = index(accessor.get("count")?)?;
        let view = self
            .root
            .get("bufferViews")?
            .get(index(accessor.get("bufferView")?)?)?;
        let start = index(view.get("byteOffset")?)?;
        let length = count.checked_mul(width.checked_mul(4)?)?;
        if length > index(view.get("byteLength")?)? {
            return None;
        }
        self.bin.get(start..start.checked_add(length)?)
    }

    fn floats<const N: usize>(&self, at: &Value, kind: &str) -> Option<Vec<[f32; N]>> {
        let (words, _) = self.accessor(at, kind, FLOAT, N)?.as_chunks::<4>();
        let (rows, _) = words.as_chunks::<N>();
        rows.iter()
            .map(|row| {
                let row = row.map(f32::from_le_bytes);
                row.iter().all(|v| v.is_finite()).then_some(row)
            })
            .collect()
    }

    /// The texture file `holder` names under `slot`.
    fn texture(&self, holder: &Value, slot: &str) -> Option<String> {
        let at = holder.get(slot)?.get("index")?;
        let source = self.root.get("textures")?.get(index(at)?)?.get("source")?;
        let uri = self.root.get("images")?.get(index(source)?)?.get("uri")?;
        let hex = uri.as_str()?.strip_prefix("textures/")?;
        let hex = hex.strip_suffix(".png")?;
        (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_string())
    }

    fn primitive(&self, p: &Value) -> Option<MeshPrimitive> {
        let attributes = p.get("attributes")?;
        let positions = self.floats::<3>(attributes.get("POSITION")?, "VEC3")?;
        let normals = self.floats::<3>(attributes.get("NORMAL")?, "VEC3")?;
        let uvs = self.floats::<2>(attributes.get("TEXCOORD_0")?, "VEC2")?;
        let (words, _) = self
            .accessor(p.get("indices")?, "SCALAR", UNSIGNED_INT, 1)?
            .as_chunks::<4>();
        let indices: Vec<u32> = words.iter().map(|w| u32::from_le_bytes(*w)).collect();
        if normals.len() != positions.len()
            || uvs.len() != positions.len()
            || indices
                .iter()
                .any(|i| usize::try_from(*i).map_or(true, |i| i >= positions.len()))
        {
            return None;
        }
        let material = self
            .root
            .get("materials")?
            .get(index(p.get("material")?)?)?;
        let pbr = material.get("pbrMetallicRoughness")?;
        let number = |v: &Value| v.as_f64().map(|v| (v as f32).clamp(0.0, 1.0));
        let color = pbr.get("baseColorFactor")?;
        Some(MeshPrimitive {
            positions,
            normals,
            uvs,
            indices,
            base_color: [
                number(color.get(0)?)?,
                number(color.get(1)?)?,
                number(color.get(2)?)?,
            ],
            metallic: number(pbr.get("metallicFactor")?)?,
            roughness: number(pbr.get("roughnessFactor")?)?,
            base_color_texture: self.texture(pbr, "baseColorTexture"),
            emissive: emissive(material),
            emissive_texture: self.texture(material, "emissiveTexture"),
            alpha: alpha(material, color.get(3).and_then(number).unwrap_or(1.0)),
        })
    }
}

fn emissive(material: &Value) -> [f32; 3] {
    let strength = material
        .get("extensions")
        .and_then(|e| e.get(EMISSIVE_STRENGTH)?.get("emissiveStrength")?.as_f64())
        .map_or(1.0, |s| (s as f32).clamp(0.0, 1000.0));
    let factor = material.get("emissiveFactor");
    [0, 1, 2].map(|k| {
        let value = factor.and_then(|f| f.get(k)?.as_f64()).unwrap_or(0.0);
        (value as f32).clamp(0.0, 1.0) * strength
    })
}

fn alpha(material: &Value, opacity: f32) -> MeshAlpha {
    match material.get("alphaMode").and_then(Value::as_str) {
        Some("MASK") => MeshAlpha::Mask {
            opacity,
            cutoff: material
                .get("alphaCutoff")
                .and_then(Value::as_f64)
                .map_or(0.5, |c| (c as f32).clamp(0.0, 1.0)),
        },
        Some("BLEND") => MeshAlpha::Blend { opacity },
        _ => MeshAlpha::Opaque,
    }
}

/// The primitives of the stored model in `bytes`.
pub fn read_model_mesh(bytes: &[u8]) -> Option<Vec<MeshPrimitive>> {
    if bytes.get(..4)? != GLB_MAGIC
        || usize::try_from(word(bytes, 8)?).ok()? != bytes.len()
        || word(bytes, 16)? != JSON_CHUNK
    {
        return None;
    }
    let json_end = 20usize.checked_add(usize::try_from(word(bytes, 12)?).ok()?)?;
    let root = serde_json::from_slice(bytes.get(20..json_end)?).ok()?;
    let file = File {
        root,
        // The binary chunk's header is its length and kind.
        bin: bytes.get(json_end.checked_add(8)?..)?,
    };
    let mut out = Vec::new();
    for mesh in file.root.get("meshes")?.as_array()? {
        for p in mesh.get("primitives")?.as_array()? {
            out.push(file.primitive(p)?);
        }
    }
    out.iter().any(|p| p.indices.len() >= 3).then_some(out)
}
