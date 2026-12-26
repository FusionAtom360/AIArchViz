//! The stored form of a model (spec 10.2, 10.3, 11.3; Q-146).
//!
//! The converter writes a text form, which is parsed and checked here with
//! integer arithmetic only:
//!
//! ```text
//! m R G B METALLIC ROUGHNESS       a material, each 0 to 1
//! t <slot> <image index>           a texture of the current material
//! e R G B STRENGTH                 the light it gives off (T-630)
//! a mask OPACITY CUTOFF            it is cut out, or `a blend OPACITY`
//! v X Y Z NX NY NZ [U V]           a corner; every three are a triangle
//! log <text>                       what the converter did
//! ```
//!
//! Positions are millimeters in element-local axes (x width, y depth, z
//! height), normals and texture coordinates have at most six decimals, and
//! texture coordinates are glTF's (v down). [`ParsedModel::store`] keeps the
//! model's size, or scales it uniformly when asked to (DEC-396), puts the
//! origin at the center of its footprint on the floor, and box projects the
//! texture coordinates it lacks.

use std::collections::BTreeMap;
use std::fmt;

use crate::asset::{Ratio, exceeds_box, shrink_ratio};
use crate::document::ContentHash;
use crate::items::half;
use crate::length::Length;
use crate::mesh_import::{MAX_OBJ_BYTES, MeshError, parse_mm};

mod finish;
pub use finish::{MAX_EMISSIVE_STRENGTH, ModelAlpha, ModelEmission};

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
    /// The colors the material gives off, sRGB.
    Emissive,
}

impl ModelTextureSlot {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "base_color" => Some(Self::BaseColor),
            "normal" => Some(Self::Normal),
            "metallic_roughness" => Some(Self::MetallicRoughness),
            "occlusion" => Some(Self::Occlusion),
            "emissive" => Some(Self::Emissive),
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
    /// None for a material that gives off no light.
    pub emission: Option<ModelEmission>,
    pub alpha: ModelAlpha,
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
    emission: Option<ModelEmission>,
    alpha: ModelAlpha,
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
    /// A texture names an image there is no hash for.
    BadImage(usize),
    /// A coordinate or index is out of range.
    Overflow,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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

/// Parse and check a converter's model.
pub fn parse_model_text(bytes: &[u8]) -> Result<ParsedModel, MeshError> {
    if bytes.len() > MAX_OBJ_BYTES {
        return Err(MeshError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MeshError::NotText)?;
    let mut blocks: Vec<Block> = Vec::new();
    let mut log = Vec::new();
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
                    emission: None,
                    alpha: ModelAlpha::Opaque,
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
            "e" => {
                blocks.last_mut().ok_or(bad)?.emission = finish::emission_line(rest, line)?;
            }
            "a" => {
                blocks.last_mut().ok_or(bad)?.alpha = finish::alpha_line(rest, line)?;
            }
            "v" => {
                let block = blocks.last_mut().ok_or(bad)?;
                block.corners.push(corner(rest, line)?);
                if let (0, [.., a, b, c]) = (block.corners.len() % 3, block.corners.as_slice())
                    && area_vector(&a.position, &b.position, &c.position) == [0; 3]
                {
                    return Err(MeshError::DegenerateTriangle { line });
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

    /// The factor that brings the model down into the box `boxed`, when it
    /// is larger than the box by more than the tolerance.
    pub fn shrink_into(&self, boxed: [Length; 3]) -> Option<Ratio> {
        let own = self.extents()?;
        exceeds_box(own, boxed)
            .then(|| shrink_ratio(own, boxed))
            .flatten()
    }

    /// The stored form at the mesh's own size, or with every axis scaled by
    /// `scale`. `images` are the content hashes of the textures, by image
    /// index. Also returns what was done, for the asset's converter log.
    pub fn store(
        &self,
        scale: Option<Ratio>,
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
        let (num, den) = match scale {
            Some(r) => {
                log.push(format!(
                    "scaled down uniformly by {}/{} to fit the declared size",
                    r.numerator, r.denominator
                ));
                (i128::from(r.numerator), i128::from(r.denominator))
            }
            None => (1, 1),
        };
        if num <= 0 || den <= 0 {
            return Err(ModelError::Overflow);
        }
        let mut to = [0i128; 3];
        for (to, own) in to.iter_mut().zip(own) {
            *to = scaled(i128::from(own.nanometers()), num, den)?;
        }
        let low = lo.map(|l| i128::from(l.nanometers()));
        // Footprint centered on the origin, base on z = 0.
        let origin = [-half(to[0]), -half(to[1]), 0];
        let place = |p: &[Length; 3]| -> Result<[Length; 3], ModelError> {
            let mut out = [Length::from_nanometers(0); 3];
            for (((out, p), low), origin) in out.iter_mut().zip(p).zip(low).zip(origin) {
                let at = scaled(i128::from(p.nanometers()) - low, num, den)? + origin;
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
                    emission: block.emission,
                    alpha: block.alpha,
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
                    // A uniform scale leaves a normal as it is.
                    let n = corner.normal.map(|v| i32::try_from(v).unwrap_or(0));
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

#[cfg(test)]
mod finish_tests;
