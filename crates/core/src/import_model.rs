//! ImportModel (spec 10.2 to 10.4; Q-146, T-517b): adds a model the T-516
//! converter stored in the project library, and the element type that uses
//! it. The command holds a content hash only; it reads no file.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::fresh;
use crate::document::{
    Asset, AssetKind, DeclaredDimensions, Document, ElementType, Fidelity, LicenseClass, Properties,
};
use crate::identity::Uuid;

/// Adds an imported model and its element type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportModel {
    /// The element type's name.
    pub name: String,
    /// The declared size and where it comes from (10.2); the stored model is
    /// already scaled to it.
    pub declared_dimensions: DeclaredDimensions,
    /// Where the dimensions come from, e.g. a manufacturer URL.
    pub source: String,
    /// The model asset: its file by content hash, license, packaging
    /// permission and the converter log with the source note.
    pub asset: Asset,
}

fn invalid(text: impl Into<String>) -> CommandError {
    CommandError::InvalidArguments(text.into())
}

pub(crate) fn import_model(
    doc: &mut Document,
    args: &ImportModel,
    element_type: Uuid,
    asset: Uuid,
) -> Result<(), CommandError> {
    let model = &args.asset;
    if model.kind != AssetKind::Model || !model.maps.is_empty() {
        return Err(invalid("the asset is not a model"));
    }
    if model.fidelity == Fidelity::Proxy {
        return Err(invalid("a model cannot have the fidelity Proxy"));
    }
    if model.license_class == LicenseClass::Unknown && model.license_override_note.is_none() {
        return Err(invalid(
            "the license is unknown; give its class, or a note that overrides it (10.4)",
        ));
    }
    if args.name.trim().is_empty() {
        return Err(invalid("the element type needs a name"));
    }
    let d = &args.declared_dimensions;
    if [d.width, d.depth, d.height]
        .iter()
        .any(|l| l.nanometers() <= 0)
    {
        return Err(invalid("declared dimensions must be positive"));
    }
    let element_type = fresh(&doc.element_types, element_type)?;
    let asset = fresh(&doc.assets, asset)?;
    doc.assets.insert(asset, model.clone());
    doc.element_types.insert(
        element_type,
        ElementType {
            name: args.name.clone(),
            declared_dimensions: d.clone(),
            fidelity: model.fidelity,
            model: Some(asset),
            properties: Properties::new(),
            source: args.source.clone(),
            license: model.license.clone(),
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_args::{agent_commands, agent_propose_schema};
    use crate::asset::{PackageForm, model_slot_problems, package_form};
    use crate::command::tests::{cmd, genesis};
    use crate::command::{Action, apply};
    use crate::document::{AssetProvenance, Authority, ContentHash};
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{ProposedAction, propose};

    const IN: i64 = 25_400_000;

    fn model() -> Asset {
        Asset {
            content_hash: ContentHash::from_digest([9; 32]),
            source_url: None,
            license: "CC0 1.0".into(),
            fidelity: Fidelity::Library,
            converter_log: vec!["source note: test".into()],
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package: Some(true),
            provenance: AssetProvenance::default(),
            kind: AssetKind::Model,
            maps: Default::default(),
        }
    }

    fn import(asset: Asset) -> ImportModel {
        ImportModel {
            name: "Bench".into(),
            declared_dimensions: DeclaredDimensions {
                width: Length::from_nanometers(48 * IN),
                depth: Length::from_nanometers(24 * IN),
                height: Length::from_nanometers(36 * IN),
                authority: Authority::ManufacturerSpec,
            },
            source: "maker's data sheet".into(),
            asset,
        }
    }

    fn run(args: ImportModel) -> Result<(Document, Uuid), String> {
        let command = cmd(1, Action::ImportModel(Box::new(args)));
        let id = Uuid::derive(command.idempotency_key, "command", "0");
        let doc = apply(&genesis(), &command).map_err(|e| e.to_string())?;
        Ok((doc, id))
    }

    #[test]
    fn the_element_type_and_its_model_asset_are_added_together() -> Result<(), String> {
        let (doc, id) = run(import(model()))?;
        let t = doc.element_types.get(&id).ok_or("no element type")?;
        assert_eq!(t.name, "Bench");
        assert_eq!(t.fidelity, Fidelity::Library);
        assert_eq!(t.license, "CC0 1.0");
        assert_eq!(t.source, "maker's data sheet");
        assert_eq!(t.declared_dimensions, import(model()).declared_dimensions);
        let asset = t.model.ok_or("no model")?;
        assert_eq!(doc.assets.get(&asset), Some(&model()));
        assert_eq!(package_form(doc.assets.get(&asset)), PackageForm::Model);
        assert_eq!(model_slot_problems(&doc), vec![]);
        Ok(())
    }

    fn refusal(args: ImportModel) -> String {
        run(args).err().unwrap_or_else(|| "accepted".into())
    }

    #[test]
    fn a_texture_set_a_proxy_an_unknown_license_or_a_flat_size_is_refused() {
        let mut set = model();
        set.kind = AssetKind::TextureSet;
        assert!(refusal(import(set)).contains("model"));

        let mut proxy = model();
        proxy.fidelity = Fidelity::Proxy;
        assert!(refusal(import(proxy)).contains("fidelity"));

        let mut unknown = model();
        unknown.license_class = LicenseClass::Unknown;
        assert!(refusal(import(unknown.clone())).contains("license"));
        unknown.license_override_note = Some("mine".into());
        assert!(run(import(unknown)).is_ok());

        let mut flat = import(model());
        flat.declared_dimensions.height = Length::from_nanometers(0);
        assert!(refusal(flat).contains("dimensions"));

        let mut blank = import(model());
        blank.name = "  ".into();
        assert!(refusal(blank).contains("name"));
    }

    #[test]
    fn the_echo_says_the_size_the_license_and_whether_the_file_is_exported() -> Result<(), String> {
        let echo = |args: ImportModel| -> Result<String, String> {
            let action = ProposedAction::Commands {
                commands: vec![cmd(1, Action::ImportModel(Box::new(args)))],
            };
            propose(&History::new(genesis()), &action)
                .map(|p| p.echo.join("\n"))
                .map_err(|e| e.to_string())
        };
        assert_eq!(
            echo(import(model()))?,
            r#"Import model "Bench", 4'-0" wide, 2'-0" deep, 3'-0" high, fidelity Library, license "CC0 1.0" (public domain or CC0); its file goes into exports"#
        );
        let mut held = model();
        held.may_package = None;
        assert!(echo(import(held))?.ends_with("its file stays out of exports (Proxy box)"));
        Ok(())
    }

    /// The agent gives no license and no packaging permission (10.4).
    #[test]
    fn the_agent_is_not_offered_the_command() {
        let schema = agent_propose_schema().to_string();
        assert!(schema.contains("create_element_type"));
        assert!(!schema.contains("import_model"));
        let command = serde_json::to_value(cmd(1, Action::ImportModel(Box::new(import(model())))))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(agent_commands(&genesis(), &[command]).is_err());
    }

    #[test]
    fn a_stated_exact_size_off_the_grid_is_refused() {
        let mut args = import(model());
        args.declared_dimensions.authority = Authority::UserStatedExact;
        args.declared_dimensions.width = Length::from_nanometers(2_500_000_000);
        let proposed = |args: ImportModel| {
            let action = ProposedAction::Commands {
                commands: vec![cmd(1, Action::ImportModel(Box::new(args)))],
            };
            propose(&History::new(genesis()), &action).map_err(|e| e.to_string())
        };
        let refused = proposed(args.clone()).err().unwrap_or_default();
        assert!(refused.contains("declared_dimensions"), "{refused}");
        args.declared_dimensions.authority = Authority::ManufacturerSpec;
        assert!(proposed(args).is_ok());
    }
}
