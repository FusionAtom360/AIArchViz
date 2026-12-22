//! T-571, tested through the app: a fixed library on the shop, each filter,
//! sort and action, and removal through the review panel.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use archviz_core::{
    Action, Asset, AssetKind, AssetProvenance, Authority, AutoCommit, ColorSpace, ContentHash,
    DeclaredDimensions, Document, Fidelity, Finishes, ImportMaterial, ImportModel, Length,
    LicenseClass, MapKind, PlaceOccurrence, Placement, QuarterTurns, SetSpace, Source, Sourced,
    TextureMap, TileSize, Uuid, material_category, texture_set_hash,
};
use eframe::egui::{Context, Rect};

use super::Layout;
use super::items::{Key, Section, Size};
use crate::App;
use crate::scene::Entity;
use crate::statechart::{ImportState, Tab};
use crate::test_support::*;

const IN: i64 = 25_400_000;

/// The names of the fixed library's materials and models.
const MINE: [&str; 6] = ["Ash", "Brick", "Cork", "Dune paint", "Elm bench", "Fir saw"];

fn len(inches: i64) -> Length {
    Length::from_nanometers(inches * IN)
}

fn square(inches: i64, authority: Authority) -> TileSize {
    TileSize::square(len(inches), authority)
}

fn asset(
    seed: u8,
    kind: AssetKind,
    fidelity: Fidelity,
    class: LicenseClass,
    may: Option<bool>,
) -> Asset {
    let maps = if kind == AssetKind::TextureSet {
        BTreeMap::from([(
            MapKind::BaseColor,
            TextureMap {
                content_hash: ContentHash::from_digest([seed; 32]),
                width_px: 4,
                height_px: 4,
                color_space: ColorSpace::Srgb,
            },
        )])
    } else {
        BTreeMap::new()
    };
    let content_hash = if kind == AssetKind::TextureSet {
        texture_set_hash(&maps)
    } else {
        ContentHash::from_digest([seed; 32])
    };
    Asset {
        content_hash,
        source_url: Some(format!("https://example.com/{seed}")),
        license: format!("License {seed}"),
        fidelity,
        converter_log: vec![format!("source note: fixture {seed}")],
        license_class: class,
        license_override_note: None,
        may_package: may,
        provenance: AssetProvenance::default(),
        kind,
        maps,
    }
}

fn textured(name: &str, tile: TileSize, asset: Asset, category: Option<&str>) -> Action {
    Action::ImportMaterial(Box::new(ImportMaterial {
        name: name.into(),
        tile_size: tile,
        asset,
        base_color: [150, 100, 60],
        category: category.map(String::from),
    }))
}

fn proxy(name: &str, tile: Option<TileSize>, category: Option<&str>) -> Action {
    let properties = category
        .map(|c| {
            (
                "category".to_string(),
                archviz_core::PropertyValue::String(c.to_string()),
            )
        })
        .into_iter()
        .collect();
    Action::CreateMaterial(archviz_core::CreateMaterial {
        name: name.into(),
        tile_size: tile,
        proxy: None,
        properties,
    })
}

fn model(name: &str, size: [i64; 3], asset: Asset) -> Action {
    Action::ImportModel(Box::new(ImportModel {
        name: name.into(),
        declared_dimensions: DeclaredDimensions {
            width: len(size[0]),
            depth: len(size[1]),
            height: len(size[2]),
            authority: Authority::ManufacturerSpec,
        },
        source: "maker catalog".into(),
        asset,
    }))
}

fn commit(app: &App, action: Action) {
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
    let confirmed = crate::session::confirmed(session, pending);
    session.commit(&confirmed).unwrap_or_else(|e| panic!("{e}"));
}

fn doc(app: &App) -> Document {
    app.session
        .as_ref()
        .unwrap_or_else(|| panic!("open"))
        .document()
}

fn material(app: &App, name: &str) -> Uuid {
    doc(app)
        .materials
        .iter()
        .find(|(_, m)| m.name == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no material {name}"))
}

/// The shop with the fixed library, its window open. Ash and Dune paint are
/// on a room, Elm bench is placed; Brick, Cork and Fir saw are unused.
fn library(tag: &str) -> (Context, App) {
    let (ctx, mut app, _) = shop_app(tag);
    use AssetKind::{Model, TextureSet};
    use LicenseClass::{Attribution, Commercial, PublicDomainCc0, Restricted};
    for action in [
        textured(
            "Ash",
            square(24, Authority::ManufacturerSpec),
            asset(
                1,
                TextureSet,
                Fidelity::Library,
                PublicDomainCc0,
                Some(true),
            ),
            Some("wood"),
        ),
        textured(
            "Brick",
            square(8, Authority::MeasuredWithTolerance),
            asset(2, TextureSet, Fidelity::Exact, Commercial, Some(false)),
            None,
        ),
        proxy("Cork", Some(square(48, Authority::ProposedDefault)), None),
        proxy("Dune paint", None, Some("paint")),
        model(
            "Elm bench",
            [48, 24, 36],
            asset(5, Model, Fidelity::Library, Attribution, Some(true)),
        ),
        model(
            "Fir saw",
            [72, 48, 60],
            asset(6, Model, Fidelity::Exact, Restricted, None),
        ),
    ] {
        commit(&app, action);
    }
    let d = doc(&app);
    let (space, _) = d.spaces.iter().next().unwrap_or_else(|| panic!("a space"));
    commit(
        &app,
        Action::SetSpace(SetSpace {
            space: *space,
            name: None,
            seed: None,
            finishes: Some(Finishes {
                floor: Some(material(&app, "Ash")),
                walls: Some(material(&app, "Dune paint")),
                ceiling: None,
            }),
        }),
    );
    let bench = d_type(&app, "Elm bench");
    let storey = *d.storeys.keys().next().unwrap_or_else(|| panic!("storey"));
    let at = |v| Sourced {
        value: len(v),
        source: Source::UserStated,
    };
    commit(
        &app,
        Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type: bench,
            placement: Placement::Floor {
                // Far off the plan's view, so only the window draws its
                // name.
                x: at(60_000),
                y: at(60),
                rotation: QuarterTurns::default(),
                elevation: at(0),
            },
            clearance: None,
            fixed: false,
            overlap_allowed: true,
            light: None,
        }),
    );
    app.import_ui.library.open = true;
    let _ = texts(&ctx, &mut app);
    (ctx, app)
}

fn d_type(app: &App, name: &str) -> Uuid {
    doc(app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no type {name}"))
}

fn shown(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

fn has(ctx: &Context, app: &mut App, label: &str) -> bool {
    shown(ctx, app).iter().any(|t| t == label)
}

/// Which of the fixed library's names are drawn, in reading order.
fn listed(ctx: &Context, app: &mut App) -> Vec<String> {
    let mut found: Vec<(String, Rect)> = texts(ctx, app)
        .into_iter()
        .filter(|(t, _)| MINE.contains(&t.as_str()))
        .collect();
    found.sort_by(|a, b| {
        (a.1.min.y / 20.0)
            .floor()
            .total_cmp(&(b.1.min.y / 20.0).floor())
            .then(a.1.min.x.total_cmp(&b.1.min.x))
    });
    found.into_iter().map(|(t, _)| t).collect()
}

/// Opens the drop-down reading `closed` and picks `option` in it.
fn pick(ctx: &Context, app: &mut App, closed: &str, option: &str) {
    click_on(ctx, app, closed);
    click_last(ctx, app, option);
}

#[test]
fn the_tabs_list_materials_models_and_textures() {
    let (ctx, mut app) = library("browser-tabs");
    assert_eq!(
        listed(&ctx, &mut app),
        ["Ash", "Brick", "Cork", "Dune paint"]
    );
    click_on(&ctx, &mut app, "Models");
    assert_eq!(listed(&ctx, &mut app), ["Elm bench", "Fir saw"]);
    click_on(&ctx, &mut app, "Textures");
    assert_eq!(listed(&ctx, &mut app), ["Ash", "Brick"]);
}

#[test]
fn the_search_box_narrows_by_name_or_category() {
    let (ctx, mut app) = library("browser-search");
    for (typed, want) in [("bri", vec!["Brick"]), ("WOOD", vec!["Ash"])] {
        app.browser.query.search.clear();
        click_on(&ctx, &mut app, "Search");
        let _ = shapes_after(
            &ctx,
            &mut app,
            eframe::egui::Pos2::new(1200.0, 600.0),
            vec![eframe::egui::Event::Text(typed.to_string())],
        );
        assert_eq!(app.browser.query.search, typed);
        assert_eq!(listed(&ctx, &mut app), want, "{typed}");
    }
}

#[test]
fn each_filter_narrows_the_materials() {
    let cases: [(&str, &str, &[&str]); 12] = [
        ("Fidelity: Any", "Exact", &["Brick"]),
        ("Fidelity: Any", "Proxy", &["Cork", "Dune paint"]),
        ("License: Any", "Commercial (purchased)", &["Brick"]),
        (
            "License: Any",
            "No license (Proxy)",
            &["Cork", "Dune paint"],
        ),
        ("Packaging: Any", "May not be packaged", &["Brick"]),
        (
            "Packaging: Any",
            "May be packaged",
            &["Ash", "Cork", "Dune paint"],
        ),
        ("Use: Any", "Used in this project", &["Ash", "Dune paint"]),
        ("Use: Any", "Unused", &["Brick", "Cork"]),
        ("Tile size: Any", "Known", &["Ash", "Brick"]),
        (
            "Tile size: Any",
            "Proposed or not set",
            &["Cork", "Dune paint"],
        ),
        ("Category: Any", "wood", &["Ash"]),
        ("Category: Any", "Uncategorized", &["Brick", "Cork"]),
    ];
    let (ctx, mut app) = library("browser-filters");
    for (closed, option, want) in cases {
        app.browser.query = Default::default();
        pick(&ctx, &mut app, closed, option);
        assert_eq!(listed(&ctx, &mut app), want, "{closed} {option}");
    }
}

#[test]
fn the_filters_narrow_the_models_too() {
    let (ctx, mut app) = library("browser-model-filters");
    click_on(&ctx, &mut app, "Models");
    for (closed, option, want) in [
        ("Fidelity: Any", "Exact", "Fir saw"),
        ("License: Any", "Attribution", "Elm bench"),
        ("Packaging: Any", "Packaging unknown", "Fir saw"),
        ("Use: Any", "Unused", "Fir saw"),
    ] {
        app.browser.query = Default::default();
        pick(&ctx, &mut app, closed, option);
        assert_eq!(listed(&ctx, &mut app), [want], "{closed} {option}");
    }
    // A model has no tile size and no category to filter by.
    assert!(!has(&ctx, &mut app, "Tile size: Any"));
    assert!(!has(&ctx, &mut app, "Category: Any"));
}

#[test]
fn the_sort_orders_by_name_recent_use_or_size() {
    let (ctx, mut app) = library("browser-sort");
    assert_eq!(
        listed(&ctx, &mut app),
        ["Ash", "Brick", "Cork", "Dune paint"]
    );
    // Ash and Dune paint went on the room last. Brick's import named its
    // texture; nothing has named Cork since it was made, so it is last.
    pick(&ctx, &mut app, "Sort: Name", "Recently used");
    assert_eq!(
        listed(&ctx, &mut app),
        ["Ash", "Dune paint", "Brick", "Cork"]
    );
    // By tile area; no tile comes last.
    pick(&ctx, &mut app, "Sort: Recently used", "Size, largest first");
    assert_eq!(
        listed(&ctx, &mut app),
        ["Cork", "Ash", "Brick", "Dune paint"]
    );
    click_on(&ctx, &mut app, "Models");
    assert_eq!(listed(&ctx, &mut app), ["Fir saw", "Elm bench"]);
    pick(&ctx, &mut app, "Sort: Size, largest first", "Recently used");
    assert_eq!(listed(&ctx, &mut app), ["Elm bench", "Fir saw"]);
}

#[test]
fn the_three_grid_sizes_and_the_list_show_the_same_items() {
    let (ctx, mut app) = library("browser-layouts");
    let width = |ctx: &Context, app: &mut App| {
        let drawn = texts(ctx, app);
        let x = |name: &str| {
            drawn
                .iter()
                .find(|(t, _)| t == name)
                .map(|(_, r)| r.center().x)
                .unwrap_or_else(|| panic!("{name}"))
        };
        x("Brick") - x("Ash")
    };
    let mut steps = Vec::new();
    for (button, layout) in [
        ("Small", Layout::Small),
        ("Medium", Layout::Medium),
        ("Large", Layout::Large),
    ] {
        click_on(&ctx, &mut app, button);
        assert_eq!(app.browser.layout, layout);
        assert_eq!(
            listed(&ctx, &mut app),
            ["Ash", "Brick", "Cork", "Dune paint"]
        );
        steps.push(width(&ctx, &mut app));
    }
    assert!(steps[0] < steps[1] && steps[1] < steps[2], "{steps:?}");
    click_on(&ctx, &mut app, "List");
    assert_eq!(
        listed(&ctx, &mut app),
        ["Ash", "Brick", "Cork", "Dune paint"]
    );
    for column in [
        "Name",
        "Category",
        "In a delivered package",
        "Used",
        "no: exports as Proxy",
        "wood",
    ] {
        assert!(has(&ctx, &mut app, column), "{column}");
    }
    click_on(&ctx, &mut app, "Models");
    for value in ["unknown: exports as Proxy", "Restricted", "yes"] {
        assert!(has(&ctx, &mut app, value), "{value}");
    }
}

#[test]
fn the_detail_pane_says_what_an_item_is_and_where_it_is_from() {
    let (ctx, mut app) = library("browser-detail");
    click_on(&ctx, &mut app, "Ash");
    for line in [
        "Category: wood",
        "Tile size 2'-0\" by 2'-0\"",
        "Size from: published by the maker",
        "Fidelity: Library",
        "License: License 1 (Public domain / CC0)",
        "In a delivered package: yes",
        "Source URL: https://example.com/1",
        "source note: fixture 1",
        "Used by (1)",
    ] {
        assert!(
            has(&ctx, &mut app, line),
            "{line}: {:?}",
            shown(&ctx, &mut app)
        );
    }
    click_on(&ctx, &mut app, "Models");
    click_on(&ctx, &mut app, "Elm bench");
    for line in [
        "Declared size 4'-0\" wide, 2'-0\" deep, 3'-0\" high",
        "Size from: published by the maker, maker catalog",
        "Used by (1)",
    ] {
        assert!(
            has(&ctx, &mut app, line),
            "{line}: {:?}",
            shown(&ctx, &mut app)
        );
    }
}

#[test]
fn select_on_a_user_selects_it_and_closes_the_window() {
    let (ctx, mut app) = library("browser-select");
    // As a Constraints row does (T-333f), from the Constraints tab the
    // selection opens the Inspect tab.
    app.panel.tab = Tab::Constraints;
    click_on(&ctx, &mut app, "Ash");
    click_last(&ctx, &mut app, "Select");
    assert!(
        matches!(app.plan.selected, Some(Entity::Space(_))),
        "{:?}",
        app.plan.selected
    );
    assert!(!app.import_ui.library.open);
    assert_eq!(app.panel.tab, Tab::Inspect);
}

mod actions;
