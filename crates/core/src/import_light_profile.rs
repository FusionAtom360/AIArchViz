//! ImportLightProfile (spec 10.4, 11.3, 12.4; T-643, DEC-456): adds an IES
//! file the converter stored in the project library, and gives it to the
//! lights of fixtures. The command holds a content hash only; it reads no
//! file.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::fresh;
use crate::document::{Asset, AssetKind, Document, Fidelity};
use crate::identity::Uuid;

/// Adds a light profile and sets it as the profile of each named fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportLightProfile {
    /// The profile asset: its file by content hash, license, packaging
    /// permission and the converter log with the source note.
    pub asset: Asset,
    /// The fixtures (occurrences with a light) that get the profile; at
    /// least one, each once.
    pub fixtures: Vec<Uuid>,
}

fn invalid(text: impl Into<String>) -> CommandError {
    CommandError::InvalidArguments(text.into())
}

/// The asset the fixtures name is `asset`, or an equal one already there.
pub(crate) fn import_light_profile(
    doc: &mut Document,
    args: &ImportLightProfile,
    asset: Uuid,
) -> Result<(), CommandError> {
    let profile = &args.asset;
    if profile.kind != AssetKind::LightProfile || !profile.maps.is_empty() {
        return Err(invalid("the asset is not a light profile"));
    }
    if profile.fidelity == Fidelity::Proxy {
        return Err(invalid("a light profile cannot have the fidelity Proxy"));
    }
    if args.fixtures.is_empty() {
        return Err(invalid("name at least one fixture"));
    }
    if args.fixtures.iter().collect::<BTreeSet<_>>().len() != args.fixtures.len() {
        return Err(invalid("a fixture is named twice"));
    }
    let asset = match doc.assets.iter().find(|(_, a)| *a == profile) {
        Some((there, _)) => *there,
        None => fresh(&doc.assets, asset)?,
    };
    for id in &args.fixtures {
        let light = doc
            .occurrences
            .get_mut(id)
            .and_then(|o| o.light.as_mut())
            .ok_or_else(|| invalid(format!("{id} is not a fixture with a light")))?;
        light.ies = Some(asset);
    }
    doc.assets.insert(asset, profile.clone());
    Ok(())
}

#[cfg(test)]
#[path = "import_light_profile_tests.rs"]
mod tests;
