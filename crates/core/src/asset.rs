//! Asset rules for models (spec 10.1, 10.2, 10.4, 12.3; Q-130).
//!
//! - License: Unknown is blocked unless the user recorded an override note.
//! - Packaging: a model whose license does not permit packaging, or whose
//!   permission is unknown, or whose class is Restricted or blocked, exports
//!   as its type's Proxy box.
//! - Normalization: a mesh is scaled per axis so its bounding box equals the
//!   declared dimensions exactly. Equal ratios are a free uniform scale. Axis
//!   ratios that differ by at most 2% (max over min, minus one) are a
//!   permitted, logged non-uniform scale. Beyond 2% the asset is rejected.
//! - Footprint: a model variant's declared width and depth stay within 2% of
//!   its slot owner's, per axis.
//!
//! Everything here is exact integer arithmetic on nanometers, and nothing
//! panics on bad input.

use std::collections::BTreeMap;
use std::fmt;

use sha2::{Digest, Sha256};

use crate::document::{
    Asset, AssetKind, ColorSpace, ContentHash, DeclaredDimensions, Document, Fidelity,
    LicenseClass, MapKind, Material, TextureMap, TileSize, VariantKind,
};
use crate::identity::Uuid;
use crate::length::Length;
use crate::params::Reason;
use crate::units::format_length;

/// The permitted deviation, in percent, of non-uniform scale and of a
/// variant's footprint (10.2).
pub const TOLERANCE_PERCENT: u32 = 2;

/// An Unknown license class with no recorded override note (10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LicenseBlocked;

impl fmt::Display for LicenseBlocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the license class is Unknown; record an override note to use it")
    }
}

impl std::error::Error for LicenseBlocked {}

/// Whether `asset` may be used at all: Unknown is blocked unless the user
/// recorded a non-blank override note (10.4).
pub fn check_license(asset: &Asset) -> Result<(), LicenseBlocked> {
    if asset.license_class == LicenseClass::Unknown && !has_note(asset) {
        return Err(LicenseBlocked);
    }
    Ok(())
}

fn has_note(asset: &Asset) -> bool {
    asset
        .license_override_note
        .as_deref()
        .is_some_and(|n| !n.trim().is_empty())
}

/// What an element type exports as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageForm {
    /// Its model goes into the package.
    Model,
    /// Its Proxy box does. The reason is None when the type has no model.
    Proxy(Option<Reason>),
}

/// The form a type exports in, given its model asset, if it has one (10.4).
pub fn package_form(model: Option<&Asset>) -> PackageForm {
    let Some(asset) = model else {
        return PackageForm::Proxy(None);
    };
    let reason = if asset.license_class == LicenseClass::Restricted {
        Some(Reason::LicenseRestricted)
    } else if check_license(asset).is_err() {
        Some(Reason::LicenseUnknown)
    } else {
        match asset.may_package {
            Some(true) => None,
            Some(false) => Some(Reason::PackagingNotPermitted),
            None => Some(Reason::PackagingUnknown),
        }
    };
    reason.map_or(PackageForm::Model, |r| PackageForm::Proxy(Some(r)))
}

/// An exact scale factor, declared over mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    pub numerator: i64,
    pub denominator: i64,
}

/// How a mesh's bounding box is scaled to the declared dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    /// One factor for all three axes.
    Uniform(Ratio),
    /// One factor per axis (x, y, z), within the tolerance. It is logged.
    NonUniform {
        axes: [Ratio; 3],
        deviation_ppm: u32,
    },
}

impl Scale {
    /// The converter-log line of a permitted non-uniform scale.
    pub fn log_entry(&self) -> Option<String> {
        match self {
            Scale::Uniform(_) => None,
            Scale::NonUniform {
                axes,
                deviation_ppm,
            } => {
                let [x, y, z] = axes.map(|r| format!("{}/{}", r.numerator, r.denominator));
                Some(format!(
                    "non-uniform scale {}.{:04}% (x {x}, y {y}, z {z})",
                    deviation_ppm / 10_000,
                    deviation_ppm % 10_000
                ))
            }
        }
    }
}

/// Why a mesh cannot be normalized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalizeError {
    /// A mesh or declared extent is zero or negative.
    NotPositive,
    /// The non-uniform scale exceeds the tolerance: the asset is rejected.
    BeyondTolerance {
        deviation_ppm: u64,
    },
    Overflow,
}

impl fmt::Display for NormalizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NormalizeError::NotPositive => f.write_str("a model extent is not positive"),
            NormalizeError::BeyondTolerance { deviation_ppm } => write!(
                f,
                "the model would need a non-uniform scale of {}.{:04}%, beyond {TOLERANCE_PERCENT}%",
                deviation_ppm / 10_000,
                deviation_ppm % 10_000
            ),
            NormalizeError::Overflow => f.write_str("a model extent is out of range"),
        }
    }
}

impl std::error::Error for NormalizeError {}

/// The scale taking a mesh bounding box `mesh` (x, y, z extents) to
/// `declared`, or why it cannot be (10.2).
pub fn normalize(mesh: [Length; 3], declared: [Length; 3]) -> Result<Scale, NormalizeError> {
    let nm = |l: Length| i128::from(l.nanometers());
    if mesh.iter().chain(&declared).any(|l| nm(*l) <= 0) {
        return Err(NormalizeError::NotPositive);
    }
    let ratios = [0, 1, 2].map(|i| {
        let (m, d) = (mesh.get(i).copied(), declared.get(i).copied());
        Ratio {
            numerator: d.map_or(0, Length::nanometers),
            denominator: m.map_or(0, Length::nanometers),
        }
    });
    // Ratio a is less than b when a.num * b.den < b.num * a.den. Each
    // product of two i64 fits an i128.
    let key = |a: &Ratio, b: &Ratio| {
        (i128::from(a.numerator) * i128::from(b.denominator))
            .cmp(&(i128::from(b.numerator) * i128::from(a.denominator)))
    };
    let (Some(lo), Some(hi)) = (
        ratios.iter().min_by(|a, b| key(a, b)),
        ratios.iter().max_by(|a, b| key(a, b)),
    ) else {
        return Err(NormalizeError::NotPositive);
    };
    if key(lo, hi).is_eq() {
        return Ok(Scale::Uniform(*lo));
    }
    // hi / lo = high / low, and the deviation is that minus one.
    let high = i128::from(hi.numerator) * i128::from(lo.denominator);
    let low = i128::from(hi.denominator) * i128::from(lo.numerator);
    let excess = high - low;
    let ppm = excess
        .checked_mul(1_000_000)
        .map(|e| e / low)
        .ok_or(NormalizeError::Overflow)?;
    let allowed = excess.checked_mul(100).ok_or(NormalizeError::Overflow)?
        <= low
            .checked_mul(i128::from(TOLERANCE_PERCENT))
            .ok_or(NormalizeError::Overflow)?;
    if !allowed {
        return Err(NormalizeError::BeyondTolerance {
            deviation_ppm: u64::try_from(ppm).unwrap_or(u64::MAX),
        });
    }
    Ok(Scale::NonUniform {
        axes: ratios,
        deviation_ppm: u32::try_from(ppm).map_err(|_| NormalizeError::Overflow)?,
    })
}

/// An axis of a mesh bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleAxis {
    X,
    Y,
    Z,
}

impl ScaleAxis {
    fn index(self) -> usize {
        match self {
            ScaleAxis::X => 0,
            ScaleAxis::Y => 1,
            ScaleAxis::Z => 2,
        }
    }
}

/// A mesh scaled uniformly so one axis equals its declared length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnchoredScale {
    /// The one factor, declared over mesh on the anchored axis.
    pub scale: Ratio,
    /// The scaled bounding box. The anchored axis is exactly the declared
    /// length; the others come from the mesh, each rounded to the nearest
    /// nanometer (half away from zero), and carry no declared authority.
    pub extents: [Length; 3],
}

/// Scale a mesh bounding box uniformly so `axis` equals `declared` (10.2,
/// 10.6). A generator's mesh has a declared length on one axis only (the
/// photo's one known dimension); the other extents are its own and are a
/// Proposed value until the user confirms them (9.2).
pub fn normalize_to_axis(
    mesh: [Length; 3],
    axis: ScaleAxis,
    declared: Length,
) -> Result<AnchoredScale, NormalizeError> {
    let nm = |l: Length| i128::from(l.nanometers());
    if nm(declared) <= 0 || mesh.iter().any(|l| nm(*l) <= 0) {
        return Err(NormalizeError::NotPositive);
    }
    let anchor = mesh
        .get(axis.index())
        .copied()
        .ok_or(NormalizeError::NotPositive)?;
    let scale = Ratio {
        numerator: declared.nanometers(),
        denominator: anchor.nanometers(),
    };
    let mut extents = [declared; 3];
    for (slot, m) in extents.iter_mut().zip(mesh) {
        // m * declared / anchor, rounded half up (all terms are positive).
        let top = nm(m)
            .checked_mul(nm(declared))
            .ok_or(NormalizeError::Overflow)?;
        let bottom = nm(anchor);
        let rounded = (top + bottom / 2) / bottom;
        *slot =
            Length::from_nanometers(i64::try_from(rounded).map_err(|_| NormalizeError::Overflow)?);
    }
    Ok(AnchoredScale { scale, extents })
}

/// An axis of a footprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootprintAxis {
    Width,
    Depth,
}

/// A variant footprint extent outside the tolerance (12.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootprintMismatch {
    pub axis: FootprintAxis,
    pub owner: Length,
    pub variant: Length,
}

/// The first axis on which `variant`'s declared footprint differs from
/// `owner`'s by more than the tolerance, if any.
pub fn footprint_mismatch(
    owner: &DeclaredDimensions,
    variant: &DeclaredDimensions,
) -> Option<FootprintMismatch> {
    [
        (FootprintAxis::Width, owner.width, variant.width),
        (FootprintAxis::Depth, owner.depth, variant.depth),
    ]
    .into_iter()
    .find(|(_, o, v)| {
        let diff = (i128::from(v.nanometers()) - i128::from(o.nanometers())).abs();
        diff * 100 > i128::from(o.nanometers()).abs() * i128::from(TOLERANCE_PERCENT)
    })
    .map(|(axis, owner, variant)| FootprintMismatch {
        axis,
        owner,
        variant,
    })
}

/// A model variant slot the Scene Package cannot carry (12.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotProblem {
    /// The owner is neither an occurrence nor an element type.
    UnknownOwner { slot: Uuid, owner: Uuid },
    /// An option is not an element type.
    UnknownOption { slot: Uuid, option: Uuid },
    /// An option's footprint differs from the owner's beyond the tolerance.
    Footprint {
        slot: Uuid,
        option: Uuid,
        mismatch: FootprintMismatch,
    },
}

/// Every problem of every Model variant slot, in slot then option order.
pub fn model_slot_problems(doc: &Document) -> Vec<SlotProblem> {
    let mut out = Vec::new();
    for (slot, s) in &doc.variant_slots {
        if s.kind != VariantKind::Model {
            continue;
        }
        let owner_type = doc
            .occurrences
            .get(&s.owner)
            .map_or(s.owner, |o| o.element_type);
        let Some(owner) = doc.element_types.get(&owner_type) else {
            out.push(SlotProblem::UnknownOwner {
                slot: *slot,
                owner: s.owner,
            });
            continue;
        };
        for option in &s.options {
            match doc.element_types.get(option) {
                None => out.push(SlotProblem::UnknownOption {
                    slot: *slot,
                    option: *option,
                }),
                Some(v) => {
                    if let Some(mismatch) =
                        footprint_mismatch(&owner.declared_dimensions, &v.declared_dimensions)
                    {
                        out.push(SlotProblem::Footprint {
                            slot: *slot,
                            option: *option,
                            mismatch,
                        });
                    }
                }
            }
        }
    }
    out
}

// ---- Materials and texture sets (10, 10.1, 10.2, 10.4; Q-139) ----

/// The content hash of a texture set: SHA-256 over one line per map, in map
/// kind order, `<kind>:<map content hash>\n` (10).
pub fn texture_set_hash(maps: &BTreeMap<MapKind, TextureMap>) -> ContentHash {
    let mut hasher = Sha256::new();
    for (kind, map) in maps {
        hasher.update(kind.name().as_bytes());
        hasher.update(b":");
        hasher.update(map.content_hash.as_str().as_bytes());
        hasher.update(b"\n");
    }
    ContentHash::from_digest(hasher.finalize().into())
}

/// A texture set the Scene Package cannot carry (10, 10.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureProblem {
    /// The asset is not a texture set, or a model asset holds maps.
    WrongKind,
    /// A texture set has no base color map.
    NoBaseColor,
    /// A map has a zero pixel dimension.
    EmptyMap(MapKind),
    /// A map's pixel size differs from the base color map's.
    PixelSize {
        kind: MapKind,
        expected: [u32; 2],
        found: [u32; 2],
    },
    /// A map's color space is wrong for its kind: base color is sRGB, every
    /// other map is linear.
    ColorSpace { kind: MapKind, found: ColorSpace },
    /// The asset's content hash is not the hash of its maps.
    Hash,
}

/// The color space a map of `kind` must carry (10).
pub fn expected_color_space(kind: MapKind) -> ColorSpace {
    match kind {
        MapKind::BaseColor => ColorSpace::Srgb,
        MapKind::Normal
        | MapKind::Roughness
        | MapKind::Metallic
        | MapKind::AmbientOcclusion
        | MapKind::Height => ColorSpace::Linear,
    }
}

/// Every problem of a texture set: a missing base color map first, then each
/// map in kind order (empty, pixel size, color space), then the hash. Pixel
/// sizes are compared with the base color map's, or with the first map's
/// when there is none.
pub fn texture_set_problems(asset: &Asset) -> Vec<TextureProblem> {
    if asset.kind != AssetKind::TextureSet {
        return vec![TextureProblem::WrongKind];
    }
    let mut out = Vec::new();
    let reference = asset
        .maps
        .get(&MapKind::BaseColor)
        .or_else(|| asset.maps.values().next())
        .map(|m| [m.width_px, m.height_px]);
    if !asset.maps.contains_key(&MapKind::BaseColor) {
        out.push(TextureProblem::NoBaseColor);
    }
    for (kind, map) in &asset.maps {
        let size = [map.width_px, map.height_px];
        if size.contains(&0) {
            out.push(TextureProblem::EmptyMap(*kind));
        } else if let Some(expected) = reference
            && !expected.contains(&0)
            && expected != size
        {
            out.push(TextureProblem::PixelSize {
                kind: *kind,
                expected,
                found: size,
            });
        }
        if map.color_space != expected_color_space(*kind) {
            out.push(TextureProblem::ColorSpace {
                kind: *kind,
                found: map.color_space,
            });
        }
    }
    if asset.content_hash != texture_set_hash(&asset.maps) {
        out.push(TextureProblem::Hash);
    }
    out
}

/// A material the document cannot carry (10.1, 10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialProblem {
    UnknownAsset {
        material: Uuid,
        asset: Uuid,
    },
    /// The material's asset is not a texture set.
    NotATextureSet {
        material: Uuid,
        asset: Uuid,
    },
    /// The material's fidelity differs from its asset's, and it is not a
    /// downgrade to Proxy; or it claims a fidelity above Proxy with no
    /// asset.
    Fidelity {
        material: Uuid,
        material_fidelity: Fidelity,
    },
    /// A tile size with a width or height that is not positive.
    TileSizeNotPositive {
        material: Uuid,
    },
}

/// Every problem of every material, in material id order.
pub fn material_problems(doc: &Document) -> Vec<MaterialProblem> {
    let mut out = Vec::new();
    for (id, m) in &doc.materials {
        let material = *id;
        if let Some(t) = &m.tile_size
            && (t.width.nanometers() <= 0 || t.height.nanometers() <= 0)
        {
            out.push(MaterialProblem::TileSizeNotPositive { material });
        }
        let claims = m.fidelity != Fidelity::Proxy;
        let bad_fidelity = MaterialProblem::Fidelity {
            material,
            material_fidelity: m.fidelity,
        };
        match m.asset {
            None => {
                if claims {
                    out.push(bad_fidelity);
                }
            }
            Some(asset) => match doc.assets.get(&asset) {
                None => out.push(MaterialProblem::UnknownAsset { material, asset }),
                Some(a) if a.kind != AssetKind::TextureSet => {
                    out.push(MaterialProblem::NotATextureSet { material, asset });
                }
                Some(a) => {
                    if claims && m.fidelity != a.fidelity {
                        out.push(bad_fidelity);
                    }
                }
            },
        }
    }
    out
}

/// What a material exports as, given its asset if it has one (10.4). A
/// material at fidelity Proxy exports its Proxy values whatever its asset;
/// any other follows the same rules as a model (`package_form`).
pub fn material_package_form(material: &Material, asset: Option<&Asset>) -> PackageForm {
    if material.fidelity == Fidelity::Proxy {
        return PackageForm::Proxy(None);
    }
    package_form(asset)
}

/// How a texture's pixel aspect compares with its tile's aspect (10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureScale {
    /// The aspects are equal: a free uniform scale.
    Exact,
    /// The aspects differ by at most the tolerance: permitted and logged.
    Logged { deviation_ppm: u32 },
}

impl TextureScale {
    /// The converter-log line of a permitted aspect difference.
    pub fn log_entry(&self, pixels: [u32; 2], tile: &TileSize) -> Option<String> {
        match self {
            TextureScale::Exact => None,
            TextureScale::Logged { deviation_ppm } => Some(format!(
                "texture aspect differs from the tile aspect by {}.{:04}% (pixels {} x {}, tile {} x {})",
                deviation_ppm / 10_000,
                deviation_ppm % 10_000,
                pixels[0],
                pixels[1],
                format_length(tile.width),
                format_length(tile.height)
            )),
        }
    }
}

/// Why a texture set cannot be normalized to a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureError {
    /// A pixel or tile dimension is zero or negative.
    NotPositive,
    /// The pixel aspect differs from the tile aspect by more than the
    /// tolerance.
    BeyondTolerance {
        deviation_ppm: u64,
    },
    Overflow,
}

/// What to do with an imported texture set (10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureDecision {
    Normalized(TextureScale),
    /// Beyond the tolerance, with a base color map: the material becomes a
    /// Proxy whose base color is the mean of that map.
    Downgraded {
        base_color: [u8; 3],
        deviation_ppm: u64,
    },
    Rejected(TextureError),
}

/// Whether a texture set of `pixels` (width, height) spans `tile` (10.2).
/// `base_color_mean` is the mean sRGB color of the base color map, computed
/// by the texture converter (T-511); None means there is no such map.
pub fn decide_texture(
    pixels: [u32; 2],
    tile: &TileSize,
    base_color_mean: Option<[u8; 3]>,
) -> TextureDecision {
    let [width_px, height_px] = pixels;
    let (tile_w, tile_h) = (tile.width.nanometers(), tile.height.nanometers());
    if width_px == 0 || height_px == 0 || tile_w <= 0 || tile_h <= 0 {
        return TextureDecision::Rejected(TextureError::NotPositive);
    }
    // The pixel aspect is width_px / height_px and the tile's is tile_w /
    // tile_h; cross-multiplied they are a and b. Each product of a u32 and
    // an i64 fits an i128.
    let a = i128::from(width_px) * i128::from(tile_h);
    let b = i128::from(height_px) * i128::from(tile_w);
    if a == b {
        return TextureDecision::Normalized(TextureScale::Exact);
    }
    let (low, high) = (a.min(b), a.max(b));
    let excess = high - low;
    let (Some(ppm), Some(scaled), Some(limit)) = (
        excess.checked_mul(1_000_000).map(|e| e / low),
        excess.checked_mul(100),
        low.checked_mul(i128::from(TOLERANCE_PERCENT)),
    ) else {
        return TextureDecision::Rejected(TextureError::Overflow);
    };
    if scaled <= limit {
        return match u32::try_from(ppm) {
            Ok(deviation_ppm) => {
                TextureDecision::Normalized(TextureScale::Logged { deviation_ppm })
            }
            Err(_) => TextureDecision::Rejected(TextureError::Overflow),
        };
    }
    let deviation_ppm = u64::try_from(ppm).unwrap_or(u64::MAX);
    match base_color_mean {
        Some(base_color) => TextureDecision::Downgraded {
            base_color,
            deviation_ppm,
        },
        None => TextureDecision::Rejected(TextureError::BeyondTolerance { deviation_ppm }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{
        AssetKind, AssetProvenance, Authority, ContentHash, Fidelity, VariantSlot,
    };
    use crate::items::proxy_box;
    use crate::items::tests::{BOX, IN, base, floor, len, put, uid as kind_uid};
    use proptest::prelude::*;

    fn uid(n: u8) -> Uuid {
        kind_uid(40, n)
    }

    fn opt() -> Uuid {
        uid(2)
    }

    fn asset(class: LicenseClass, note: Option<&str>, may_package: Option<bool>) -> Asset {
        Asset {
            content_hash: ContentHash::parse(&format!("sha256:{}", "a".repeat(64)))
                .unwrap_or_else(|| unreachable!()),
            source_url: None,
            license: "test".into(),
            fidelity: Fidelity::Library,
            converter_log: vec![],
            license_class: class,
            license_override_note: note.map(Into::into),
            may_package,
            provenance: AssetProvenance::default(),
            kind: AssetKind::Model,
            maps: BTreeMap::new(),
        }
    }

    fn dims(w: i64, d: i64, h: i64) -> DeclaredDimensions {
        DeclaredDimensions {
            width: len(w),
            depth: len(d),
            height: len(h),
            authority: Authority::ManufacturerSpec,
        }
    }

    // ---- Fidelity tiers, declared dimensions with source, provenance ----

    #[test]
    fn the_four_fidelity_tiers_round_trip_by_name() {
        for (tier, name) in [
            (Fidelity::Exact, "exact"),
            (Fidelity::Library, "library"),
            (Fidelity::Generated, "generated"),
            (Fidelity::Proxy, "proxy"),
        ] {
            let json = serde_json::to_string(&tier).unwrap_or_default();
            assert_eq!(json, format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<Fidelity>(&json).ok(), Some(tier));
        }
    }

    #[test]
    fn declared_dimensions_carry_their_authority_and_the_type_its_source() {
        let mut t = proxy_box(
            "Lathe",
            len(48 * IN),
            len(24 * IN),
            len(40 * IN),
            Authority::ManufacturerSpec,
        );
        t.source = "https://example.com/lathe-spec.pdf".into();
        let v = serde_json::to_value(&t).unwrap_or_default();
        assert_eq!(v["declared_dimensions"]["authority"], "manufacturer_spec");
        assert_eq!(v["source"], "https://example.com/lathe-spec.pdf");
    }

    #[test]
    fn provenance_and_license_fields_round_trip_and_default_when_absent() {
        let mut a = asset(LicenseClass::Attribution, None, Some(true));
        a.provenance = AssetProvenance {
            source_urls: vec!["https://example.com/a".into()],
            generator: Some("triposr 0.1".into()),
            seed: Some(7),
            input_hash: ContentHash::parse(&format!("sha256:{}", "b".repeat(64))),
        };
        let json = serde_json::to_string(&a).unwrap_or_default();
        assert_eq!(serde_json::from_str::<Asset>(&json).ok(), Some(a));
        // A file written before T-501 has none of the new fields.
        let old = format!(
            r#"{{"content_hash":"sha256:{}","source_url":null,"license":"x","fidelity":"proxy","converter_log":[]}}"#,
            "c".repeat(64)
        );
        let a: Asset = serde_json::from_str(&old).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(a.license_class, LicenseClass::Unknown);
        assert_eq!(a.license_override_note, None);
        assert_eq!(a.may_package, None);
        assert_eq!(a.provenance, AssetProvenance::default());
    }

    // ---- License classes ----

    #[test]
    fn unknown_is_blocked_without_a_note() {
        for note in [None, Some(""), Some("   ")] {
            let a = asset(LicenseClass::Unknown, note, Some(true));
            assert_eq!(check_license(&a), Err(LicenseBlocked), "note {note:?}");
        }
    }

    #[test]
    fn unknown_is_allowed_with_a_recorded_note() {
        let a = asset(
            LicenseClass::Unknown,
            Some("owner confirmed by email 2026-12-01"),
            None,
        );
        assert_eq!(check_license(&a), Ok(()));
    }

    #[test]
    fn every_other_class_is_allowed() {
        for c in [
            LicenseClass::PublicDomainCc0,
            LicenseClass::Attribution,
            LicenseClass::Commercial,
            LicenseClass::Restricted,
        ] {
            assert_eq!(check_license(&asset(c, None, None)), Ok(()), "{c:?}");
        }
    }

    // ---- Packaging permission ----

    #[test]
    fn a_permitted_model_exports_as_its_model() {
        let a = asset(LicenseClass::PublicDomainCc0, None, Some(true));
        assert_eq!(package_form(Some(&a)), PackageForm::Model);
    }

    #[test]
    fn a_type_without_a_model_exports_its_proxy_box_with_no_reason() {
        assert_eq!(package_form(None), PackageForm::Proxy(None));
    }

    #[test]
    fn a_model_that_may_not_be_packaged_falls_back_to_the_proxy_box() {
        let a = asset(LicenseClass::Commercial, None, Some(false));
        assert_eq!(
            package_form(Some(&a)),
            PackageForm::Proxy(Some(Reason::PackagingNotPermitted))
        );
    }

    #[test]
    fn unknown_packaging_permission_falls_back_to_the_proxy_box() {
        let a = asset(LicenseClass::Attribution, None, None);
        assert_eq!(
            package_form(Some(&a)),
            PackageForm::Proxy(Some(Reason::PackagingUnknown))
        );
    }

    #[test]
    fn a_restricted_model_falls_back_even_when_packaging_is_marked_permitted() {
        let a = asset(LicenseClass::Restricted, None, Some(true));
        assert_eq!(
            package_form(Some(&a)),
            PackageForm::Proxy(Some(Reason::LicenseRestricted))
        );
    }

    #[test]
    fn an_unknown_class_falls_back_unless_the_user_recorded_a_note() {
        let blocked = asset(LicenseClass::Unknown, None, Some(true));
        assert_eq!(
            package_form(Some(&blocked)),
            PackageForm::Proxy(Some(Reason::LicenseUnknown))
        );
        let noted = asset(LicenseClass::Unknown, Some("approved"), Some(true));
        assert_eq!(package_form(Some(&noted)), PackageForm::Model);
    }

    // ---- Normalization ----

    fn ratio(n: i64, d: i64) -> Ratio {
        Ratio {
            numerator: n,
            denominator: d,
        }
    }

    #[test]
    fn equal_ratios_are_a_free_uniform_scale() {
        // 2 : 1 on every axis, in different reduced forms.
        let mesh = [len(1000), len(500), len(250)];
        let declared = [len(2000), len(1000), len(500)];
        match normalize(mesh, declared) {
            Ok(Scale::Uniform(r)) => {
                for (m, d) in mesh.iter().zip(declared) {
                    assert_eq!(
                        i128::from(m.nanometers()) * i128::from(r.numerator),
                        i128::from(d.nanometers()) * i128::from(r.denominator)
                    );
                }
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(Scale::Uniform(ratio(2, 1)).log_entry(), None);
    }

    #[test]
    fn a_non_uniform_scale_of_exactly_two_percent_is_permitted_and_logged() {
        // Axis ratios 1 and 1.02: max over min is exactly 102/100.
        let mesh = [len(1_000_000), len(1_000_000), len(1_000_000)];
        let declared = [len(1_000_000), len(1_020_000), len(1_000_000)];
        let s = normalize(mesh, declared).unwrap_or_else(|e| panic!("{e}"));
        match s {
            Scale::NonUniform {
                axes,
                deviation_ppm,
            } => {
                assert_eq!(deviation_ppm, 20_000);
                assert_eq!(axes[1], ratio(1_020_000, 1_000_000));
            }
            other => panic!("{other:?}"),
        }
        let log = s.log_entry().unwrap_or_default();
        assert!(
            log.contains("non-uniform") && log.contains("2.0000%"),
            "{log}"
        );
    }

    #[test]
    fn a_non_uniform_scale_just_beyond_two_percent_is_rejected() {
        let mesh = [len(1_000_000), len(1_000_000), len(1_000_000)];
        let declared = [len(1_000_000), len(1_020_001), len(1_000_000)];
        assert_eq!(
            normalize(mesh, declared),
            Err(NormalizeError::BeyondTolerance {
                deviation_ppm: 20_001
            })
        );
    }

    #[test]
    fn a_wildly_different_aspect_is_rejected_not_downgraded() {
        let mesh = [len(1000), len(1000), len(1000)];
        let declared = [len(1000), len(2000), len(1000)];
        assert!(matches!(
            normalize(mesh, declared),
            Err(NormalizeError::BeyondTolerance { .. })
        ));
    }

    #[test]
    fn a_zero_or_negative_extent_is_refused() {
        let ok = [len(10), len(10), len(10)];
        for bad in [[len(0), len(10), len(10)], [len(10), len(-1), len(10)]] {
            assert_eq!(normalize(bad, ok), Err(NormalizeError::NotPositive));
            assert_eq!(normalize(ok, bad), Err(NormalizeError::NotPositive));
        }
    }

    #[test]
    fn extents_beyond_the_integer_range_are_an_error_not_a_panic() {
        let big = [len(i64::MAX), len(i64::MAX), len(i64::MAX - 1)];
        let r = normalize(big, big);
        assert!(r.is_ok() || r == Err(NormalizeError::Overflow), "{r:?}");
    }

    proptest! {
        /// A mesh scaled by any whole factor normalizes uniformly, and every
        /// result reproduces the declared extents exactly.
        #[test]
        fn normalization_reproduces_the_declared_extents(
            m in prop::array::uniform3(1i64..1_000_000_000),
            d in prop::array::uniform3(1i64..1_000_000_000),
            k in 1i64..1000,
        ) {
            let mesh = m.map(len);
            let scaled = m.map(|v| len(v * k));
            prop_assert!(matches!(normalize(mesh, scaled), Ok(Scale::Uniform(_))));
            if let Ok(s) = normalize(mesh, d.map(len)) {
                let axes = match s {
                    Scale::Uniform(r) => [r; 3],
                    Scale::NonUniform { axes, deviation_ppm } => {
                        prop_assert!(deviation_ppm <= 20_000);
                        axes
                    }
                };
                for i in 0..3 {
                    prop_assert_eq!(
                        i128::from(m[i]) * i128::from(axes[i].numerator),
                        i128::from(d[i]) * i128::from(axes[i].denominator)
                    );
                }
            }
        }
    }

    // ---- Normalization to one declared dimension (10.2, 10.6) ----

    #[test]
    fn an_anchored_axis_matches_its_declared_length_exactly() {
        // 1000 x 500 x 250 with the height declared as 500: a free 2:1 scale.
        let a = normalize_to_axis([len(1000), len(500), len(250)], ScaleAxis::Z, len(500)).unwrap();
        assert_eq!(a.scale, ratio(500, 250));
        assert_eq!(a.extents, [len(2000), len(1000), len(500)]);
    }

    #[test]
    fn the_other_extents_are_rounded_to_the_nearest_nanometer() {
        // 10 / 3 per unit: 7 -> 23.33, 5 -> 16.67, 3 -> 10 exactly.
        let a = normalize_to_axis([len(7), len(5), len(3)], ScaleAxis::Z, len(10)).unwrap();
        assert_eq!(a.extents, [len(23), len(17), len(10)]);
        // A half rounds away from zero: 5 * 3 / 2 = 7.5 -> 8.
        let b = normalize_to_axis([len(2), len(5), len(2)], ScaleAxis::X, len(3)).unwrap();
        assert_eq!(b.extents, [len(3), len(8), len(3)]);
    }

    #[test]
    fn each_axis_can_be_the_anchor() {
        let mesh = [len(100), len(200), len(400)];
        for (axis, i) in [(ScaleAxis::X, 0), (ScaleAxis::Y, 1), (ScaleAxis::Z, 2)] {
            let a = normalize_to_axis(mesh, axis, len(1000)).unwrap();
            assert_eq!(a.extents.get(i), Some(&len(1000)));
        }
    }

    #[test]
    fn anchoring_refuses_a_zero_or_negative_length() {
        let ok = [len(10), len(10), len(10)];
        assert_eq!(
            normalize_to_axis(ok, ScaleAxis::Z, len(0)),
            Err(NormalizeError::NotPositive)
        );
        assert_eq!(
            normalize_to_axis(ok, ScaleAxis::Z, len(-5)),
            Err(NormalizeError::NotPositive)
        );
        assert_eq!(
            normalize_to_axis([len(10), len(0), len(10)], ScaleAxis::Z, len(5)),
            Err(NormalizeError::NotPositive)
        );
    }

    #[test]
    fn anchoring_beyond_the_integer_range_is_an_error_not_a_panic() {
        let big = [len(i64::MAX), len(i64::MAX), len(1)];
        let r = normalize_to_axis(big, ScaleAxis::Z, len(i64::MAX));
        assert_eq!(r, Err(NormalizeError::Overflow));
    }

    proptest! {
        /// Whatever the mesh and the declared length, the anchored axis is
        /// exact and the scale is one factor, so the aspect is preserved to
        /// rounding.
        #[test]
        fn the_anchored_axis_is_always_exact(
            m in prop::array::uniform3(1i64..1_000_000_000_000),
            d in 1i64..1_000_000_000_000,
            axis in 0usize..3,
        ) {
            let which = [ScaleAxis::X, ScaleAxis::Y, ScaleAxis::Z][axis];
            let a = normalize_to_axis(m.map(len), which, len(d)).unwrap();
            prop_assert_eq!(a.extents[axis], len(d));
            for i in 0..3 {
                // |extent - m * d / m_axis| <= 1/2 nm.
                let exact = i128::from(m[i]) * i128::from(d);
                let got = i128::from(a.extents[i].nanometers()) * i128::from(m[axis]);
                prop_assert!((got - exact).abs() * 2 <= i128::from(m[axis]));
            }
        }
    }

    // ---- Footprint ----

    #[test]
    fn a_footprint_within_two_percent_matches() {
        let owner = dims(1_000_000, 500_000, 700_000);
        // 2% of 1,000,000 is 20,000; of 500,000 is 10,000. Height is free.
        assert_eq!(
            footprint_mismatch(&owner, &dims(1_020_000, 490_000, 1)),
            None
        );
        assert_eq!(
            footprint_mismatch(&owner, &dims(980_000, 510_000, 9_999_999)),
            None
        );
    }

    #[test]
    fn a_footprint_beyond_two_percent_names_the_axis() {
        let owner = dims(1_000_000, 500_000, 700_000);
        assert_eq!(
            footprint_mismatch(&owner, &dims(1_020_001, 500_000, 700_000)),
            Some(FootprintMismatch {
                axis: FootprintAxis::Width,
                owner: len(1_000_000),
                variant: len(1_020_001),
            })
        );
        assert_eq!(
            footprint_mismatch(&owner, &dims(1_000_000, 489_999, 700_000)),
            Some(FootprintMismatch {
                axis: FootprintAxis::Depth,
                owner: len(500_000),
                variant: len(489_999),
            })
        );
    }

    #[test]
    fn a_quarter_turned_footprint_is_not_accepted() {
        let owner = dims(48 * IN, 24 * IN, 36 * IN);
        assert!(footprint_mismatch(&owner, &dims(24 * IN, 48 * IN, 36 * IN)).is_some());
    }

    proptest! {
        #[test]
        fn a_footprint_always_matches_itself_and_the_check_is_exact(
            w in 1i64..1_000_000_000_000,
            d in 1i64..1_000_000_000_000,
            dw in -50i64..50,
        ) {
            let owner = dims(w, d, 1);
            prop_assert_eq!(footprint_mismatch(&owner, &owner), None);
            let v = dims(w + w / 50 * dw / 25, d, 1);
            let within = (i128::from(v.width.nanometers() - w)).abs() * 50 <= i128::from(w);
            prop_assert_eq!(footprint_mismatch(&owner, &v).is_none(), within);
        }
    }

    // ---- Model variant slots ----

    /// The base document's 48 x 24 in bench type owns a Model slot with an
    /// option of its own footprint and one of `option_dims`.
    fn slot_doc(option_dims: (i64, i64)) -> (Document, Uuid) {
        let mut doc = base();
        let owner_type = BOX;
        let option_type = uid(2);
        doc.element_types.insert(
            option_type,
            proxy_box(
                "Bench B",
                len(option_dims.0),
                len(option_dims.1),
                len(30 * IN),
                Authority::UserStatedExact,
            ),
        );
        let slot = uid(3);
        doc.variant_slots.insert(
            slot,
            VariantSlot {
                owner: owner_type,
                kind: VariantKind::Model,
                options: vec![owner_type, option_type],
                selected: owner_type,
            },
        );
        (doc, slot)
    }

    #[test]
    fn a_model_slot_whose_options_share_the_footprint_has_no_problem() {
        let (doc, _) = slot_doc((48 * IN, 24 * IN));
        assert_eq!(model_slot_problems(&doc), vec![]);
    }

    #[test]
    fn a_model_option_with_another_footprint_is_a_problem() {
        let (doc, slot) = slot_doc((60 * IN, 24 * IN));
        assert_eq!(
            model_slot_problems(&doc),
            vec![SlotProblem::Footprint {
                slot,
                option: opt(),
                mismatch: FootprintMismatch {
                    axis: FootprintAxis::Width,
                    owner: len(48 * IN),
                    variant: len(60 * IN),
                },
            }]
        );
    }

    #[test]
    fn an_occurrence_owner_is_measured_by_its_type() {
        let (mut doc, slot) = slot_doc((60 * IN, 24 * IN));
        let occ = put(&mut doc, 1, floor(60, 60, 0), (60, 60));
        if let Some(s) = doc.variant_slots.get_mut(&slot) {
            s.owner = occ;
        }
        assert_eq!(model_slot_problems(&doc).len(), 1);
    }

    #[test]
    fn unknown_owners_and_options_are_problems_and_other_kinds_are_ignored() {
        let (mut doc, slot) = slot_doc((48 * IN, 24 * IN));
        if let Some(s) = doc.variant_slots.get_mut(&slot) {
            s.options.push(uid(77));
        }
        assert_eq!(
            model_slot_problems(&doc),
            vec![SlotProblem::UnknownOption {
                slot,
                option: uid(77)
            }]
        );
        if let Some(s) = doc.variant_slots.get_mut(&slot) {
            s.owner = uid(88);
        }
        assert_eq!(
            model_slot_problems(&doc),
            vec![SlotProblem::UnknownOwner {
                slot,
                owner: uid(88)
            }]
        );
        if let Some(s) = doc.variant_slots.get_mut(&slot) {
            s.kind = VariantKind::Material;
        }
        assert_eq!(model_slot_problems(&doc), vec![]);
    }

    // ---- Materials and texture sets (T-509). Each test names its T-501
    // counterpart above. ----

    fn hash_of(c: char) -> ContentHash {
        ContentHash::parse(&format!("sha256:{}", c.to_string().repeat(64)))
            .unwrap_or_else(|| unreachable!())
    }

    fn map(c: char, w: u32, h: u32, color_space: ColorSpace) -> TextureMap {
        TextureMap {
            content_hash: hash_of(c),
            width_px: w,
            height_px: h,
            color_space,
        }
    }

    /// A texture set of base color (sRGB) and normal (linear) maps, 1024 x
    /// 512, with a correct content hash.
    fn texture_set() -> Asset {
        let maps: BTreeMap<MapKind, TextureMap> = [
            (MapKind::BaseColor, map('c', 1024, 512, ColorSpace::Srgb)),
            (MapKind::Normal, map('d', 1024, 512, ColorSpace::Linear)),
        ]
        .into();
        let mut a = asset(LicenseClass::PublicDomainCc0, None, Some(true));
        a.content_hash = texture_set_hash(&maps);
        a.kind = AssetKind::TextureSet;
        a.maps = maps;
        a
    }

    fn with_maps(f: impl FnOnce(&mut BTreeMap<MapKind, TextureMap>)) -> Asset {
        let mut a = texture_set();
        f(&mut a.maps);
        a.content_hash = texture_set_hash(&a.maps);
        a
    }

    fn material(fidelity: Fidelity, asset: Option<Uuid>) -> Material {
        Material {
            name: "Oak".into(),
            asset,
            tile_size: Some(TileSize::square(len(24 * IN), Authority::ManufacturerSpec)),
            fidelity,
            proxy: Default::default(),
            properties: Default::default(),
        }
    }

    fn tex_id() -> Uuid {
        uid(60)
    }

    fn mat_id() -> Uuid {
        uid(61)
    }

    /// The base document with a texture set and one material that names it.
    fn tex_doc(material: Material, set: Asset) -> Document {
        let mut doc = base();
        doc.assets.insert(tex_id(), set);
        doc.materials.insert(mat_id(), material);
        doc
    }

    // Counterpart: the_four_fidelity_tiers_round_trip_by_name,
    // declared_dimensions_carry_their_authority_and_the_type_its_source.

    #[test]
    fn a_material_carries_fidelity_and_a_missing_one_reads_as_proxy() {
        let m = material(Fidelity::Library, Some(tex_id()));
        let json = serde_json::to_string(&m).unwrap_or_default();
        assert!(json.contains(r#""fidelity":"library""#), "{json}");
        assert_eq!(serde_json::from_str::<Material>(&json).ok(), Some(m));
        // Proxy is the stored default: a material without textures is written
        // as it was before T-509.
        let proxy = material(Fidelity::Proxy, None);
        let json = serde_json::to_string(&proxy).unwrap_or_default();
        assert!(!json.contains("fidelity"), "{json}");
        let old = r#"{"name":"Oak","asset":null,"tile_size":null,"properties":{}}"#;
        let read: Material = serde_json::from_str(old).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.fidelity, Fidelity::Proxy);
    }

    #[test]
    fn a_tile_size_is_a_width_and_height_with_an_authority() {
        let t = TileSize {
            width: len(48 * IN),
            height: len(8 * IN),
            authority: Authority::ManufacturerSpec,
        };
        let json = serde_json::to_string(&t).unwrap_or_default();
        assert_eq!(
            json,
            format!(
                r#"{{"width":{},"height":{},"authority":"manufacturer_spec"}}"#,
                48 * IN,
                8 * IN
            )
        );
        assert_eq!(serde_json::from_str::<TileSize>(&json).ok(), Some(t));
        let extra = r#"{"width":1,"height":1,"authority":"proposed_default","x":1}"#;
        assert!(serde_json::from_str::<TileSize>(extra).is_err());
    }

    #[test]
    fn the_old_one_length_tile_size_reads_as_a_square_with_the_authority_of_its_source() {
        for (source, authority) in [
            ("user_stated", Authority::UserStatedExact),
            // A library-published size ranks as measured (D-11, 10.2).
            ("measured", Authority::MeasuredWithTolerance),
            ("imported", Authority::MeasuredWithTolerance),
            ("proposed", Authority::ProposedDefault),
            ("derived", Authority::MeshDerived),
        ] {
            let old = format!(r#"{{"value":{},"source":"{source}"}}"#, 12 * IN);
            let t: TileSize = serde_json::from_str(&old).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(t, TileSize::square(len(12 * IN), authority), "{source}");
        }
    }

    #[test]
    fn a_texture_set_is_an_asset_kind_and_a_model_is_the_default() {
        let model: Asset = serde_json::from_str(&format!(
            r#"{{"content_hash":"sha256:{}","source_url":null,"license":"x","fidelity":"proxy","converter_log":[]}}"#,
            "a".repeat(64)
        ))
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(model.kind, AssetKind::Model);
        assert!(model.maps.is_empty());
        let json = serde_json::to_string(&model).unwrap_or_default();
        assert!(!json.contains("kind") && !json.contains("maps"), "{json}");
        let set = texture_set();
        let json = serde_json::to_string(&set).unwrap_or_default();
        assert!(json.contains(r#""kind":"texture_set""#), "{json}");
        assert!(json.contains(r#""color_space":"srgb""#), "{json}");
        assert_eq!(serde_json::from_str::<Asset>(&json).ok(), Some(set));
    }

    #[test]
    fn the_hash_of_a_texture_set_is_the_sha256_of_its_map_kinds_and_hashes() {
        // printf 'base_color:sha256:<64 c>\nnormal:sha256:<64 d>\n' | sha256sum
        assert_eq!(
            texture_set().content_hash.as_str(),
            "sha256:3057a948d936acb5fd882e1aaba0ca6ef6412a323d1d241a75823ddc8d8caf92"
        );
        let changed = with_maps(|m| {
            m.insert(MapKind::Normal, map('e', 1024, 512, ColorSpace::Linear));
        });
        assert_ne!(changed.content_hash, texture_set().content_hash);
    }

    // Counterpart: unknown_is_blocked_without_a_note and the three after it.

    #[test]
    fn an_unknown_texture_set_is_blocked_unless_the_user_recorded_a_note() {
        let mut set = texture_set();
        set.license_class = LicenseClass::Unknown;
        assert_eq!(check_license(&set), Err(LicenseBlocked));
        set.license_override_note = Some("bought from the supplier".into());
        assert_eq!(check_license(&set), Ok(()));
    }

    // Counterpart: a_permitted_model_exports_as_its_model and the five after.

    #[test]
    fn a_permitted_texture_set_exports_as_its_files() {
        let m = material(Fidelity::Library, Some(tex_id()));
        assert_eq!(
            material_package_form(&m, Some(&texture_set())),
            PackageForm::Model
        );
    }

    #[test]
    fn a_material_without_an_asset_exports_its_proxy_values_with_no_reason() {
        let m = material(Fidelity::Proxy, None);
        assert_eq!(material_package_form(&m, None), PackageForm::Proxy(None));
    }

    #[test]
    fn a_texture_set_that_may_not_be_packaged_falls_back_to_the_proxy_values() {
        let m = material(Fidelity::Library, Some(tex_id()));
        let mut set = texture_set();
        set.may_package = Some(false);
        assert_eq!(
            material_package_form(&m, Some(&set)),
            PackageForm::Proxy(Some(Reason::PackagingNotPermitted))
        );
        set.may_package = None;
        assert_eq!(
            material_package_form(&m, Some(&set)),
            PackageForm::Proxy(Some(Reason::PackagingUnknown))
        );
    }

    #[test]
    fn a_restricted_or_blocked_texture_set_falls_back_even_when_marked_permitted() {
        let m = material(Fidelity::Library, Some(tex_id()));
        let mut set = texture_set();
        set.license_class = LicenseClass::Restricted;
        assert_eq!(
            material_package_form(&m, Some(&set)),
            PackageForm::Proxy(Some(Reason::LicenseRestricted))
        );
        set.license_class = LicenseClass::Unknown;
        assert_eq!(
            material_package_form(&m, Some(&set)),
            PackageForm::Proxy(Some(Reason::LicenseUnknown))
        );
        set.license_override_note = Some("approved".into());
        assert_eq!(material_package_form(&m, Some(&set)), PackageForm::Model);
    }

    #[test]
    fn a_material_downgraded_to_proxy_exports_its_proxy_values_whatever_its_asset() {
        let m = material(Fidelity::Proxy, Some(tex_id()));
        assert_eq!(
            material_package_form(&m, Some(&texture_set())),
            PackageForm::Proxy(None)
        );
    }

    // Counterpart: equal_ratios_are_a_free_uniform_scale and the normalization
    // tests after it.

    fn tile(w: i64, h: i64) -> TileSize {
        TileSize {
            width: len(w),
            height: len(h),
            authority: Authority::ManufacturerSpec,
        }
    }

    const MEAN: [u8; 3] = [120, 80, 40];

    #[test]
    fn equal_aspects_are_a_free_uniform_scale() {
        // 1024 x 512 over a 4 ft x 2 ft tile, and a square over a square.
        for (px, t) in [
            ([1024, 512], tile(48 * IN, 24 * IN)),
            ([512, 512], tile(IN, IN)),
            ([1024, 128], tile(48 * IN, 6 * IN)),
        ] {
            let d = decide_texture(px, &t, Some(MEAN));
            assert_eq!(
                d,
                TextureDecision::Normalized(TextureScale::Exact),
                "{px:?}"
            );
        }
        assert_eq!(TextureScale::Exact.log_entry([1, 1], &tile(IN, IN)), None);
    }

    #[test]
    fn an_aspect_difference_of_exactly_two_percent_is_permitted_and_logged() {
        // Pixels 1_020_000 x 1_000_000 over a square tile: 1.02 over 1.
        let px = [1_020_000, 1_000_000];
        let t = tile(IN, IN);
        let d = decide_texture(px, &t, Some(MEAN));
        let scale = TextureScale::Logged {
            deviation_ppm: 20_000,
        };
        assert_eq!(d, TextureDecision::Normalized(scale));
        let log = scale.log_entry(px, &t).unwrap_or_default();
        assert!(
            log.contains("aspect") && log.contains("2.0000%") && log.contains("1020000 x 1000000"),
            "{log}"
        );
        // Either axis may be the larger.
        let d = decide_texture([1_000_000, 1_020_000], &t, None);
        assert_eq!(d, TextureDecision::Normalized(scale));
    }

    #[test]
    fn an_aspect_difference_just_beyond_two_percent_downgrades_with_a_base_color_map() {
        let d = decide_texture([1_020_001, 1_000_000], &tile(IN, IN), Some(MEAN));
        assert_eq!(
            d,
            TextureDecision::Downgraded {
                base_color: MEAN,
                deviation_ppm: 20_001
            }
        );
    }

    #[test]
    fn an_aspect_difference_beyond_two_percent_is_rejected_without_a_base_color_map() {
        let d = decide_texture([1_020_001, 1_000_000], &tile(IN, IN), None);
        assert_eq!(
            d,
            TextureDecision::Rejected(TextureError::BeyondTolerance {
                deviation_ppm: 20_001
            })
        );
    }

    #[test]
    fn a_wildly_different_aspect_is_not_normalized() {
        // A square texture on a 2:1 tile.
        let d = decide_texture([512, 512], &tile(2 * IN, IN), Some(MEAN));
        assert!(matches!(d, TextureDecision::Downgraded { .. }), "{d:?}");
    }

    #[test]
    fn a_zero_or_negative_size_is_rejected_even_with_a_base_color_map() {
        let ok = tile(IN, IN);
        for (px, t) in [
            ([0, 512], ok),
            ([512, 0], ok),
            ([512, 512], tile(0, IN)),
            ([512, 512], tile(IN, -1)),
        ] {
            assert_eq!(
                decide_texture(px, &t, Some(MEAN)),
                TextureDecision::Rejected(TextureError::NotPositive),
                "{px:?} {t:?}"
            );
        }
    }

    #[test]
    fn sizes_at_the_integer_limits_are_an_answer_not_a_panic() {
        let t = tile(i64::MAX, i64::MAX - 1);
        let d = decide_texture([u32::MAX, u32::MAX], &t, Some(MEAN));
        assert!(
            matches!(
                d,
                TextureDecision::Normalized(_)
                    | TextureDecision::Downgraded { .. }
                    | TextureDecision::Rejected(_)
            ),
            "{d:?}"
        );
    }

    proptest! {
        /// A texture whose pixels are a whole multiple of any rational tile
        /// aspect is always an exact fit, and every decision agrees with an
        /// exact cross-multiplied oracle for the 2% rule.
        #[test]
        fn the_decision_matches_an_exact_oracle(
            pw in 1u32..100_000,
            ph in 1u32..100_000,
            tw in 1i64..1_000_000_000_000,
            th in 1i64..1_000_000_000_000,
        ) {
            let t = tile(tw, th);
            let d = decide_texture([pw, ph], &t, Some(MEAN));
            let a = i128::from(pw) * i128::from(th);
            let b = i128::from(ph) * i128::from(tw);
            let (lo, hi) = (a.min(b), a.max(b));
            let within = (hi - lo) * 100 <= lo * 2;
            match d {
                TextureDecision::Normalized(TextureScale::Exact) => prop_assert_eq!(a, b),
                TextureDecision::Normalized(TextureScale::Logged { deviation_ppm }) => {
                    prop_assert!(within && a != b);
                    prop_assert_eq!(i128::from(deviation_ppm), (hi - lo) * 1_000_000 / lo);
                }
                TextureDecision::Downgraded { base_color, .. } => {
                    prop_assert!(!within);
                    prop_assert_eq!(base_color, MEAN);
                }
                TextureDecision::Rejected(e) => prop_assert!(false, "{:?}", e),
            }
        }

        /// A tile whose sides are the pixel counts times one length has the
        /// texture's aspect exactly.
        #[test]
        fn a_tile_in_proportion_to_the_pixels_is_an_exact_fit(
            pw in 1u32..100_000,
            ph in 1u32..100_000,
            unit in 1i64..1_000_000,
        ) {
            let t = tile(i64::from(pw) * unit, i64::from(ph) * unit);
            prop_assert_eq!(
                decide_texture([pw, ph], &t, None),
                TextureDecision::Normalized(TextureScale::Exact)
            );
        }
    }

    // Counterpart: the Scene Package validator rejecting a bad Model variant
    // (a_model_option_with_another_footprint_is_a_problem).

    #[test]
    fn a_consistent_texture_set_has_no_problems() {
        assert_eq!(texture_set_problems(&texture_set()), vec![]);
        // Optional height, linear.
        let with_height = with_maps(|m| {
            m.insert(MapKind::Height, map('f', 1024, 512, ColorSpace::Linear));
            m.insert(MapKind::Roughness, map('a', 1024, 512, ColorSpace::Linear));
            m.insert(MapKind::Metallic, map('b', 1024, 512, ColorSpace::Linear));
            m.insert(
                MapKind::AmbientOcclusion,
                map('9', 1024, 512, ColorSpace::Linear),
            );
        });
        assert_eq!(texture_set_problems(&with_height), vec![]);
    }

    #[test]
    fn maps_of_different_pixel_sizes_are_a_problem_naming_the_map() {
        let a = with_maps(|m| {
            m.insert(MapKind::Normal, map('d', 512, 512, ColorSpace::Linear));
        });
        assert_eq!(
            texture_set_problems(&a),
            vec![TextureProblem::PixelSize {
                kind: MapKind::Normal,
                expected: [1024, 512],
                found: [512, 512],
            }]
        );
    }

    #[test]
    fn a_map_in_the_wrong_color_space_for_its_kind_is_a_problem() {
        let a = with_maps(|m| {
            m.insert(MapKind::BaseColor, map('c', 1024, 512, ColorSpace::Linear));
            m.insert(MapKind::Normal, map('d', 1024, 512, ColorSpace::Srgb));
            m.insert(MapKind::Roughness, map('a', 1024, 512, ColorSpace::Srgb));
        });
        assert_eq!(
            texture_set_problems(&a),
            vec![
                TextureProblem::ColorSpace {
                    kind: MapKind::BaseColor,
                    found: ColorSpace::Linear
                },
                TextureProblem::ColorSpace {
                    kind: MapKind::Normal,
                    found: ColorSpace::Srgb
                },
                TextureProblem::ColorSpace {
                    kind: MapKind::Roughness,
                    found: ColorSpace::Srgb
                },
            ]
        );
    }

    #[test]
    fn a_texture_set_needs_a_base_color_map_and_non_empty_maps() {
        let no_base = with_maps(|m| {
            m.remove(&MapKind::BaseColor);
        });
        assert_eq!(
            texture_set_problems(&no_base),
            vec![TextureProblem::NoBaseColor]
        );
        let empty = with_maps(|m| m.clear());
        assert_eq!(
            texture_set_problems(&empty),
            vec![TextureProblem::NoBaseColor]
        );
        let zero = with_maps(|m| {
            m.insert(MapKind::Normal, map('d', 0, 512, ColorSpace::Linear));
        });
        assert!(texture_set_problems(&zero).contains(&TextureProblem::EmptyMap(MapKind::Normal)));
    }

    #[test]
    fn a_texture_set_whose_hash_is_not_the_hash_of_its_maps_is_a_problem() {
        let mut a = texture_set();
        a.content_hash = hash_of('0');
        assert_eq!(texture_set_problems(&a), vec![TextureProblem::Hash]);
    }

    #[test]
    fn a_model_with_maps_or_a_set_called_a_model_is_the_wrong_kind() {
        let mut model = texture_set();
        model.kind = AssetKind::Model;
        assert_eq!(
            texture_set_problems(&model),
            vec![TextureProblem::WrongKind]
        );
    }

    #[test]
    fn a_material_that_names_a_consistent_texture_set_has_no_problems() {
        let doc = tex_doc(material(Fidelity::Library, Some(tex_id())), texture_set());
        assert_eq!(material_problems(&doc), vec![]);
    }

    #[test]
    fn a_material_naming_a_missing_asset_or_a_model_is_a_problem() {
        let doc = tex_doc(material(Fidelity::Library, Some(uid(99))), texture_set());
        assert_eq!(
            material_problems(&doc),
            vec![MaterialProblem::UnknownAsset {
                material: mat_id(),
                asset: uid(99)
            }]
        );
        let mut model = texture_set();
        model.kind = AssetKind::Model;
        model.maps.clear();
        let doc = tex_doc(material(Fidelity::Library, Some(tex_id())), model);
        assert_eq!(
            material_problems(&doc),
            vec![MaterialProblem::NotATextureSet {
                material: mat_id(),
                asset: tex_id()
            }]
        );
    }

    #[test]
    fn a_material_fidelity_must_match_its_asset_unless_it_was_downgraded_to_proxy() {
        // The asset is Library; Exact claims more than it has.
        let doc = tex_doc(material(Fidelity::Exact, Some(tex_id())), texture_set());
        assert_eq!(
            material_problems(&doc),
            vec![MaterialProblem::Fidelity {
                material: mat_id(),
                material_fidelity: Fidelity::Exact
            }]
        );
        // A downgrade keeps its asset on record.
        let doc = tex_doc(material(Fidelity::Proxy, Some(tex_id())), texture_set());
        assert_eq!(material_problems(&doc), vec![]);
        // A textured fidelity needs a texture set.
        let doc = tex_doc(material(Fidelity::Generated, None), texture_set());
        assert_eq!(
            material_problems(&doc),
            vec![MaterialProblem::Fidelity {
                material: mat_id(),
                material_fidelity: Fidelity::Generated
            }]
        );
    }

    #[test]
    fn a_tile_size_that_is_not_positive_is_a_problem() {
        let mut m = material(Fidelity::Library, Some(tex_id()));
        m.tile_size = Some(tile(0, IN));
        let doc = tex_doc(m, texture_set());
        assert_eq!(
            material_problems(&doc),
            vec![MaterialProblem::TileSizeNotPositive { material: mat_id() }]
        );
    }
}
