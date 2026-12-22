//! SetMaterial (spec 10.2; T-571, DEC-68): changes a material's tile size or
//! category. The category is the material property [`CATEGORY`]; a material
//! without it is uncategorized.
//!
//! A tile size on a textured material follows the 10.2 aspect rule: a pixel
//! aspect up to 2% off the tile is permitted and logged, beyond that the
//! command is refused.

use serde::{Deserialize, Serialize};

use crate::asset::{TextureDecision, TextureScale, decide_texture};
use crate::command::CommandError;
use crate::document::{
    Asset, AssetKind, Document, Fidelity, MapKind, Material, Properties, PropertyValue, TileSize,
};
use crate::identity::Uuid;

/// The material property that holds its category.
pub const CATEGORY: &str = "category";

/// Sets a material's tile size, its category or both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetMaterial {
    pub material: Uuid,
    /// The new size of one texture repeat; absent leaves it as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_size: Option<TileSize>,
    /// The new category; blank removes it, absent leaves it as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

/// The category of `material`, if it has one.
pub fn material_category(material: &Material) -> Option<&str> {
    match material.properties.get(CATEGORY) {
        Some(PropertyValue::String(c)) => Some(c),
        _ => None,
    }
}

/// Stores `category` trimmed, or removes it when blank.
pub(crate) fn set_category(properties: &mut Properties, category: &str) {
    let category = category.trim();
    if category.is_empty() {
        properties.remove(CATEGORY);
    } else {
        properties.insert(
            CATEGORY.to_string(),
            PropertyValue::String(category.to_string()),
        );
    }
}

fn invalid(text: impl Into<String>) -> CommandError {
    CommandError::InvalidArguments(text.into())
}

pub(crate) fn set_material(doc: &mut Document, args: &SetMaterial) -> Result<(), CommandError> {
    if args.tile_size.is_none() && args.category.is_none() {
        return Err(invalid("give a tile size, a category or both"));
    }
    let material = doc
        .materials
        .get_mut(&args.material)
        .ok_or(CommandError::UnknownEntity(args.material))?;
    if let Some(tile) = args.tile_size {
        if tile.width.nanometers() <= 0 || tile.height.nanometers() <= 0 {
            return Err(invalid("the tile size must be longer than zero"));
        }
        if material.fidelity != Fidelity::Proxy
            && let Some(asset) = material.asset.and_then(|id| doc.assets.get_mut(&id))
        {
            fit(asset, &tile)?;
        }
        material.tile_size = Some(tile);
    }
    if let Some(category) = &args.category {
        set_category(&mut material.properties, category);
    }
    Ok(())
}

/// The 10.2 aspect rule for the texture set `asset` on `tile`.
fn fit(asset: &mut Asset, tile: &TileSize) -> Result<(), CommandError> {
    let map = asset
        .maps
        .get(&MapKind::BaseColor)
        .filter(|_| asset.kind == AssetKind::TextureSet);
    let Some(pixels) = map.map(|m| [m.width_px, m.height_px]) else {
        return Ok(());
    };
    match decide_texture(pixels, tile, None) {
        TextureDecision::Normalized(TextureScale::Exact) => Ok(()),
        TextureDecision::Normalized(scale) => {
            if let Some(line) = scale.log_entry(pixels, tile) {
                asset.converter_log.push(line);
            }
            Ok(())
        }
        TextureDecision::Downgraded { .. } | TextureDecision::Rejected(_) => Err(invalid(format!(
            "the texture's aspect ({} by {} pixels) differs from that tile size by more than 2% (10.2)",
            pixels[0], pixels[1]
        ))),
    }
}

#[cfg(test)]
mod tests;
