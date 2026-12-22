//! T-562: "Offer color temperatures" on the Inspect tab of a light fixture,
//! for the fixtures that change together with it.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::SIZE;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Action;
use archviz_core::CreateElementType;
use archviz_core::DeclaredDimensions;
use archviz_core::Length;
use archviz_core::Light;
use archviz_core::LightKind;
use archviz_core::PlaceOccurrence;
use archviz_core::Placement;
use archviz_core::QuarterTurns;
use archviz_core::Source;
use archviz_core::Sourced;
use archviz_core::Uuid;
use archviz_core::VariantKind;
use archviz_core::color_temperature_kelvin;
use eframe::egui;

fn said<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn inches(v: i64) -> Length {
    Length::from_nanometers(v * INCH)
}

/// The shop with two 3000 K lights of one type in its first room, the first
/// of them selected.
fn two_lights(name: &str) -> (egui::Context, App, [Uuid; 2]) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let doc = document(&app);
    let Some(space) = doc.spaces.values().next() else {
        panic!("the shop has no room");
    };
    let middle = |of: fn(&archviz_core::Point) -> i64| {
        let all = space.boundary.iter().map(of);
        let (min, max) = (all.clone().min(), all.max());
        (min.unwrap_or_default() + max.unwrap_or_default()) / 2
    };
    let (x, y) = (middle(|p| p.x.nanometers()), middle(|p| p.y.nanometers()));
    let storey = space.storey;
    app.propose_actions(
        "Type",
        vec![Action::CreateElementType(CreateElementType {
            name: "Can".into(),
            declared_dimensions: DeclaredDimensions {
                width: inches(7),
                depth: inches(7),
                height: inches(4),
                authority: archviz_core::Authority::ProposedDefault,
            },
            fidelity: None,
            properties: Default::default(),
            source: "test".into(),
            license: "test".into(),
        })],
    );
    confirm_offscreen(&mut app);
    let kind = document(&app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == "Can")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{}", app.message));
    let place = |x: i64| {
        Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type: kind,
            placement: Placement::CeilingMounted {
                x: said(Length::from_nanometers(x)),
                y: said(Length::from_nanometers(y)),
                rotation: QuarterTurns::default(),
            },
            clearance: None,
            fixed: false,
            overlap_allowed: true,
            light: Some(Light {
                kind: LightKind::Spot,
                lumens: said(800),
                kelvin: said(3000),
                cone: None,
                ies: None,
            }),
        })
    };
    app.propose_actions("Lights", vec![place(x - 12 * INCH), place(x + 12 * INCH)]);
    confirm_offscreen(&mut app);
    let ids: Vec<Uuid> = document(&app)
        .occurrences
        .iter()
        .filter(|(_, o)| o.element_type == kind)
        .map(|(id, _)| *id)
        .collect();
    let [a, b] = ids[..] else {
        panic!("{}", app.message);
    };
    app.plan.selected = Some(Entity::Occurrence(a));
    (ctx, app, [a, b])
}

/// (owner, offered kelvins, shown kelvin) of every color temperature slot.
fn slots(app: &App) -> Vec<(Uuid, Vec<u32>, u32)> {
    let mut out: Vec<(Uuid, Vec<u32>, u32)> = document(app)
        .variant_slots
        .values()
        .filter(|s| s.kind == VariantKind::ColorTemperature)
        .map(|s| {
            let kelvins = s
                .options
                .iter()
                .filter_map(|o| color_temperature_kelvin(*o));
            let shown = color_temperature_kelvin(s.selected).unwrap_or_default();
            (s.owner, kelvins.collect(), shown)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn the_toggle_covers_both_lights_and_the_options_are_edited() {
    let (ctx, mut app, [a, b]) = two_lights("ct-toggle");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(drawn.iter().any(|(t, _)| t == "Offer color temperatures"));
    assert!(!drawn.iter().any(|(t, _)| t == "2700 K"), "not offered yet");

    click_on(&ctx, &mut app, "Offer color temperatures");
    let (echo, ..) = under_review(&app);
    let offers = echo
        .iter()
        .filter(|l| l.starts_with("Offer color temperatures 2700 K, 3000 K, 3500 K"))
        .count();
    assert_eq!(offers, 2, "{echo:?}");
    confirm_offscreen(&mut app);
    let all = vec![2700, 3000, 3500, 4000, 5000];
    let mut both = vec![(a, all.clone(), 3000), (b, all, 3000)];
    both.sort();
    assert_eq!(slots(&app), both);

    click_on(&ctx, &mut app, "3000 K");
    confirm_offscreen(&mut app);
    // What was shown is gone: each shows the nearest value left, the lower.
    let fewer = vec![2700, 3500, 4000, 5000];
    let mut both = vec![(a, fewer.clone(), 2700), (b, fewer, 2700)];
    both.sort();
    assert_eq!(slots(&app), both);

    click_on(&ctx, &mut app, "Offer color temperatures");
    confirm_offscreen(&mut app);
    assert_eq!(slots(&app), Vec::new());
}

#[test]
fn an_item_without_a_light_offers_no_color_temperature() {
    let (ctx, mut app) = open_shop("ct-none");
    texts_in(&ctx, &mut app, SIZE);
    let id = document(&app)
        .occurrences
        .iter()
        .find(|(_, o)| o.light.is_none())
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the shop has no unlit item"));
    app.plan.selected = Some(Entity::Occurrence(id));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(drawn.iter().any(|(t, _)| t == "Geometry"), "{drawn:?}");
    assert!(!drawn.iter().any(|(t, _)| t == "Offer color temperatures"));
}
