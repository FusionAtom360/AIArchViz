use super::*;
use crate::agent_args::{agent_commands, agent_propose_schema};
use crate::command::tests::uid;
use crate::command::tests::{cmd, genesis};
use crate::command::{Action, apply};
use crate::document::{
    AssetProvenance, Authority, Clearance, ContentHash, DeclaredDimensions, ElementType,
    LicenseClass, Light, LightKind, Occurrence, Placement, Point, Source, Sourced,
};
use crate::identity::Label;
use crate::length::Length;
use crate::log::History;
use crate::proposal::{ProposedAction, commit, propose};
use crate::room_edit::tests::built;
use crate::space::tests::STOREY;

fn profile() -> Asset {
    Asset {
        content_hash: ContentHash::from_digest([7; 32]),
        source_url: None,
        license: "Manufacturer's terms".into(),
        fidelity: Fidelity::Exact,
        converter_log: vec!["source note: test".into()],
        license_class: LicenseClass::Commercial,
        license_override_note: None,
        may_package: Some(true),
        provenance: AssetProvenance::default(),
        kind: AssetKind::LightProfile,
        maps: Default::default(),
    }
}

/// A document with two fixtures that have a light.
fn lit() -> Result<(Document, [Uuid; 2]), String> {
    let (h, _, _) = built()?;
    let mut doc = h.document().clone();
    doc.element_types.insert(
        uid(150),
        ElementType {
            name: "Can".into(),
            declared_dimensions: DeclaredDimensions {
                width: Length::from_nanometers(152_400_000),
                depth: Length::from_nanometers(152_400_000),
                height: Length::from_nanometers(6_350_000),
                authority: Authority::ProposedDefault,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties: Default::default(),
            source: "test".into(),
            license: "none".into(),
        },
    );
    let mut ids = [uid(201), uid(202)];
    for (n, id) in ids.iter_mut().enumerate() {
        let at = Length::from_nanometers((n as i64 + 1) * 1_016_000_000);
        doc.occurrences.insert(
            *id,
            Occurrence {
                label: Label::try_from(format!("EQ-{:03}", n + 1)).map_err(|e| e.to_string())?,
                name: None,
                storey: STOREY,
                element_type: uid(150),
                placement: Placement::CeilingMounted {
                    x: user(at),
                    y: user(at),
                    rotation: Default::default(),
                },
                clearance: Clearance {
                    front: user(Length::from_nanometers(0)),
                    back: user(Length::from_nanometers(0)),
                    left: user(Length::from_nanometers(0)),
                    right: user(Length::from_nanometers(0)),
                },
                fixed: false,
                overlap_allowed: true,
                light: Some(Light {
                    kind: LightKind::Spot,
                    lumens: user(800),
                    kelvin: user(2700),
                    cone: None,
                    ies: None,
                }),
                center: Point { x: at, y: at },
            },
        );
    }
    Ok((doc, ids))
}

fn user<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn import(n: u8, asset: Asset, fixtures: &[Uuid]) -> crate::command::Command {
    cmd(
        n,
        Action::ImportLightProfile(Box::new(ImportLightProfile {
            asset,
            fixtures: fixtures.to_vec(),
        })),
    )
}

fn profile_of(doc: &Document, id: Uuid) -> Option<Uuid> {
    doc.occurrences.get(&id)?.light.as_ref()?.ies
}

#[test]
fn the_asset_is_added_and_given_to_each_fixture() -> Result<(), String> {
    let (doc, [a, b]) = lit()?;
    let out = apply(&doc, &import(1, profile(), &[a, b])).map_err(|e| e.to_string())?;
    let asset = profile_of(&out, a).ok_or("no profile")?;
    assert_eq!(profile_of(&out, b), Some(asset));
    assert_eq!(out.assets.get(&asset), Some(&profile()));
    // The same file again is the same asset.
    let again = apply(&out, &import(2, profile(), &[a])).map_err(|e| e.to_string())?;
    assert_eq!(profile_of(&again, a), Some(asset));
    assert_eq!(again.assets.len(), out.assets.len());
    // Nothing else of the light changes.
    let light = out.occurrences.get(&a).and_then(|o| o.light.clone());
    assert_eq!(
        light.map(|l| (l.lumens.value, l.kelvin.value)),
        Some((800, 2700))
    );
    Ok(())
}

#[test]
fn what_is_not_a_profile_or_not_a_fixture_is_refused() -> Result<(), String> {
    let (doc, [a, _]) = lit()?;
    let why = |c| {
        apply(&doc, &c)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default()
    };
    let mut model = profile();
    model.kind = AssetKind::Model;
    assert!(why(import(1, model, &[a])).contains("light profile"));
    let mut proxy = profile();
    proxy.fidelity = Fidelity::Proxy;
    assert!(why(import(1, proxy, &[a])).contains("fidelity"));
    assert!(why(import(1, profile(), &[])).contains("at least one"));
    assert!(why(import(1, profile(), &[a, a])).contains("twice"));
    assert!(why(import(1, profile(), &[uid(99)])).contains("not a fixture"));
    Ok(())
}

#[test]
fn undo_takes_the_profile_off_again() -> Result<(), String> {
    let (doc, [a, b]) = lit()?;
    let history = History::new(doc.clone());
    let action = ProposedAction::Commands {
        commands: vec![import(1, profile(), &[a, b])],
    };
    let proposal = propose(&history, &action).map_err(|e| e.to_string())?;
    let echo = proposal.echo.join("\n");
    assert!(
        echo.starts_with("Import a light profile for EQ-001, EQ-002"),
        "{echo}"
    );
    assert!(echo.ends_with("its file goes into exports"), "{echo}");
    let mut history = history;
    commit(&mut history, &proposal, 0, "user").map_err(|e| e.to_string())?;
    assert!(profile_of(history.document(), b).is_some());
    let undo = propose(&history, &ProposedAction::Undo).map_err(|e| e.to_string())?;
    commit(&mut history, &undo, 1, "user").map_err(|e| e.to_string())?;
    assert_eq!(history.document(), &doc);
    Ok(())
}

/// The agent gives no license and no packaging permission (10.4).
#[test]
fn the_agent_is_not_offered_the_command() -> Result<(), String> {
    assert!(
        !agent_propose_schema()
            .to_string()
            .contains("import_light_profile")
    );
    let command =
        serde_json::to_value(import(1, profile(), &[uid(201)])).map_err(|e| e.to_string())?;
    assert!(agent_commands(&genesis(), &[command]).is_err());
    Ok(())
}

#[test]
fn a_profile_is_not_reloaded_as_a_model_is() -> Result<(), String> {
    let (doc, [a, _]) = lit()?;
    let out = apply(&doc, &import(1, profile(), &[a])).map_err(|e| e.to_string())?;
    let mut replacement = profile();
    replacement.content_hash = ContentHash::from_digest([8; 32]);
    let reload = cmd(
        2,
        Action::ReplaceAsset(Box::new(crate::replace_asset::ReplaceAsset {
            asset: profile_of(&out, a).ok_or("no profile")?,
            replacement,
            grown: Default::default(),
            base_color: None,
        })),
    );
    let why = apply(&out, &reload).err().map(|e| e.to_string());
    assert!(why.unwrap_or_default().contains("imported again"));
    Ok(())
}
