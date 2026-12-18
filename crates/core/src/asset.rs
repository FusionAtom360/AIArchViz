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

mod texture;

pub use texture::*;

#[cfg(test)]
mod tests;
