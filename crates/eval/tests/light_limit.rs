//! T-650 on the shop's main room (REVIEW-5 H-5): the refusal at 1/16 in,
//! and the time a grid at the limit takes. The times are asserted in a
//! release build only: `cargo test --release -p archviz-eval --test it
//! light_limit -- --nocapture`.

use std::time::{Duration, Instant};

use archviz_core::{Command, MAX_GRID_LIGHTS, ProposedAction, commit, propose};
use archviz_eval::Scene;
use serde_json::{Value, json};

const SIXTEENTH: i64 = 1_587_500;

fn command(n: u32, kind: &str, args: Value) -> Command {
    serde_json::from_value(json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": kind, "args": args
    }))
    .unwrap_or_else(|e| panic!("{e}"))
}

fn action(commands: Vec<Command>) -> ProposedAction {
    ProposedAction::Commands { commands }
}

/// The shop with a small light type, and the command that makes a grid of it
/// in the main room at a spacing.
fn shop() -> (Scene, impl Fn(i64) -> Command) {
    let mut scene = Scene::named("shop").unwrap_or_else(|e| panic!("{e:?}"));
    let make = command(
        650,
        "create_element_type",
        json!({"name": "Puck", "source": "test", "license": "n/a", "fidelity": null,
            "properties": {}, "declared_dimensions": {"width": SIXTEENTH,
            "depth": SIXTEENTH, "height": SIXTEENTH, "authority": "user_stated_exact"}}),
    );
    let proposal = propose(&scene.history, &action(vec![make])).unwrap_or_else(|e| panic!("{e:?}"));
    commit(&mut scene.history, &proposal, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
    let doc = scene.history.document();
    let room = doc
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Shop")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no Shop"));
    let puck = doc
        .element_types
        .iter()
        .find(|(_, t)| t.name == "Puck")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no type"));
    let grid = move |spacing: i64| {
        command(
            651,
            "apply_operator",
            json!({"operator": "ceiling_light_grid", "version": 2, "targets": [room],
                "parameters": {"fixture": {"string": puck.to_string()},
                "spacing_x": {"length": spacing}, "spacing_y": {"length": spacing}}}),
        )
    };
    (scene, grid)
}

#[test]
fn a_sixteenth_of_an_inch_on_the_main_room_is_refused_at_once() {
    let (scene, grid) = shop();
    let request = action(vec![grid(SIXTEENTH)]);
    let start = Instant::now();
    let refused = propose(&scene.history, &request);
    let took = start.elapsed();
    let why = match refused {
        Ok(_) => panic!("proposed"),
        Err(e) => e.to_string(),
    };
    println!("refused in {took:?}: {why}");
    assert!(why.contains("the limit is 1000"), "{why}");
    // Within the context budget (9.8).
    assert!(why.len() <= 8 * 1024, "{}", why.len());
    if !cfg!(debug_assertions) {
        assert!(took < Duration::from_millis(50), "{took:?}");
    }
}

/// The measurement DEC-306 quotes.
#[test]
#[ignore = "measurement; run it in release, alone"]
fn a_grid_at_the_limit_is_timed() {
    let (mut scene, grid) = shop();
    let spacing = (1..10_000)
        .map(|k| k * SIXTEENTH)
        .find(|s| propose(&scene.history, &action(vec![grid(*s)])).is_ok())
        .unwrap_or_else(|| panic!("nothing fits"));
    let request = action(vec![grid(spacing)]);
    let start = Instant::now();
    let proposal = propose(&scene.history, &request).unwrap_or_else(|e| panic!("{e:?}"));
    let proposing = start.elapsed();
    let start = Instant::now();
    commit(&mut scene.history, &proposal, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
    let committing = start.elapsed();
    let lights = scene
        .history
        .document()
        .occurrences
        .values()
        .filter(|o| o.light.is_some())
        .count();
    let diff = serde_json::to_string(&proposal.diff).map_or(0, |t| t.len());
    assert!(lights <= MAX_GRID_LIGHTS as usize);
    println!(
        "{lights} lights at {spacing} nm: propose {proposing:?}, commit {committing:?}, \
         diff {diff} bytes, violations {}",
        proposal.violations.len()
    );
}
