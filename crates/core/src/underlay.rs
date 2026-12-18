//! Underlay commands and calibration arithmetic (6.6, T-205, Q-83, DEC-14).
//!
//! An underlay is display-only: these commands write the `assets` and
//! `underlays` collections and nothing else, so no geometry can change.
//!
//! The scale maps a pixel segment to a real length as
//! `distance x |segment| / |calibration segment|`, a ratio of two square
//! roots. It is computed exactly in integers and rounded half to even to the
//! nanometer (5.1), with 256-bit intermediates.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{
    Asset, AssetProvenance, CalibrationCheck, ContentHash, Direction, Document, Fidelity,
    KnownDistance, LicenseClass, Millidegrees, PixelPoint, Point, Underlay,
};
use crate::identity::Uuid;
use crate::length::Length;

/// The largest pixel coordinate an underlay point may have (Q-83 (4)(i)).
pub const PIXEL_MAX: i64 = 65_535;

/// The license recorded for an underlay image (DEC-14).
pub const UNDERLAY_LICENSE: &str = "client-provided";

/// Creates an underlay and the Asset of its image (DEC-14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateUnderlay {
    pub name: String,
    pub storey: Uuid,
    /// SHA-256 of the image file the app copied into the project.
    pub image: ContentHash,
    /// Sets the scale.
    pub calibration: KnownDistance,
    /// Where `calibration.pixel_a` lies in the world.
    pub origin: Point,
    /// The world direction of `calibration.pixel_a` to `pixel_b`.
    pub heading: Direction,
    /// A second known distance; its residual is derived and stored.
    #[serde(default)]
    pub check: Option<KnownDistance>,
}

/// Replaces an underlay's calibration and placement (DEC-14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetUnderlayCalibration {
    pub underlay: Uuid,
    pub calibration: KnownDistance,
    pub origin: Point,
    pub heading: Direction,
    #[serde(default)]
    pub check: Option<KnownDistance>,
}

/// Why a calibration cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalibrationError {
    /// A pixel coordinate outside 0..=PIXEL_MAX.
    PixelOutOfRange(PixelPoint),
    /// The two points of a known distance are the same pixel.
    SamePoint(PixelPoint),
    /// A known distance that is not positive.
    NotPositive(Length),
    /// The scaled length or the residual does not fit a Length.
    OutOfRange,
}

impl std::fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalibrationError::PixelOutOfRange(p) => {
                write!(f, "pixel ({}, {}) is outside 0 to {PIXEL_MAX}", p.x, p.y)
            }
            CalibrationError::SamePoint(p) => {
                write!(
                    f,
                    "both points of a known distance are pixel ({}, {})",
                    p.x, p.y
                )
            }
            CalibrationError::NotPositive(l) => write!(
                f,
                "a known distance must be positive, not {}",
                crate::units::format_length(*l)
            ),
            CalibrationError::OutOfRange => write!(f, "the scaled length is out of range"),
        }
    }
}

impl From<CalibrationError> for CommandError {
    fn from(e: CalibrationError) -> Self {
        CommandError::InvalidArguments(e.to_string())
    }
}

/// The stored heading of an axis direction (Q-5: 0 = +X, counterclockwise).
pub fn heading_of(direction: Direction) -> Millidegrees {
    Millidegrees::of_direction(direction)
}

/// The axis direction of a stored heading, if it is a quarter turn.
pub fn direction_of(heading: Millidegrees) -> Option<Direction> {
    match heading.value() {
        0 => Some(Direction::PosX),
        90_000 => Some(Direction::PosY),
        180_000 => Some(Direction::NegX),
        270_000 => Some(Direction::NegY),
        _ => None,
    }
}

fn pixel(p: PixelPoint) -> Result<PixelPoint, CalibrationError> {
    if (0..=PIXEL_MAX).contains(&p.x) && (0..=PIXEL_MAX).contains(&p.y) {
        Ok(p)
    } else {
        Err(CalibrationError::PixelOutOfRange(p))
    }
}

/// The squared pixel length of a segment, both ends checked.
fn squared(a: PixelPoint, b: PixelPoint) -> Result<u128, CalibrationError> {
    let (a, b) = (pixel(a)?, pixel(b)?);
    let dx = u128::from((a.x - b.x).unsigned_abs());
    let dy = u128::from((a.y - b.y).unsigned_abs());
    Ok(dx * dx + dy * dy)
}

/// Checks one known distance: both pixels in range, distinct, and a
/// positive distance.
pub fn check_known(k: &KnownDistance) -> Result<(), CalibrationError> {
    if squared(k.pixel_a, k.pixel_b)? == 0 {
        return Err(CalibrationError::SamePoint(k.pixel_a));
    }
    if k.distance.value.nanometers() <= 0 {
        return Err(CalibrationError::NotPositive(k.distance.value));
    }
    Ok(())
}

/// A 256-bit unsigned integer, high half first so the derived order is
/// numeric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wide {
    hi: u128,
    lo: u128,
}

const HALF: u32 = 64;
const LOW: u128 = u64::MAX as u128;

/// The full product of two u128 values.
fn mul_wide(a: u128, b: u128) -> Wide {
    let (a0, a1) = (a & LOW, a >> HALF);
    let (b0, b1) = (b & LOW, b >> HALF);
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> HALF) + (p01 & LOW) + (p10 & LOW);
    Wide {
        hi: p11 + (p01 >> HALF) + (p10 >> HALF) + (mid >> HALF),
        lo: (p00 & LOW) | ((mid & LOW) << HALF),
    }
}

/// `w x k`, or None if it does not fit 256 bits.
fn mul_small(w: Wide, k: u128) -> Option<Wide> {
    let low = mul_wide(w.lo, k);
    let hi = w.hi.checked_mul(k)?.checked_add(low.hi)?;
    Some(Wide { hi, lo: low.lo })
}

/// The real length of the pixel segment `a` to `b` under `calibration`:
/// round half to even of `distance x sqrt(|ab|^2 / |calibration|^2)`.
pub fn scaled_length(
    calibration: &KnownDistance,
    a: PixelPoint,
    b: PixelPoint,
) -> Result<Length, CalibrationError> {
    check_known(calibration)?;
    let k2 = squared(calibration.pixel_a, calibration.pixel_b)?;
    let c2 = squared(a, b)?;
    let d = u128::from(calibration.distance.value.nanometers().unsigned_abs());
    // N = d^2 c2; the result r is the integer nearest sqrt(N / k2).
    let n = mul_wide(d * d, c2);
    let fits = |f: u128| mul_small(mul_wide(f, f), k2).is_some_and(|v| v <= n);
    // r < 2^63 x 2^17, so the floor lies below 2^81.
    let (mut lo, mut hi) = (0_u128, 1_u128 << 81);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let floor = lo;
    let odd = 2 * floor + 1;
    let four_n = mul_small(n, 4).ok_or(CalibrationError::OutOfRange)?;
    let half = mul_small(mul_wide(odd, odd), k2).ok_or(CalibrationError::OutOfRange)?;
    let r = match four_n.cmp(&half) {
        std::cmp::Ordering::Greater => floor + 1,
        std::cmp::Ordering::Less => floor,
        std::cmp::Ordering::Equal if floor % 2 == 0 => floor,
        std::cmp::Ordering::Equal => floor + 1,
    };
    i64::try_from(r)
        .map(Length::from_nanometers)
        .map_err(|_| CalibrationError::OutOfRange)
}

/// The check's distance minus what the calibration reads for it: positive
/// when the image reads short (Q-83 (4)(i)).
pub fn residual(
    calibration: &KnownDistance,
    check: &KnownDistance,
) -> Result<Length, CalibrationError> {
    check_known(check)?;
    let scaled = scaled_length(calibration, check.pixel_a, check.pixel_b)?;
    check
        .distance
        .value
        .checked_sub(scaled)
        .map_err(|_| CalibrationError::OutOfRange)
}

fn derive_check(
    calibration: &KnownDistance,
    check: &Option<KnownDistance>,
) -> Result<Option<CalibrationCheck>, CalibrationError> {
    check_known(calibration)?;
    check
        .as_ref()
        .map(|known| {
            Ok(CalibrationCheck {
                known: known.clone(),
                residual: residual(calibration, known)?,
            })
        })
        .transpose()
}

/// Inserts the image Asset as `asset` and the underlay as `id`.
pub fn create_underlay(
    doc: &mut Document,
    args: &CreateUnderlay,
    asset: Uuid,
    id: Uuid,
) -> Result<(), CommandError> {
    if !doc.storeys.contains_key(&args.storey) {
        return Err(CommandError::UnknownEntity(args.storey));
    }
    for new in [asset, id] {
        if doc.assets.contains_key(&new) || doc.underlays.contains_key(&new) {
            return Err(CommandError::IdCollision(new));
        }
    }
    let check = derive_check(&args.calibration, &args.check)?;
    doc.assets.insert(
        asset,
        Asset {
            content_hash: args.image.clone(),
            source_url: None,
            license: UNDERLAY_LICENSE.into(),
            fidelity: Fidelity::Proxy,
            converter_log: Vec::new(),
            license_class: LicenseClass::Unknown,
            license_override_note: None,
            may_package: None,
            provenance: AssetProvenance::default(),
            kind: Default::default(),
            maps: Default::default(),
        },
    );
    doc.underlays.insert(
        id,
        Underlay {
            name: args.name.clone(),
            storey: args.storey,
            image: asset,
            calibration: args.calibration.clone(),
            origin: args.origin,
            heading: heading_of(args.heading),
            check,
        },
    );
    Ok(())
}

/// Replaces the calibration, placement and check of an underlay.
pub fn set_underlay_calibration(
    doc: &mut Document,
    args: &SetUnderlayCalibration,
) -> Result<(), CommandError> {
    let check = derive_check(&args.calibration, &args.check)?;
    let u = doc
        .underlays
        .get_mut(&args.underlay)
        .ok_or(CommandError::UnknownEntity(args.underlay))?;
    u.calibration = args.calibration.clone();
    u.origin = args.origin;
    u.heading = heading_of(args.heading);
    u.check = check;
    Ok(())
}

#[cfg(test)]
mod tests;
