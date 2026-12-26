//! What a model material does besides reflecting light (spec 10.3; T-630):
//! it may give off light, and it may be cut out or see-through, as glTF's
//! `emissiveFactor` with `KHR_materials_emissive_strength` and `alphaMode`
//! have it.

use super::{MODEL_UNIT, factor, number};
use crate::mesh_import::MeshError;

/// The greatest emissive strength: a thousand times the plain factor.
pub const MAX_EMISSIVE_STRENGTH: i64 = 1000 * MODEL_UNIT;

/// The light a material gives off. Millionths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelEmission {
    /// Linear color factor, over the emissive map where there is one.
    pub color: [u32; 3],
    /// How many times the color is given off.
    pub strength: u32,
}

/// How a material's alpha is read. Opacity is the factor on the base color
/// map's alpha; it and the cutoff are millionths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ModelAlpha {
    #[default]
    Opaque,
    /// Nothing is drawn where the alpha is below the cutoff.
    Mask { opacity: u32, cutoff: u32 },
    /// What is behind shows through.
    Blend { opacity: u32 },
}

/// The values of an `e R G B STRENGTH` line; None when it gives no light.
pub(super) fn emission_line(
    rest: &[&str],
    line: usize,
) -> Result<Option<ModelEmission>, MeshError> {
    let [r, g, b, strength] = rest else {
        return Err(MeshError::BadLine { line });
    };
    let color = [factor(r, line)?, factor(g, line)?, factor(b, line)?];
    let strength = number(strength, line)?;
    let strength = u32::try_from(strength)
        .ok()
        .filter(|_| strength <= MAX_EMISSIVE_STRENGTH)
        .ok_or(MeshError::OutOfRange { line })?;
    Ok((color != [0; 3] && strength > 0).then_some(ModelEmission { color, strength }))
}

/// The values of an `a mask OPACITY CUTOFF` or `a blend OPACITY` line.
pub(super) fn alpha_line(rest: &[&str], line: usize) -> Result<ModelAlpha, MeshError> {
    match rest {
        ["mask", opacity, cutoff] => Ok(ModelAlpha::Mask {
            opacity: factor(opacity, line)?,
            cutoff: factor(cutoff, line)?,
        }),
        ["blend", opacity] => Ok(ModelAlpha::Blend {
            opacity: factor(opacity, line)?,
        }),
        _ => Err(MeshError::BadLine { line }),
    }
}
