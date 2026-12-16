//! The stored form of a model (spec 10.2, 10.3, 11.3; Q-146).
//!
//! The converter writes a text form, which is parsed and checked here with
//! integer arithmetic only:
//!
//! ```text
//! m R G B METALLIC ROUGHNESS       a material, each 0 to 1
//! t <slot> <image index>           a texture of the current material
//! v X Y Z NX NY NZ [U V]           a corner; every three are a triangle
//! log <text>                       what the converter did
//! ```
//!
//! Positions are millimeters in element-local axes (x width, y depth, z
//! height), normals and texture coordinates have at most six decimals, and
//! texture coordinates are glTF's (v down). [`ParsedModel::store`] scales the
//! model to the declared dimensions, puts the origin at the center of its
//! footprint on the floor, and box projects the texture coordinates it lacks.

use std::collections::BTreeMap;
use std::fmt;

use crate::asset::{NormalizeError, Scale, normalize};
use crate::document::ContentHash;
use crate::items::half;
use crate::length::Length;
use crate::mesh_import::{MAX_OBJ_BYTES, MeshError, parse_mm};

/// One as a factor, a normal component or a texture coordinate.
pub const MODEL_UNIT: i64 = 1_000_000;

/// The image slots of a stored material (glTF metallic-roughness).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModelTextureSlot {
    BaseColor,
    Normal,
    /// Roughness in G, metallic in B.
    MetallicRoughness,
    Occlusion,
}

impl ModelTextureSlot {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "base_color" => Some(Self::BaseColor),
            "normal" => Some(Self::Normal),
            "metallic_roughness" => Some(Self::MetallicRoughness),
            "occlusion" => Some(Self::Occlusion),
            _ => None,
        }
    }
}

/// A material of a stored model. Factors are millionths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelMaterial {
    pub base_color: [u32; 3],
    pub metallic: u32,
    pub roughness: u32,
    /// The content hash of each texture.
    pub textures: BTreeMap<ModelTextureSlot, ContentHash>,
}

/// One material's triangles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPrimitive {
    pub material: ModelMaterial,
    pub positions: Vec<[Length; 3]>,
    /// Millionths, one per position.
    pub normals: Vec<[i32; 3]>,
    /// Millionths, one per position.
    pub uvs: Vec<[i64; 2]>,
    pub indices: Vec<u32>,
}

/// A model ready to be written as a GLB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredModel {
    pub primitives: Vec<StoredPrimitive>,
}

impl StoredModel {
    /// The least and greatest corner of the bounding box.
    pub fn bounds(&self) -> Option<([Length; 3], [Length; 3])> {
        bounds(self.primitives.iter().flat_map(|p| p.positions.iter()))
    }

    /// The bounding box's width, depth and height.
    pub fn extents(&self) -> Option<[Length; 3]> {
        self.bounds().and_then(sides)
    }
}

fn bounds<'a>(points: impl Iterator<Item = &'a [Length; 3]>) -> Option<([Length; 3], [Length; 3])> {
    points.fold(None, |acc, p| {
        let (mut lo, mut hi) = acc.unwrap_or((*p, *p));
        for ((l, h), v) in lo.iter_mut().zip(&mut hi).zip(p) {
            *l = (*l).min(*v);
            *h = (*h).max(*v);
        }
        Some((lo, hi))
    })
}

fn sides((lo, hi): ([Length; 3], [Length; 3])) -> Option<[Length; 3]> {
    let side = |i: usize| hi.get(i)?.checked_sub(*lo.get(i)?).ok();
    Some([side(0)?, side(1)?, side(2)?])
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Corner {
    position: [Length; 3],
    normal: [i64; 3],
    uv: Option<[i64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    base_color: [u32; 3],
    metallic: u32,
    roughness: u32,
    textures: BTreeMap<ModelTextureSlot, usize>,
    corners: Vec<Corner>,
}

/// A converter's model, checked but not yet scaled or placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedModel {
    blocks: Vec<Block>,
    log: Vec<String>,
}

/// Why a parsed model cannot be stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelError {
    Normalize(NormalizeError),
    /// A texture names an image there is no hash for.
    BadImage(usize),
    /// A coordinate or index is out of range.
    Overflow,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::Normalize(e) => write!(f, "{e}"),
            ModelError::BadImage(n) => write!(f, "a material names image {n}, which is missing"),
            ModelError::Overflow => f.write_str("the model is out of range"),
        }
    }
}

impl std::error::Error for ModelError {}

fn number(token: &str, line: usize) -> Result<i64, MeshError> {
    Ok(parse_mm(token, line)?.nanometers())
}

fn factor(token: &str, line: usize) -> Result<u32, MeshError> {
    let v = number(token, line)?;
    u32::try_from(v)
        .ok()
        .filter(|_| v <= MODEL_UNIT)
        .ok_or(MeshError::OutOfRange { line })
}

fn corner(tokens: &[&str], line: usize) -> Result<Corner, MeshError> {
    let (first, uv) = match tokens {
        [.., u, v] if tokens.len() == 8 => (
            tokens.get(..6).unwrap_or(&[]),
            Some([number(u, line)?, number(v, line)?]),
        ),
        _ => (tokens, None),
    };
    let [x, y, z, a, b, c] = first else {
        return Err(MeshError::BadLine { line });
    };
    Ok(Corner {
        position: [parse_mm(x, line)?, parse_mm(y, line)?, parse_mm(z, line)?],
        normal: [number(a, line)?, number(b, line)?, number(c, line)?],
        uv,
    })
}

/// Twice the area vector of a triangle, in square nanometers.
fn area_vector(a: &[Length; 3], b: &[Length; 3], c: &[Length; 3]) -> [i128; 3] {
    let d = |p: &[Length; 3]| {
        let mut out = [0i128; 3];
        for ((o, p), a) in out.iter_mut().zip(p).zip(a) {
            *o = i128::from(p.nanometers()) - i128::from(a.nanometers());
        }
        out
    };
    let ([ux, uy, uz], [vx, vy, vz]) = (d(b), d(c));
    [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx]
}

/// Parse and check a converter's model of at most `triangle_budget`
/// triangles.
pub fn parse_model_text(bytes: &[u8], triangle_budget: usize) -> Result<ParsedModel, MeshError> {
    if bytes.len() > MAX_OBJ_BYTES {
        return Err(MeshError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MeshError::NotText)?;
    let mut blocks: Vec<Block> = Vec::new();
    let mut log = Vec::new();
    let mut triangles = 0usize;
    let mut last = 0;
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        last = line;
        if let Some(note) = raw.strip_prefix("log ") {
            log.push(note.trim().to_string());
            continue;
        }
        let tokens: Vec<&str> = raw.split_whitespace().collect();
        let Some((directive, rest)) = tokens.split_first() else {
            continue;
        };
        let bad = MeshError::BadLine { line };
        match *directive {
            "m" => {
                check_whole(&blocks, line)?;
                let [r, g, b, metallic, roughness] = rest else {
                    return Err(bad);
                };
                blocks.push(Block {
                    base_color: [factor(r, line)?, factor(g, line)?, factor(b, line)?],
                    metallic: factor(metallic, line)?,
                    roughness: factor(roughness, line)?,
                    textures: BTreeMap::new(),
                    corners: Vec::new(),
                });
            }
            "t" => {
                let [slot, image] = rest else {
                    return Err(bad);
                };
                let slot = ModelTextureSlot::from_name(slot).ok_or(bad)?;
                let image = image.parse().map_err(|_| bad)?;
                blocks.last_mut().ok_or(bad)?.textures.insert(slot, image);
            }
            "v" => {
                let block = blocks.last_mut().ok_or(bad)?;
                block.corners.push(corner(rest, line)?);
                if let (0, [.., a, b, c]) = (block.corners.len() % 3, block.corners.as_slice()) {
                    if area_vector(&a.position, &b.position, &c.position) == [0; 3] {
                        return Err(MeshError::DegenerateTriangle { line });
                    }
                    triangles += 1;
                    if triangles > triangle_budget {
                        return Err(MeshError::OverBudget {
                            budget: triangle_budget,
                        });
                    }
                }
            }
            _ => return Err(MeshError::UnknownDirective { line }),
        }
    }
    check_whole(&blocks, last)?;
    blocks.retain(|b| !b.corners.is_empty());
    let parsed = ParsedModel { blocks, log };
    let Some(extents) = parsed.extents() else {
        return Err(MeshError::NoTriangles);
    };
    if extents.iter().any(|l| l.nanometers() <= 0) {
        return Err(MeshError::FlatMesh);
    }
    Ok(parsed)
}

/// The last block ends on a whole triangle.
fn check_whole(blocks: &[Block], line: usize) -> Result<(), MeshError> {
    match blocks.last() {
        Some(b) if b.corners.len() % 3 != 0 => Err(MeshError::NotATriangle { line }),
        _ => Ok(()),
    }
}

/// `v * to / from`, rounded half up; `v` is at least zero.
fn scaled(v: i128, to: i128, from: i128) -> Result<i128, ModelError> {
    v.checked_mul(to)
        .and_then(|p| p.checked_add(from / 2))
        .map(|p| p / from)
        .ok_or(ModelError::Overflow)
}

/// A normal under a per-axis scale of `to / from`: the inverse scale, made
/// unit length again.
fn tilted(n: [i64; 3], from: [i128; 3], to: [i128; 3]) -> [i64; 3] {
    let mut v = [0i128; 3];
    for (((v, n), from), to) in v.iter_mut().zip(n).zip(from).zip(to) {
        // The ratios are within 2% of one another, so millionths of
        // from / to keep their proportion.
        *v = i128::from(n) * (from.saturating_mul(1_000_000) / to.max(1));
    }
    let length = v
        .iter()
        .map(|c| c.unsigned_abs().saturating_mul(c.unsigned_abs()))
        .fold(0u128, u128::saturating_add)
        .isqrt();
    let length = i128::try_from(length).unwrap_or(i128::MAX).max(1);
    v.map(|c| i64::try_from(c * i128::from(MODEL_UNIT) / length).unwrap_or(0))
}

/// Texture coordinates by box projection, one unit per meter: the face the
/// triangle most nearly lies in decides which two axes are used, so that an
/// image stands upright on every side.
pub(crate) fn box_uv(face: [i128; 3], p: &[Length; 3]) -> [i64; 2] {
    let [x, y, z] = p.map(Length::nanometers);
    let [nx, ny, nz] = face;
    let (u, v) = if nx.abs() > ny.abs() && nx.abs() >= nz.abs() {
        (if nx > 0 { y } else { -y }, -z)
    } else if ny.abs() >= nz.abs() {
        (if ny < 0 { x } else { -x }, -z)
    } else {
        (x, if nz > 0 { -y } else { y })
    };
    // Nanometers to millionths of a meter.
    [u.div_euclid(1000), v.div_euclid(1000)]
}

impl ParsedModel {
    /// The width, depth and height of the converter's mesh.
    pub fn extents(&self) -> Option<[Length; 3]> {
        bounds(
            self.blocks
                .iter()
                .flat_map(|b| b.corners.iter().map(|c| &c.position)),
        )
        .and_then(sides)
    }

    /// The stored form at `declared` width, depth and height, or at the
    /// mesh's own size when there is none (a manufacturer STEP, DEC-45).
    /// `images` are the content hashes of the textures, by image index.
    /// Also returns what was done, for the asset's converter log.
    pub fn store(
        &self,
        declared: Option<[Length; 3]>,
        images: &[ContentHash],
    ) -> Result<(StoredModel, Vec<String>), ModelError> {
        let mut log = self.log.clone();
        let (lo, hi) = bounds(
            self.blocks
                .iter()
                .flat_map(|b| b.corners.iter().map(|c| &c.position)),
        )
        .ok_or(ModelError::Overflow)?;
        let own = sides((lo, hi)).ok_or(ModelError::Overflow)?;
        let target = declared.unwrap_or(own);
        let scale = normalize(own, target).map_err(ModelError::Normalize)?;
        log.extend(scale.log_entry());
        let from = own.map(|l| i128::from(l.nanometers()));
        let to = target.map(|l| i128::from(l.nanometers()));
        let low = lo.map(|l| i128::from(l.nanometers()));
        // Footprint centered on the origin, base on z = 0.
        let origin = [-half(to[0]), -half(to[1]), 0];
        let place = |p: &[Length; 3]| -> Result<[Length; 3], ModelError> {
            let mut out = [Length::from_nanometers(0); 3];
            for ((((out, p), low), (from, to)), origin) in out
                .iter_mut()
                .zip(p)
                .zip(low)
                .zip(from.into_iter().zip(to))
                .zip(origin)
            {
                let at = scaled(i128::from(p.nanometers()) - low, to, from)? + origin;
                *out =
                    Length::from_nanometers(i64::try_from(at).map_err(|_| ModelError::Overflow)?);
            }
            Ok(out)
        };
        let mut primitives = Vec::new();
        let mut projected = false;
        for block in &self.blocks {
            let textures = block
                .textures
                .iter()
                .map(|(slot, n)| {
                    let hash = images.get(*n).ok_or(ModelError::BadImage(*n))?;
                    Ok((*slot, hash.clone()))
                })
                .collect::<Result<BTreeMap<_, _>, ModelError>>()?;
            let mut out = StoredPrimitive {
                material: ModelMaterial {
                    base_color: block.base_color,
                    metallic: block.metallic,
                    roughness: block.roughness,
                    textures,
                },
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                indices: Vec::new(),
            };
            let mut seen = BTreeMap::new();
            for triangle in block.corners.as_chunks::<3>().0 {
                let points = triangle
                    .iter()
                    .map(|c| place(&c.position))
                    .collect::<Result<Vec<_>, _>>()?;
                let [a, b, c] = points.as_slice() else {
                    return Err(ModelError::Overflow);
                };
                let face = area_vector(a, b, c);
                for (corner, p) in triangle.iter().zip(&points) {
                    let n = match scale {
                        Scale::Uniform(_) => corner.normal,
                        Scale::NonUniform { .. } => tilted(corner.normal, from, to),
                    };
                    let n = n.map(|v| i32::try_from(v).unwrap_or(0));
                    let uv = corner.uv.unwrap_or_else(|| {
                        projected = true;
                        box_uv(face, p)
                    });
                    let key = (*p, n, uv);
                    let index = match seen.get(&key) {
                        Some(&i) => i,
                        None => {
                            let i = u32::try_from(out.positions.len())
                                .map_err(|_| ModelError::Overflow)?;
                            out.positions.push(*p);
                            out.normals.push(n);
                            out.uvs.push(uv);
                            seen.insert(key, i);
                            i
                        }
                    };
                    out.indices.push(index);
                }
            }
            primitives.push(out);
        }
        if projected {
            log.push("texture coordinates: box projection at 1 unit per meter".to_string());
        }
        Ok((StoredModel { primitives }, log))
    }
}

#[cfg(test)]
mod tests;
