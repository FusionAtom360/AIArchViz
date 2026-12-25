//! T-588, through the app: "Add a variant" lists the catalog's fixtures and
//! the accepted downloads the project has no type for, and adding one makes
//! its type in the same proposal.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::Context;

use super::tests::{commands, has, inches, kinds, make_type, placed, words};
use crate::App;
use crate::session::Session;
use crate::test_support::*;
use archviz_cli::acquire::{ASSETS_FILE, LibraryEntry};
use archviz_converters::ModelConfig;
use archviz_core::{
    Action, Asset, AssetKind, AssetProvenance, Authority, ContentHash, CreateElementType,
    DeclaredDimensions, Fidelity, Fixture, Length, LicenseClass, Uuid,
};

const ADD: &str = "Add a variant…";

fn mm(n: i64) -> Length {
    Length::from_nanometers(n * 1_000_000)
}

/// An accepted download of `hash`, kept as STEP.
fn entry(name: &str, hash: [u8; 32], declared: [Length; 3]) -> (String, LibraryEntry) {
    let hash = ContentHash::from_digest(hash);
    let hex = hash.as_str().trim_start_matches("sha256:").to_string();
    let asset = Asset {
        content_hash: hash,
        source_url: Some("https://example.test/a.step".into()),
        license: "CC0 1.0".into(),
        fidelity: Fidelity::Exact,
        converter_log: Vec::new(),
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(true),
        provenance: AssetProvenance::default(),
        kind: AssetKind::Model,
        maps: Default::default(),
    };
    let entry = LibraryEntry {
        name: name.into(),
        asset,
        declared,
    };
    (hex, entry)
}

/// An open room whose project keeps `library` as accepted downloads.
fn open_with(tag: &str, library: &[(String, LibraryEntry)]) -> (Context, App, PathBuf) {
    let ctx = context();
    let mut app = App::new();
    let dir = crate::session::dimension_tests::bare_room(tag);
    let map: std::collections::BTreeMap<_, _> = library.iter().cloned().collect();
    let text = serde_json::json!({ "library": map }).to_string();
    std::fs::write(dir.join(ASSETS_FILE), text).unwrap_or_else(|e| panic!("{e}"));
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    (ctx, app, dir)
}

/// A light fixture type as wide and deep as the catalog's `across` in can,
/// deeper into the ceiling, so it is not the catalog's.
fn tall_can(app: &mut App, across: i64) -> Uuid {
    let can = Fixture::can_light(inches(across))
        .and_then(|f| f.element_type("Tall can", Authority::ProposedDefault))
        .unwrap_or_else(|e| panic!("{e}"));
    let d = can.declared_dimensions.clone();
    app.propose_actions(
        "Tall can",
        vec![Action::CreateElementType(CreateElementType {
            name: can.name.clone(),
            declared_dimensions: DeclaredDimensions {
                height: inches(12),
                ..d
            },
            fidelity: Some(can.fidelity),
            properties: can.properties.clone(),
            source: can.source.clone(),
            license: can.license.clone(),
        })],
    );
    confirm_offscreen(app);
    super::tests::type_named(app, "Tall can")
}

fn refusal_of(drawn: &[String], name: &str) -> bool {
    let quoted = format!("{name:?} is ");
    drawn
        .iter()
        .any(|t| t.contains(&quoted) && t.contains("not a variant"))
}

/// Done when: a never-placed type is added as a variant, its type made by the
/// same proposal.
#[test]
fn a_never_placed_catalog_fixture_is_added_as_a_variant_with_its_type() {
    let lathe = entry("Gum lathe", [1; 32], [inches(24), inches(20), inches(40)]);
    let (ctx, mut app, _) = open_with("variant-catalog", &[lathe]);
    let own = tall_can(&mut app, 5);
    let item = placed(&ctx, &mut app, own);

    click_on(&ctx, &mut app, ADD);
    let drawn = words(&ctx, &mut app);
    for text in ["4 in can light", "5 in can light", "6 in can light"] {
        assert!(has(&drawn, text), "{text}: {drawn:?}");
    }
    // A downloaded machine is no variant of a light.
    assert!(!has(&drawn, "Gum lathe"), "{drawn:?}");

    // Another footprint says why and proposes nothing.
    // The cell is drawn before the large picture that repeats its name.
    click_on(&ctx, &mut app, "4 in can light");
    let drawn = words(&ctx, &mut app);
    assert!(app.pending.is_none(), "{}", app.message);
    assert!(refusal_of(&drawn, "4 in can light"), "{drawn:?}");

    click_on(&ctx, &mut app, "5 in can light");
    assert_eq!(kinds(&app), ["create_element_type", "set_variant_slot"]);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let added = super::tests::type_named(&app, "5 in can light");
    let slot = doc
        .variant_slots
        .values()
        .next()
        .unwrap_or_else(|| panic!("no slot: {}", app.message));
    assert_eq!(slot.owner, item);
    assert_eq!(slot.options, [own, added]);
    assert_eq!(slot.selected, own);
}

#[test]
fn an_accepted_download_is_listed_and_one_that_cannot_be_converted_says_why() {
    let library = [
        entry("Gum lathe", [1; 32], [inches(24), inches(20), inches(50)]),
        entry("Big mill", [2; 32], [inches(36), inches(30), inches(60)]),
    ];
    let (ctx, mut app, project) = open_with("variant-download", &library);
    let files = project.join("library");
    std::fs::create_dir_all(&files).unwrap_or_else(|e| panic!("{e}"));
    let gum = files.join(format!("{}.step", library[0].0));
    std::fs::write(gum, "not a STEP file").unwrap_or_else(|e| panic!("{e}"));
    let lathe = make_type(&mut app, "Lathe", [24, 20, 40]);
    placed(&ctx, &mut app, lathe);
    // No converter at all, so this runs the same on every machine.
    let mut config = ModelConfig::discover();
    config.tools.freecadcmd = PathBuf::from("no-such-freecadcmd");
    app.model_config = Some(config);

    click_on(&ctx, &mut app, ADD);
    let drawn = words(&ctx, &mut app);
    assert!(
        has(&drawn, "Gum lathe") && has(&drawn, "Big mill"),
        "{drawn:?}"
    );
    assert!(!has(&drawn, "6 in can light"), "{drawn:?}");

    click_last(&ctx, &mut app, "Big mill");
    let drawn = words(&ctx, &mut app);
    assert!(app.model_job.is_none(), "{}", app.message);
    assert!(refusal_of(&drawn, "Big mill"), "{drawn:?}");

    click_on(&ctx, &mut app, "Gum lathe");
    finish(&ctx, &mut app);
    assert!(app.pending.is_none(), "{}", app.message);
    assert!(
        app.message.starts_with("Add Gum lathe as a variant"),
        "{}",
        app.message
    );
}

/// Runs frames until the conversion in the background is done with.
fn finish(ctx: &Context, app: &mut App) {
    let started = Instant::now();
    while app.model_job.is_some() {
        assert!(started.elapsed() < Duration::from_secs(120), "no result");
        std::thread::sleep(Duration::from_millis(50));
        let _ = texts(ctx, app);
    }
}

/// An open room whose one accepted download, "Box jig", is a real STEP box
/// of 100 x 200 x 300 mm made by FreeCAD; None without the converters.
fn box_jig(tag: &str) -> Option<(Context, App)> {
    box_jig_in(tag, [mm(100), mm(200), mm(300)])
}

/// [`box_jig`] with a published size of `declared`, its box.
fn box_jig_in(tag: &str, declared: [Length; 3]) -> Option<(Context, App)> {
    let config = ModelConfig::discover();
    if !config.tools.freecadcmd.exists() || !config.tools.blender.exists() {
        eprintln!(
            "SKIPPED: FreeCAD and Blender are needed; set ARCHVIZ_FREECADCMD and ARCHVIZ_BLENDER"
        );
        return None;
    }
    let dir = std::env::temp_dir().join(format!("archviz-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    let script = "import Part\nPart.makeBox(100, 200, 300).exportStep('box.step')\n";
    std::fs::write(dir.join("setup.py"), script).unwrap_or_else(|e| panic!("{e}"));
    let made = std::process::Command::new(&config.tools.freecadcmd)
        .arg("setup.py")
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(made.status.success());

    let (hex, download) = entry("Box jig", [3; 32], declared);
    let (ctx, mut app, project) = open_with(tag, &[(hex.clone(), download)]);
    let library = project.join("library");
    std::fs::create_dir_all(&library).unwrap_or_else(|e| panic!("{e}"));
    std::fs::copy(dir.join("box.step"), library.join(format!("{hex}.step")))
        .unwrap_or_else(|e| panic!("{e}"));
    app.model_config = Some(config);
    Some((ctx, app))
}

/// Runs frames until the converter asks about the size of its model.
fn asked(ctx: &Context, app: &mut App) {
    let started = Instant::now();
    while app.larger_model().is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{}",
            app.message
        );
        assert!(app.model_job.is_some(), "{}", app.message);
        std::thread::sleep(Duration::from_millis(50));
        let _ = texts(ctx, app);
    }
    let _ = texts(ctx, app);
}

/// T-616: a download larger than its published size is asked about before
/// its type is proposed.
#[test]
fn a_larger_download_is_asked_about_before_it_is_placed() {
    let Some((ctx, mut app)) = box_jig_in("place-larger", [mm(50), mm(200), mm(300)]) else {
        return;
    };
    place_from_library(&ctx, &mut app, "Box jig");
    asked(&ctx, &mut app);
    assert!(app.pending.is_none(), "{}", app.message);
    click_last(&ctx, &mut app, "Cancel");
    assert!(app.model_job.is_none() && app.pending.is_none());

    for (button, width) in [("Grow the box", 100), ("Scale the model down", 50)] {
        place_from_library(&ctx, &mut app, "Box jig");
        asked(&ctx, &mut app);
        click_on(&ctx, &mut app, button);
        finish(&ctx, &mut app);
        assert_eq!(kinds(&app), ["import_model"], "{}", app.message);
        let size = &commands(&app)[0]["args"]["declared_dimensions"];
        assert_eq!(size["width"], mm(width).nanometers(), "{button}");
        click_on(&ctx, &mut app, "Discard");
    }
}

/// Clicks "Place" on the download `name` in the library.
fn place_from_library(ctx: &Context, app: &mut App, name: &str) {
    app.import_ui.library.open = true;
    let _ = words(ctx, app);
    click_on(ctx, app, "Models");
    click_on(ctx, app, name);
    click_on(ctx, app, "Place");
}

/// T-592: a download never imported is converted, proposed, and placed once
/// it is confirmed; a discarded one is not.
#[test]
fn place_on_a_download_adds_it_and_starts_the_equipment_tool() {
    let Some((ctx, mut app)) = box_jig("place-step") else {
        return;
    };
    for confirm in [false, true] {
        place_from_library(&ctx, &mut app, "Box jig");
        assert!(!app.import_ui.library.open, "{}", app.message);
        finish(&ctx, &mut app);
        assert_eq!(kinds(&app), ["import_model"], "{}", app.message);
        assert!(!app.plan.equipment, "nothing to place before Confirm");
        if confirm {
            confirm_offscreen(&mut app);
        } else {
            click_on(&ctx, &mut app, "Discard");
        }
        let _ = words(&ctx, &mut app);
        assert_eq!(app.plan.equipment, confirm, "{}", app.message);
    }
    let added = super::tests::type_named(&app, "Box jig");
    assert_eq!(app.equipment.chosen, Some(added));
}

#[test]
fn place_on_a_download_that_cannot_be_converted_says_why() {
    let lathe = entry("Gum lathe", [1; 32], [inches(24), inches(20), inches(50)]);
    let (ctx, mut app, _) = open_with("place-broken", &[lathe]);
    let mut config = ModelConfig::discover();
    config.tools.freecadcmd = PathBuf::from("no-such-freecadcmd");
    app.model_config = Some(config);

    place_from_library(&ctx, &mut app, "Gum lathe");
    finish(&ctx, &mut app);
    assert!(app.pending.is_none() && !app.plan.equipment);
    assert!(
        app.message.starts_with("Place Gum lathe: "),
        "{}",
        app.message
    );
}

#[test]
fn a_download_becomes_a_type_and_a_variant_in_one_proposal() {
    let Some((ctx, mut app)) = box_jig("variant-step") else {
        return;
    };
    app.propose_actions(
        "Jig",
        vec![Action::CreateElementType(CreateElementType {
            name: "Jig".into(),
            declared_dimensions: DeclaredDimensions {
                width: mm(100),
                depth: mm(200),
                height: mm(400),
                authority: Authority::ManufacturerSpec,
            },
            fidelity: None,
            properties: Default::default(),
            source: "test".into(),
            license: "n/a".into(),
        })],
    );
    confirm_offscreen(&mut app);
    let own = super::tests::type_named(&app, "Jig");
    let item = placed(&ctx, &mut app, own);

    click_on(&ctx, &mut app, ADD);
    click_on(&ctx, &mut app, "Box jig");
    finish(&ctx, &mut app);
    assert_eq!(
        kinds(&app),
        ["import_model", "set_variant_slot"],
        "{}",
        app.message
    );
    let asset = &commands(&app)[0]["args"]["asset"];
    assert_eq!(asset["source_url"], "https://example.test/a.step");
    confirm_offscreen(&mut app);

    let doc = document(&app);
    let added = super::tests::type_named(&app, "Box jig");
    let slot = doc
        .variant_slots
        .values()
        .next()
        .unwrap_or_else(|| panic!("no slot: {}", app.message));
    assert_eq!((slot.owner, slot.options.clone()), (item, vec![own, added]));
    // It is in the project now: the download is not listed a second time.
    let library = app.session.as_ref().map(|s| s.assets().library);
    let items =
        crate::browser::items::items(&doc, &library.unwrap_or_default(), &Default::default());
    let named = items.iter().filter(|i| i.name == "Box jig").count();
    assert_eq!(named, 1);
}
