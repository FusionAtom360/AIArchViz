//! The IES light profiles of the package (11.3, 12.4; T-643, DEC-456):
//! which lights have one that may be packaged, its file, and the
//! Proposed-items entries of the others.

use archviz_core::{Asset, AssetKind};

use super::materials::license_item;
use super::*;

/// The profile asset of a light, if the document holds it as one.
fn profile<'a>(doc: &'a Document, light: &archviz_core::Light) -> Option<&'a Asset> {
    light
        .ies
        .and_then(|id| doc.assets.get(&id))
        .filter(|a| a.kind == AssetKind::LightProfile)
}

/// The profile files the lights need, `assets/<sha256>.ies`, byte for byte
/// as the library holds them. A profile that may not be packaged has none.
pub(super) fn profile_files(
    doc: &Document,
    source: TextureSource<'_>,
    checked: &mut Checked,
) -> Result<PackageFiles, SceneError> {
    let mut out = PackageFiles::new();
    for light in doc.occurrences.values().filter_map(|o| o.light.as_ref()) {
        let Some(asset) = profile(doc, light) else {
            continue;
        };
        if package_form(Some(asset)) != PackageForm::Model {
            continue;
        }
        let hash = &asset.content_hash;
        let hex = hash.as_str().strip_prefix("sha256:");
        let path = format!("assets/{}.ies", hex.unwrap_or(hash.as_str()));
        if checked.profiles.contains(hash.as_str()) {
            checked::add(&mut out, path, None);
            continue;
        }
        let fail = |problem| SceneError::ProfileFile {
            hash: hash.clone(),
            problem,
        };
        let bytes = source(hash).ok_or_else(|| fail(TextureFileProblem::Missing))?;
        if hex != Some(sha256_hex(&bytes).as_str()) {
            return Err(fail(TextureFileProblem::HashMismatch));
        }
        checked.profiles.insert(hash.as_str().to_string());
        checked::add(&mut out, path, Some(bytes));
    }
    Ok(out)
}

/// An entry for each fixture whose profile is left out of the package, or
/// has an Unknown license (10.4).
pub(super) fn profile_items(doc: &Document) -> Vec<RequiredParameter> {
    let mut out = Vec::new();
    for (id, o) in &doc.occurrences {
        let Some(asset) = o.light.as_ref().and_then(|l| profile(doc, l)) else {
            continue;
        };
        let item = license_item(
            package_form(Some(asset)),
            Some(asset),
            "Light without its profile",
            "Profile file included",
        );
        if let Some((reason, text)) = item {
            out.push(RequiredParameter {
                collection: "occurrences".to_string(),
                entity: *id,
                label: Some(o.label.to_string()),
                field: "/light/ies".to_string(),
                reason,
                proposed: None,
                proposed_display: Some(text),
                unit: archviz_core::Unit::None,
                alternatives: Vec::new(),
            });
        }
    }
    out
}
