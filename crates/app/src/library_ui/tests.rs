use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::host::Attached;
use eframe::egui::Context;
use serde_json::{Value, json};

use super::list;
use crate::App;
use crate::assets_ui::TIER_LABELS;
use crate::import_ui::Field;
use crate::statechart::{ImportState, Tab};
use crate::test_support::*;

/// Serves a page that links a STEP file, and the file.
struct Maker;

impl Transport for Maker {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        let (content_type, body) = if url.ends_with(".step") {
            ("application/step", "ISO-10303-21;\nEND-ISO-10303-21;\n")
        } else {
            ("text/html", "<a href=\"/m.step\">STEP</a> Height 96 in.")
        };
        Ok(Hop {
            status: 200,
            location: None,
            content_type: content_type.to_string(),
            body: body.as_bytes().to_vec(),
        })
    }
}

fn call(app: &App, tool: &str, args: Value) -> Result<Value, archviz_cli::CliError> {
    let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
    Attached::open(dir)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .call(tool, &args)
}

fn shown(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

fn has(text: &[String], label: &str) -> bool {
    text.iter().any(|t| t == label)
}

/// The shop app with a domain asked for, a purchase asked for and a model
/// downloaded: three kinds of thing waiting.
fn waiting(tag: &str) -> (Context, App) {
    let (ctx, mut app, _) = shop_app(tag);
    app.panel.tab = Tab::Project;
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session.set_transport(Box::new(Maker));
    session
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{e}"));
    session
        .approve_domain("tormach.com")
        .unwrap_or_else(|e| panic!("{e}"));
    session
        .allow_domain("other.example")
        .unwrap_or_else(|e| panic!("{e}"));
    let ask = json!({"domain": "other.example", "page_url": "https://other.example/m"});
    assert!(call(&app, "search_assets", ask).is_err());
    call(
        &app,
        "request_purchase",
        json!({"name": "1100M model", "price_cents": 2_500, "seller": "Example Models",
               "license": "Commercial, single user", "url": "https://tormach.com/store/1100m"}),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let out = call(
        &app,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": "https://tormach.com/m.step"}),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(out["status"], "pending_confirmation");
    (ctx, app)
}

#[test]
fn the_project_tab_counts_what_waits_and_opens_the_library() {
    let (ctx, mut app) = waiting("library-count");
    let text = shown(&ctx, &mut app);
    assert!(
        has(&text, "Assets and spending (3 waiting for you)"),
        "{text:?}"
    );
    assert!(has(&text, "Open library…"), "{text:?}");
    // The lists are not in the panel any more.
    for label in ["Decline purchase", "Reject download", "Set cap"] {
        assert!(!has(&text, label), "{label}: {text:?}");
    }
    click_on(&ctx, &mut app, "Open library…");
    assert!(app.import_ui.library.open);
    let text = shown(&ctx, &mut app);
    for label in [
        "Library",
        "Waiting for you (3)",
        "Models",
        "Materials",
        "Rules",
    ] {
        assert!(has(&text, label), "{label}: {text:?}");
    }
}

#[test]
fn what_waits_is_listed_with_its_decision_in_the_library() {
    let (ctx, mut app) = waiting("library-waiting");
    click_on(&ctx, &mut app, "Open library…");
    let text = shown(&ctx, &mut app);
    for label in [
        "Approve domain other.example",
        "Approve and open seller page",
        "Decline purchase",
        "Review…",
    ] {
        assert!(has(&text, label), "{label}: {text:?}");
    }
    click_on(&ctx, &mut app, "Decline purchase");
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    assert!(session.assets().purchases.is_empty());
    click_on(&ctx, &mut app, "Approve domain other.example");
    let text = shown(&ctx, &mut app);
    assert!(has(&text, "Waiting for you (1)"), "{text:?}");
}

#[test]
fn the_tabs_hold_the_models_the_materials_and_the_rules() {
    let (ctx, mut app) = waiting("library-tabs");
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Models");
    let text = shown(&ctx, &mut app);
    assert!(has(&text, "Import model file…"), "{text:?}");
    click_on(&ctx, &mut app, "Materials");
    let text = shown(&ctx, &mut app);
    assert!(has(&text, "Import texture folder…"), "{text:?}");
    click_on(&ctx, &mut app, "Rules");
    let text = shown(&ctx, &mut app);
    for label in ["Set cap", "Add domain", "Converter tools"] {
        assert!(has(&text, label), "{label}: {text:?}");
    }
    for label in TIER_LABELS {
        assert!(has(&text, label), "{label}: {text:?}");
    }
}

#[test]
fn the_library_opens_the_same_import_dialog_for_a_model_file() {
    let (ctx, mut app) = waiting("library-import");
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Models");
    click_on(&ctx, &mut app, "Import model file…");
    assert_eq!(app.import_ui.state, ImportState::Editing);
    assert!(app.equipment.import_model.is_some());
}

#[test]
fn a_waiting_download_is_reviewed_in_the_import_dialog_with_its_source_read_only() {
    let (ctx, mut app) = waiting("library-review");
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Review…");
    assert_eq!(app.import_ui.state, ImportState::Editing);
    let text = shown(&ctx, &mut app);
    for label in [
        "Add downloaded model",
        "From: https://tormach.com/m.step",
        "Accept into the library",
        "Reject download",
        "Cancel",
    ] {
        assert!(has(&text, label), "{label}: {text:?}");
    }
    // Without a declared size nothing is accepted; the error is at the field.
    click_on(&ctx, &mut app, "Accept into the library");
    let error = app.import_ui.field_error.as_ref();
    assert_eq!(error.map(|e| e.field), Some(Field::Width), "{error:?}");
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    assert!(session.assets().library.is_empty());
    assert_eq!(session.assets().fetches.len(), 1);
    assert_eq!(app.import_ui.state, ImportState::Editing);
    click_on(&ctx, &mut app, "Reject download");
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    assert!(session.assets().fetches.is_empty());
    assert_eq!(app.import_ui.state, ImportState::Closed);
}

#[test]
fn a_review_is_refused_while_a_proposal_is_pending() {
    let (ctx, mut app) = waiting("library-review-pending");
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Review…");
    app.propose_actions(
        "Test node",
        vec![archviz_core::Action::CreateNode(archviz_core::CreateNode {
            x: archviz_core::Length::from_nanometers(0),
            y: archviz_core::Length::from_nanometers(0),
        })],
    );
    assert!(app.pending.is_some());
    click_on(&ctx, &mut app, "Accept into the library");
    assert!(
        app.message.contains("Confirm or Discard"),
        "{}",
        app.message
    );
    assert_eq!(app.import_ui.state, ImportState::Editing);
}

/// Where each function of the built assets, material and import panels is
/// now, against docs/mockups/panel-inventory.md: the label to find, and what
/// to click first (the opener chain, in order).
struct Place {
    built: &'static str,
    path: Vec<&'static str>,
    label: &'static str,
}

fn at(built: &'static str, path: &[&'static str], label: &'static str) -> Place {
    Place {
        built,
        path: path.to_vec(),
        label,
    }
}

#[test]
fn every_function_of_the_built_assets_and_import_panels_is_reachable() {
    let [t0, t1, t2] = TIER_LABELS;
    let lib = "Open library…";
    let places = [
        at(
            "Assets and spending header",
            &[],
            "Assets and spending (3 waiting for you)",
        ),
        at("Count of what waits", &[lib], "Waiting for you (3)"),
        at(
            "Spending cap line",
            &[],
            "Spending cap $100.00, $0.00 used.",
        ),
        at("Approve domain", &[lib], "Approve domain other.example"),
        at("Download waiting: review", &[lib], "Review…"),
        at("Download waiting: reject", &[lib], "Reject"),
        at(
            "Download source",
            &[lib, "Review…"],
            "From: https://tormach.com/m.step",
        ),
        at(
            "Accept into the library",
            &[lib, "Review…"],
            "Accept into the library",
        ),
        at("Reject download", &[lib, "Review…"], "Reject download"),
        at("Purchase: approve", &[lib], "Approve and open seller page"),
        at("Purchase: decline", &[lib], "Decline purchase"),
        at("Set cap", &[lib, "Rules"], "Set cap"),
        at("Assistant tier 1", &[lib, "Rules"], t0),
        at("Assistant tier 2", &[lib, "Rules"], t1),
        at("Assistant tier 3", &[lib, "Rules"], t2),
        at("Add domain", &[lib, "Rules"], "Add domain"),
        at("Converter tools", &[lib, "Rules"], "Converter tools"),
        at("Library list", &[lib, "Models"], "Nothing here yet."),
        at("Import model file…", &[lib, "Models"], "Import model file…"),
        at(
            "Import model: Browse…",
            &[lib, "Models", "Import model file…"],
            "Browse…",
        ),
        at(
            "Import model: Import",
            &[lib, "Models", "Import model file…"],
            "Import model",
        ),
        at(
            "Import texture folder…",
            &[lib, "Materials"],
            "Import texture folder…",
        ),
        at(
            "Import texture: Import and use",
            &[lib, "Materials", "Import texture folder…"],
            "Import and use",
        ),
        at(
            "Import texture: Normal map",
            &[lib, "Materials", "Import texture folder…"],
            "Normal map",
        ),
    ];
    for place in places {
        let (ctx, mut app) = waiting("library-reach");
        for step in &place.path {
            click_on(&ctx, &mut app, step);
        }
        let text = shown(&ctx, &mut app);
        assert!(
            text.iter().any(|t| t == place.label),
            "{} is not reachable at {:?}: {text:?}",
            place.built,
            place.path
        );
    }
}

#[test]
fn the_library_list_says_fidelity_license_and_whether_it_is_packaged() {
    use archviz_cli::acquire::LibraryEntry;
    use archviz_core::{Asset, AssetKind, AssetProvenance, ContentHash, Fidelity, LicenseClass};
    let entry = |name: &str, may_package| LibraryEntry {
        name: name.to_string(),
        asset: Asset {
            content_hash: ContentHash::from_digest([1; 32]),
            source_url: None,
            license: "CC0 1.0".into(),
            fidelity: Fidelity::Library,
            converter_log: Vec::new(),
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package,
            provenance: AssetProvenance::default(),
            kind: AssetKind::Model,
            maps: Default::default(),
        },
        declared: [archviz_core::Length::from_nanometers(0); 3],
    };
    let packaged = ("a".to_string(), entry("Bench", Some(true)));
    let held = ("b".to_string(), entry("Stool", None));
    let ctx = context();
    let mut out = Vec::new();
    let mut output = ctx.run_ui(input(eframe::egui::Pos2::new(10.0, 10.0)), |ui| {
        list(ui, &[&packaged, &held], "test");
    });
    output.textures_delta.clear();
    for clipped in output.shapes {
        collect(&clipped.shape, &mut out);
    }
    let text: Vec<&str> = out.iter().map(|(t, _)| t.as_str()).collect();
    for want in [
        "Name",
        "Fidelity",
        "License",
        "In a delivered package",
        "Bench",
        "Library",
        "Public domain / CC0",
        "yes",
        "Stool",
        "unknown: exports as Proxy",
    ] {
        assert!(text.contains(&want), "{want}: {text:?}");
    }
}
