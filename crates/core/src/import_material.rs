//! ImportMaterial (spec 10.2 to 10.4; Q-142, T-513b): adds a texture set the
//! T-511 importer stored in the project library, and the material that uses
//! it. The command holds content hashes only; it reads no file.

use serde::{Deserialize, Serialize};

use crate::asset::texture_set_problems;
use crate::command::CommandError;
use crate::create::fresh;
use crate::document::{Asset, Document, Fidelity, LicenseClass, Material, Properties, TileSize};
use crate::identity::Uuid;
use crate::proxy::ProxyValues;
use crate::set_material::set_category;

/// Adds an imported texture set and its material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportMaterial {
    pub name: String,
    /// The physical size of one repeat, as the user or the maker states it.
    pub tile_size: TileSize,
    /// The texture-set asset: maps by content hash, license, packaging
    /// permission and the converter log with the source note.
    pub asset: Asset,
    /// The mean of the base color map, kept as the Proxy color (10.2), sRGB.
    pub base_color: [u8; 3],
    /// The material's category, e.g. "wood" (T-571).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

fn invalid(text: impl Into<String>) -> CommandError {
    CommandError::InvalidArguments(text.into())
}

pub(crate) fn import_material(
    doc: &mut Document,
    args: &ImportMaterial,
    material: Uuid,
    asset: Uuid,
) -> Result<(), CommandError> {
    let set = &args.asset;
    if let Some(problem) = texture_set_problems(set).first() {
        return Err(invalid(format!(
            "the asset is not a consistent texture set: {problem:?}"
        )));
    }
    if set.fidelity == Fidelity::Proxy {
        return Err(invalid("a texture set cannot have the fidelity Proxy"));
    }
    if set.license_class == LicenseClass::Unknown && set.license_override_note.is_none() {
        return Err(invalid(
            "the license is unknown; give its class, or a note that overrides it (10.4)",
        ));
    }
    let tile = args.tile_size;
    if tile.width.nanometers() <= 0 || tile.height.nanometers() <= 0 {
        return Err(invalid("the tile size must be longer than zero"));
    }
    let material = fresh(&doc.materials, material)?;
    let asset = fresh(&doc.assets, asset)?;
    doc.assets.insert(asset, set.clone());
    let mut properties = Properties::new();
    if let Some(category) = &args.category {
        set_category(&mut properties, category);
    }
    doc.materials.insert(
        material,
        Material {
            name: args.name.clone(),
            asset: Some(asset),
            tile_size: Some(tile),
            fidelity: set.fidelity,
            proxy: ProxyValues::default().with_base_color(args.base_color),
            transparency: None,
            properties,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::agent_args::{agent_commands, agent_propose_schema};
    use crate::asset::{material_problems, texture_set_hash};
    use crate::command::tests::{cmd, genesis};
    use crate::command::{Action, apply};
    use crate::document::{
        AssetKind, AssetProvenance, Authority, ColorSpace, ContentHash, Fidelity, LicenseClass,
        MapKind, TextureMap,
    };
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{ProposedAction, propose};

    fn set() -> Asset {
        let maps = BTreeMap::from([(
            MapKind::BaseColor,
            TextureMap {
                content_hash: ContentHash::from_digest([7; 32]),
                width_px: 4,
                height_px: 8,
                color_space: ColorSpace::Srgb,
            },
        )]);
        Asset {
            content_hash: texture_set_hash(&maps),
            source_url: None,
            license: "CC0 1.0".into(),
            fidelity: Fidelity::Library,
            converter_log: vec!["source note: test".into()],
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package: Some(true),
            provenance: AssetProvenance::default(),
            kind: AssetKind::TextureSet,
            maps,
        }
    }

    fn import(asset: Asset) -> ImportMaterial {
        ImportMaterial {
            name: "Oak".into(),
            tile_size: TileSize {
                width: Length::from_nanometers(304_800_000),
                height: Length::from_nanometers(609_600_000),
                authority: Authority::ManufacturerSpec,
            },
            asset,
            base_color: [120, 80, 40],
            category: None,
        }
    }

    fn run(args: ImportMaterial) -> Result<(Document, Uuid), String> {
        let command = cmd(1, Action::ImportMaterial(Box::new(args)));
        let id = Uuid::derive(command.idempotency_key, "command", "0");
        let doc = apply(&genesis(), &command).map_err(|e| e.to_string())?;
        Ok((doc, id))
    }

    #[test]
    fn the_material_and_its_texture_set_are_added_together() -> Result<(), String> {
        let (doc, id) = run(import(set()))?;
        let m = doc.materials.get(&id).ok_or("no material")?;
        assert_eq!(m.name, "Oak");
        assert_eq!(m.fidelity, Fidelity::Library);
        assert_eq!(m.proxy.base_color, [120, 80, 40]);
        assert_eq!(m.tile_size, Some(import(set()).tile_size));
        let asset = m.asset.ok_or("no asset")?;
        assert_eq!(doc.assets.get(&asset), Some(&set()));
        assert_eq!(material_problems(&doc), vec![]);
        Ok(())
    }

    fn refusal(args: ImportMaterial) -> String {
        run(args).err().unwrap_or_else(|| "accepted".into())
    }

    #[test]
    fn a_bad_texture_set_license_or_tile_is_refused() {
        let mut bad = set();
        bad.content_hash = ContentHash::from_digest([1; 32]);
        assert!(refusal(import(bad)).contains("texture set"));

        let mut model = set();
        model.kind = AssetKind::Model;
        assert!(refusal(import(model)).contains("texture set"));

        let mut proxy = set();
        proxy.fidelity = Fidelity::Proxy;
        assert!(refusal(import(proxy)).contains("fidelity"));

        let mut unknown = set();
        unknown.license_class = LicenseClass::Unknown;
        assert!(refusal(import(unknown.clone())).contains("license"));
        unknown.license_override_note = Some("mine".into());
        assert!(run(import(unknown)).is_ok());

        let mut flat = import(set());
        flat.tile_size.height = Length::from_nanometers(0);
        assert!(refusal(flat).contains("tile"));
    }

    #[test]
    fn the_echo_says_the_tile_the_license_and_whether_the_files_are_exported() -> Result<(), String>
    {
        let echo = |args: ImportMaterial| -> Result<String, String> {
            let action = ProposedAction::Commands {
                commands: vec![cmd(1, Action::ImportMaterial(Box::new(args)))],
            };
            propose(&History::new(genesis()), &action)
                .map(|p| p.echo.join("\n"))
                .map_err(|e| e.to_string())
        };
        assert_eq!(
            echo(import(set()))?,
            r#"Import material "Oak" with its textures, fidelity Library, tile size 1'-0" by 2'-0", license "CC0 1.0" (public domain or CC0); its texture files go into exports"#
        );
        let mut held = set();
        held.may_package = None;
        assert!(echo(import(held))?.ends_with("its texture files stay out of exports (Proxy)"));
        Ok(())
    }

    /// The agent gives no license and no packaging permission (10.4).
    #[test]
    fn the_agent_is_not_offered_the_command() {
        let schema = agent_propose_schema().to_string();
        assert!(schema.contains("create_material"));
        assert!(!schema.contains("import_material"));
        let command = serde_json::to_value(cmd(1, Action::ImportMaterial(Box::new(import(set())))))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(agent_commands(&genesis(), &[command]).is_err());
    }

    #[test]
    fn a_stated_tile_size_off_the_grid_is_refused() {
        let mut args = import(set());
        args.tile_size.authority = Authority::UserStatedExact;
        args.tile_size.width = Length::from_nanometers(2_500_000_000);
        // The grid is checked when the command is proposed (5.3).
        let proposed = |args: ImportMaterial| {
            let action = ProposedAction::Commands {
                commands: vec![cmd(1, Action::ImportMaterial(Box::new(args)))],
            };
            propose(&History::new(genesis()), &action).map_err(|e| e.to_string())
        };
        let refused = proposed(args.clone()).err().unwrap_or_default();
        assert!(refused.contains("tile_size"), "{refused}");
        args.tile_size.authority = Authority::ManufacturerSpec;
        assert!(proposed(args).is_ok());
    }
}
