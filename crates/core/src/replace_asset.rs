//! ReplaceAsset (T-620; spec 10.2 to 10.4; DEC-451): the file an imported
//! model or texture set came from has changed. The converter stored the new
//! one, and this puts it in the old one's place under the same asset id, so
//! every type, item and surface that used it shows it. It reads no file.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::asset::{model_slot_problems, texture_set_problems};
use crate::command::CommandError;
use crate::document::{Asset, AssetKind, DeclaredDimensions, Document, Fidelity};
use crate::identity::Uuid;

/// Replaces the content of an asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceAsset {
    pub asset: Uuid,
    /// The asset as converted again, with the license and provenance of the
    /// old one. It has the same kind.
    pub replacement: Asset,
    /// A model larger than its box, which the user chose to grow: the new
    /// boxes, by element type. Only types that use the asset.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub grown: BTreeMap<Uuid, DeclaredDimensions>,
    /// A texture set: the mean of the new base color map, the Proxy color of
    /// the materials that use it (10.2), sRGB. Null for a model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_color: Option<[u8; 3]>,
}

fn invalid(text: impl Into<String>) -> CommandError {
    CommandError::InvalidArguments(text.into())
}

pub(crate) fn replace_asset(doc: &mut Document, args: &ReplaceAsset) -> Result<(), CommandError> {
    let old = doc
        .assets
        .get(&args.asset)
        .ok_or(CommandError::UnknownEntity(args.asset))?;
    let new = &args.replacement;
    if new.kind != old.kind {
        return Err(invalid("a model replaces a model, a texture set a set"));
    }
    if new.fidelity == Fidelity::Proxy {
        return Err(invalid("an asset cannot have the fidelity Proxy"));
    }
    if new.content_hash == old.content_hash {
        return Err(invalid("the file has not changed"));
    }
    match new.kind {
        AssetKind::Model => replace_model(doc, args)?,
        AssetKind::TextureSet => replace_textures(doc, args)?,
        AssetKind::LightProfile => {
            return Err(invalid("a light profile is imported again, not reloaded"));
        }
    }
    doc.assets.insert(args.asset, new.clone());
    Ok(())
}

fn replace_model(doc: &mut Document, args: &ReplaceAsset) -> Result<(), CommandError> {
    if !args.replacement.maps.is_empty() || args.base_color.is_some() {
        return Err(invalid("a model has no maps and no base color"));
    }
    if doc
        .element_types
        .values()
        .all(|t| t.model != Some(args.asset))
    {
        return Err(invalid("no element type uses that model"));
    }
    let before: BTreeSet<String> = slot_problems(doc);
    for (id, boxed) in &args.grown {
        let t = doc
            .element_types
            .get_mut(id)
            .ok_or(CommandError::UnknownEntity(*id))?;
        if t.model != Some(args.asset) {
            return Err(invalid("only a type that uses the model can grow"));
        }
        if [boxed.width, boxed.depth, boxed.height]
            .iter()
            .any(|l| l.nanometers() <= 0)
        {
            return Err(invalid("declared dimensions must be positive"));
        }
        t.declared_dimensions = boxed.clone();
    }
    if let Some(problem) = slot_problems(doc).difference(&before).next() {
        return Err(invalid(format!(
            "the grown box breaks a model variant: {problem}"
        )));
    }
    Ok(())
}

fn slot_problems(doc: &Document) -> BTreeSet<String> {
    model_slot_problems(doc)
        .iter()
        .map(|p| format!("{p:?}"))
        .collect()
}

fn replace_textures(doc: &mut Document, args: &ReplaceAsset) -> Result<(), CommandError> {
    if !args.grown.is_empty() {
        return Err(invalid("a texture set has no box"));
    }
    if let Some(problem) = texture_set_problems(&args.replacement).first() {
        return Err(invalid(format!(
            "the asset is not a consistent texture set: {problem:?}"
        )));
    }
    let color = args
        .base_color
        .ok_or_else(|| invalid("a texture set needs its base color"))?;
    for m in doc.materials.values_mut() {
        if m.asset != Some(args.asset) {
            continue;
        }
        m.proxy = m.proxy.with_base_color(color);
        // A material the importer had made a Proxy stays one.
        if m.fidelity != Fidelity::Proxy {
            m.fidelity = args.replacement.fidelity;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
