use std::collections::BTreeMap;

use super::*;
use crate::agent_args::{agent_commands, agent_propose_schema};
use crate::asset::texture_set_hash;
use crate::command::tests::{cmd, genesis};
use crate::command::{Action, apply};
use crate::document::{
    AssetProvenance, Authority, ColorSpace, ContentHash, LicenseClass, MapKind, TextureMap,
    TileSize,
};
use crate::import_material::ImportMaterial;
use crate::import_model::ImportModel;
use crate::length::Length;
use crate::log::History;
use crate::proposal::{ProposedAction, propose};

const IN: i64 = 25_400_000;

fn inches(v: i64) -> Length {
    Length::from_nanometers(v * IN)
}

fn boxed(w: i64) -> DeclaredDimensions {
    DeclaredDimensions {
        width: inches(w),
        depth: inches(24),
        height: inches(36),
        authority: Authority::ManufacturerSpec,
    }
}

fn model(seed: u8) -> Asset {
    Asset {
        content_hash: ContentHash::from_digest([seed; 32]),
        source_url: None,
        license: "CC0 1.0".into(),
        fidelity: Fidelity::Library,
        converter_log: Vec::new(),
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(true),
        provenance: AssetProvenance::default(),
        kind: AssetKind::Model,
        maps: Default::default(),
    }
}

fn set(seed: u8) -> Asset {
    let maps = BTreeMap::from([(
        MapKind::BaseColor,
        TextureMap {
            content_hash: ContentHash::from_digest([seed; 32]),
            width_px: 4,
            height_px: 8,
            color_space: ColorSpace::Srgb,
        },
    )]);
    Asset {
        content_hash: texture_set_hash(&maps),
        kind: AssetKind::TextureSet,
        maps,
        ..model(seed)
    }
}

/// A project with an imported bench, and the bench's type and asset ids.
fn with_model() -> (Document, Uuid, Uuid) {
    let command = cmd(
        1,
        Action::ImportModel(Box::new(ImportModel {
            name: "Bench".into(),
            declared_dimensions: boxed(48),
            source: "test".into(),
            asset: model(1),
        })),
    );
    let type_id = Uuid::derive(command.idempotency_key, "command", "0");
    let doc = apply(&genesis(), &command).unwrap_or_else(|e| panic!("{e}"));
    let asset = doc.element_types[&type_id]
        .model
        .unwrap_or_else(|| panic!("no model"));
    (doc, type_id, asset)
}

fn replace(asset: Uuid, replacement: Asset) -> ReplaceAsset {
    ReplaceAsset {
        asset,
        replacement,
        grown: BTreeMap::new(),
        base_color: None,
    }
}

fn run(doc: &Document, args: ReplaceAsset) -> Result<Document, String> {
    apply(doc, &cmd(2, Action::ReplaceAsset(Box::new(args)))).map_err(|e| e.to_string())
}

#[test]
fn the_asset_keeps_its_id_and_the_types_that_used_it_use_the_new_file() {
    let (doc, type_id, asset) = with_model();
    let next = run(&doc, replace(asset, model(2))).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(next.assets[&asset], model(2));
    assert_eq!(next.assets.len(), 1);
    assert_eq!(next.element_types, doc.element_types);
    assert_eq!(next.element_types[&type_id].model, Some(asset));
}

#[test]
fn a_grown_box_changes_the_type() {
    let (doc, type_id, asset) = with_model();
    let mut args = replace(asset, model(2));
    args.grown.insert(type_id, boxed(60));
    let next = run(&doc, args).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(next.element_types[&type_id].declared_dimensions, boxed(60));
}

#[test]
fn what_is_not_a_replacement_is_refused() {
    let (doc, type_id, asset) = with_model();
    let why = |args: ReplaceAsset| run(&doc, args).err().unwrap_or_else(|| "accepted".into());
    assert!(why(replace(asset, model(1))).contains("not changed"));
    assert!(why(replace(asset, set(2))).contains("model replaces"));
    let mut proxy = model(2);
    proxy.fidelity = Fidelity::Proxy;
    assert!(why(replace(asset, proxy)).contains("fidelity"));
    assert!(why(replace(type_id, model(2))).contains("no entity"));
    let mut colored = replace(asset, model(2));
    colored.base_color = Some([1, 2, 3]);
    assert!(why(colored).contains("base color"));
    let mut other = replace(asset, model(2));
    other.grown.insert(asset, boxed(60));
    assert!(why(other).contains("no entity"));
    let mut flat = replace(asset, model(2));
    flat.grown.insert(type_id, boxed(0));
    assert!(why(flat).contains("positive"));
}

#[test]
fn a_texture_set_gives_its_materials_the_new_color() {
    let tile = TileSize {
        width: inches(12),
        height: inches(24),
        authority: Authority::ManufacturerSpec,
    };
    let command = cmd(
        1,
        Action::ImportMaterial(Box::new(ImportMaterial {
            name: "Oak".into(),
            tile_size: tile,
            asset: set(1),
            base_color: [10, 20, 30],
            category: None,
        })),
    );
    let material = Uuid::derive(command.idempotency_key, "command", "0");
    let doc = apply(&genesis(), &command).unwrap_or_else(|e| panic!("{e}"));
    let asset = doc.materials[&material]
        .asset
        .unwrap_or_else(|| panic!("no asset"));
    let mut args = replace(asset, set(2));
    assert!(
        run(&doc, args.clone())
            .err()
            .is_some_and(|e| e.contains("base color"))
    );
    args.base_color = Some([90, 80, 70]);
    let next = run(&doc, args).unwrap_or_else(|e| panic!("{e}"));
    let m = &next.materials[&material];
    assert_eq!(m.proxy.base_color, [90, 80, 70]);
    assert_eq!(m.tile_size, Some(tile));
    assert_eq!(m.asset, Some(asset));
    assert_eq!(next.assets[&asset], set(2));
}

#[test]
fn the_echo_names_what_uses_the_file_and_a_grown_box() {
    let (doc, type_id, asset) = with_model();
    let echo = |args: ReplaceAsset| -> String {
        let action = ProposedAction::Commands {
            commands: vec![cmd(2, Action::ReplaceAsset(Box::new(args)))],
        };
        propose(&History::new(doc.clone()), &action)
            .unwrap_or_else(|e| panic!("{e}"))
            .echo
            .join("\n")
    };
    assert_eq!(
        echo(replace(asset, model(2))),
        r#"Reload the model of type "Bench" from its changed file"#
    );
    let mut grown = replace(asset, model(2));
    grown.grown.insert(type_id, boxed(60));
    assert_eq!(
        echo(grown),
        r#"Reload the model of type "Bench" from its changed file; the box of type "Bench" grows to 5'-0" wide, 2'-0" deep, 3'-0" high"#
    );
}

/// The agent gives no file (10.4).
#[test]
fn the_agent_is_not_offered_the_command() {
    let (doc, _, asset) = with_model();
    assert!(!agent_propose_schema().to_string().contains("replace_asset"));
    let command = serde_json::to_value(cmd(
        2,
        Action::ReplaceAsset(Box::new(replace(asset, model(2)))),
    ))
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(agent_commands(&doc, &[command]).is_err());
}
