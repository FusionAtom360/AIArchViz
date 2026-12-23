use std::collections::BTreeMap;

use super::*;
use crate::agent_args::{agent_commands, agent_propose_schema};
use crate::asset::texture_set_hash;
use crate::command::tests::{cmd, genesis};
use crate::command::{Action, apply};
use crate::create::CreateMaterial;
use crate::document::{
    AssetProvenance, Authority, ColorSpace, ContentHash, LicenseClass, MapKind, TextureMap,
};
use crate::import_material::ImportMaterial;
use crate::length::Length;
use crate::log::History;
use crate::proposal::{ProposedAction, propose};

const FOOT: i64 = 304_800_000;

fn square(nm: i64) -> TileSize {
    TileSize::square(Length::from_nanometers(nm), Authority::UserStatedExact)
}

fn proxy_material() -> Result<(Document, Uuid), String> {
    let command = cmd(
        1,
        Action::CreateMaterial(CreateMaterial {
            name: "Paint".into(),
            tile_size: None,
            proxy: None,
            properties: Properties::new(),
        }),
    );
    let id = Uuid::derive(command.idempotency_key, "command", "0");
    let doc = apply(&genesis(), &command).map_err(|e| e.to_string())?;
    Ok((doc, id))
}

/// A textured material whose map is 4 by 8 pixels on a 1 ft by 2 ft tile.
fn textured(category: Option<&str>) -> Result<(Document, Uuid), String> {
    let maps = BTreeMap::from([(
        MapKind::BaseColor,
        TextureMap {
            content_hash: ContentHash::from_digest([7; 32]),
            width_px: 4,
            height_px: 8,
            color_space: ColorSpace::Srgb,
        },
    )]);
    let asset = Asset {
        content_hash: texture_set_hash(&maps),
        source_url: None,
        license: "CC0 1.0".into(),
        fidelity: Fidelity::Library,
        converter_log: Vec::new(),
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(true),
        provenance: AssetProvenance::default(),
        kind: AssetKind::TextureSet,
        maps,
    };
    let args = ImportMaterial {
        name: "Oak".into(),
        tile_size: TileSize {
            width: Length::from_nanometers(FOOT),
            height: Length::from_nanometers(2 * FOOT),
            authority: Authority::ManufacturerSpec,
        },
        asset,
        base_color: [120, 80, 40],
        category: category.map(String::from),
    };
    let command = cmd(1, Action::ImportMaterial(Box::new(args)));
    let id = Uuid::derive(command.idempotency_key, "command", "0");
    let doc = apply(&genesis(), &command).map_err(|e| e.to_string())?;
    Ok((doc, id))
}

fn set(material: Uuid, tile_size: Option<TileSize>, category: Option<&str>) -> Action {
    Action::SetMaterial(SetMaterial {
        material,
        tile_size,
        category: category.map(String::from),
    })
}

fn run(doc: &Document, action: Action) -> Result<Document, String> {
    apply(doc, &cmd(2, action)).map_err(|e| e.to_string())
}

fn category(doc: &Document, id: Uuid) -> Option<String> {
    doc.materials
        .get(&id)
        .and_then(|m| material_category(m))
        .map(String::from)
}

#[test]
fn a_category_is_set_changed_and_cleared_and_nothing_else_moves() -> Result<(), String> {
    let (doc, id) = proxy_material()?;
    assert_eq!(category(&doc, id), None);
    let painted = run(&doc, set(id, None, Some("  paint ")))?;
    assert_eq!(category(&painted, id).as_deref(), Some("paint"));
    let cleared = run(&painted, set(id, None, Some("")))?;
    assert_eq!(cleared, doc);
    Ok(())
}

#[test]
fn a_category_given_at_import_is_kept() -> Result<(), String> {
    let (doc, id) = textured(Some("wood"))?;
    assert_eq!(category(&doc, id).as_deref(), Some("wood"));
    let (doc, id) = textured(None)?;
    assert_eq!(category(&doc, id), None);
    Ok(())
}

#[test]
fn a_tile_size_is_replaced() -> Result<(), String> {
    let (doc, id) = proxy_material()?;
    let after = run(&doc, set(id, Some(square(FOOT)), None))?;
    assert_eq!(
        after.materials.get(&id).and_then(|m| m.tile_size),
        Some(square(FOOT))
    );
    Ok(())
}

#[test]
fn a_textured_tile_keeps_the_two_percent_rule_and_logs_a_difference() -> Result<(), String> {
    let (doc, id) = textured(None)?;
    let assets = |d: &Document| d.assets.values().next().map(|a| a.converter_log.len());
    let exact = TileSize {
        width: Length::from_nanometers(2 * FOOT),
        height: Length::from_nanometers(4 * FOOT),
        authority: Authority::UserStatedExact,
    };
    let after = run(&doc, set(id, Some(exact), None))?;
    assert_eq!(assets(&after), Some(0));
    // 1 ft by 2'-1/4" is about 1.04% off the map's 1 to 2: logged.
    let near = TileSize {
        height: Length::from_nanometers(2 * FOOT + 6_350_000),
        width: Length::from_nanometers(FOOT),
        authority: Authority::UserStatedExact,
    };
    let after = run(&doc, set(id, Some(near), None))?;
    assert_eq!(assets(&after), Some(1));
    let refused = run(&doc, set(id, Some(square(FOOT)), None));
    assert!(
        refused.as_ref().is_err_and(|e| e.contains("2%")),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn nothing_to_set_an_unknown_material_and_a_zero_tile_are_refused() -> Result<(), String> {
    let (doc, id) = proxy_material()?;
    assert!(run(&doc, set(id, None, None)).is_err());
    assert!(run(&doc, set(doc.project.id, None, Some("wood"))).is_err());
    assert!(run(&doc, set(id, Some(square(0)), None)).is_err());
    // The text limit is checked when a command is proposed (T-287).
    assert!(echo(doc, set(id, None, Some(&"x".repeat(201)))).is_err());
    Ok(())
}

fn echo(doc: Document, action: Action) -> Result<String, String> {
    let action = ProposedAction::Commands {
        commands: vec![cmd(2, action)],
    };
    propose(&History::new(doc), &action)
        .map(|p| p.echo.join("\n"))
        .map_err(|e| e.to_string())
}

#[test]
fn the_echo_says_what_changes_and_what_it_was() -> Result<(), String> {
    let (doc, id) = textured(None)?;
    let tile = TileSize {
        width: Length::from_nanometers(2 * FOOT),
        height: Length::from_nanometers(4 * FOOT),
        authority: Authority::UserStatedExact,
    };
    assert_eq!(
        echo(doc.clone(), set(id, Some(tile), Some("wood")))?,
        r#"Set material "Oak": tile size 2'-0" by 4'-0" (was 1'-0" by 2'-0"); category "wood" (was Uncategorized)"#
    );
    let (painted, id) = proxy_material()?;
    assert_eq!(
        echo(painted, set(id, Some(square(FOOT)), None))?,
        r#"Set material "Paint": tile size 1'-0" (was not set)"#
    );
    Ok(())
}

#[test]
fn a_stated_tile_off_the_grid_is_refused_when_proposed() -> Result<(), String> {
    let (doc, id) = proxy_material()?;
    let refused = echo(doc, set(id, Some(square(2_500_000_000)), None));
    assert!(refused.is_err(), "{refused:?}");
    Ok(())
}

/// The agent may not state a tile size (10.2, DEC-68): it is offered the
/// category alone (DEC-190).
#[test]
fn the_agent_sets_a_category_but_never_a_tile_size() -> Result<(), String> {
    let schema = agent_propose_schema();
    assert!(schema.to_string().contains("set_material"));
    assert!(schema["$defs"]["SetMaterial"]["properties"]["tile_size"].is_null());
    let (doc, id) = proxy_material()?;
    let given = |tile: Option<TileSize>| {
        let command = cmd(2, set(id, tile, Some("wood")));
        serde_json::to_value(command).map_err(|e| e.to_string())
    };
    assert!(agent_commands(&doc, &[given(None)?]).is_ok());
    assert!(agent_commands(&doc, &[given(Some(square(FOOT)))?]).is_err());
    Ok(())
}

/// Removing an unused material and its texture set is DeleteEntity (T-571);
/// a used one is refused.
#[test]
fn an_unused_material_and_its_texture_set_are_deleted_together() -> Result<(), String> {
    use crate::delete::{DeleteEntity, EntitySet};
    let (doc, id) = textured(None)?;
    let asset = doc
        .materials
        .get(&id)
        .and_then(|m| m.asset)
        .ok_or("asset")?;
    let entities = EntitySet::new([id, asset]).ok_or("set")?;
    let after = run(&doc, Action::DeleteEntity(DeleteEntity { entities }))?;
    assert!(after.materials.is_empty() && after.assets.is_empty());
    let alone = EntitySet::new([asset]).ok_or("set")?;
    assert!(run(&doc, Action::DeleteEntity(DeleteEntity { entities: alone })).is_err());
    Ok(())
}
