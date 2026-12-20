use super::*;

/// A new, empty project in a fresh folder, open in `app`.
pub(crate) fn fresh_project(app: &mut App, name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.opened(Session::create(&dir, "Shop", "Main", Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    dir
}

pub(crate) fn node_at(feet: i64) -> Action {
    Action::CreateNode(CreateNode {
        x: Length::from_nanometers(0),
        y: Length::from_nanometers(feet * 12 * 25_400_000),
    })
}

/// Proposes a node `feet` up the Y axis and confirms it in the review
/// panel; the echo the user confirmed.
pub(crate) fn commit_node(ctx: &Context, app: &mut App, feet: i64) -> Vec<String> {
    app.propose_actions("Node", vec![node_at(feet)]);
    let echo = app
        .pending
        .as_ref()
        .map(|(_, review)| review.echo.clone())
        .unwrap_or_else(|| panic!("{}", app.status()));
    assert!(!click_on(ctx, app, "Confirm"));
    assert!(app.pending.is_none(), "{}", app.status());
    echo
}

/// Shows the Constraints tab with its long Required parameters list
/// closed, so the sections under it are on screen (T-333c).
pub(crate) fn constraints_tab(ctx: &Context, app: &mut App) {
    app.panel.tab = crate::statechart::Tab::Constraints;
    let drawn = texts(ctx, app);
    if let Some((title, _)) = drawn
        .iter()
        .find(|(t, _)| t.starts_with("Required parameters ("))
    {
        click_on(ctx, app, &title.clone());
    }
}

/// Shows `tab` and opens its closed header `title` (T-333c).
pub(crate) fn open_section(ctx: &Context, app: &mut App, tab: crate::statechart::Tab, title: &str) {
    app.panel.tab = tab;
    click_on(ctx, app, title);
}

pub(crate) fn version(app: &App) -> u64 {
    app.session.as_ref().map_or(0, Session::version)
}

/// The shop, open in the app and drawn.
pub(crate) fn shop_app(tag: &str) -> (Context, App, archviz_core::Document) {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    // A test that wants the wait of T-324 sets it; the rest do not stand
    // and wait for a user who is not there.
    if let Some(session) = &app.session {
        let _ = session.set_confirm_wait(std::time::Duration::ZERO);
    }
    let _ = texts(&ctx, &mut app);
    (ctx, app, doc)
}

/// A project built from an evaluation scene's script, open in the app and
/// drawn.
pub(crate) fn scene_app(tag: &str, script: &str) -> (Context, App, archviz_core::Document) {
    let dir = std::env::temp_dir().join(format!("archviz-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for line in script.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
        let args = [sub.to_string(), dir.display().to_string()];
        let (out, status) = archviz_cli::run(&args, json, &mut crate::session::System);
        assert_eq!(status, 0, "{sub}: {out}");
    }
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    let doc = document(&app);
    (ctx, app, doc)
}

pub(crate) fn wall_id(doc: &archviz_core::Document, label: &str) -> Uuid {
    doc.walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{label}"))
}

/// The right face of `label` moved by `feet` along its axis.
pub(crate) fn move_right_face(doc: &archviz_core::Document, label: &str, feet: i64) -> Action {
    let wall = wall_id(doc, label);
    Action::MoveWall(archviz_core::MoveWall {
        wall,
        reference: archviz_core::Reference::WallFace {
            wall,
            side: archviz_core::WallSide::Right,
            boundary: 0,
        },
        motion: archviz_core::Motion::Delta {
            delta: Length::from_nanometers(feet * 304_800_000),
            source: None,
        },
        edit: None,
        absorb: Vec::new(),
    })
}

/// Ticks Accept on every violation the review lists.
pub(crate) fn accept_all(app: &mut App) {
    let keys: Vec<_> = review_of(app)
        .marks
        .iter()
        .filter(|m| !m.accepted)
        .map(|m| m.key.clone())
        .collect();
    for key in keys {
        app.choose(&Choice::Accept { key, on: true });
    }
}

pub(crate) fn review_of(app: &App) -> &Review {
    &app.pending
        .as_ref()
        .unwrap_or_else(|| panic!("no review: {}", app.message))
        .1
}

/// The value of the Distance or Fixed constraint `id`.
pub(crate) fn constraint_value(doc: &archviz_core::Document, id: Uuid) -> i64 {
    match doc.constraints.get(&id).map(|c| &c.kind) {
        Some(
            archviz_core::ConstraintKind::Distance { value, .. }
            | archviz_core::ConstraintKind::Fixed { value, .. },
        ) => value.nanometers(),
        other => panic!("{id}: {other:?}"),
    }
}

pub(crate) const FT: i64 = 304_800_000;

pub(crate) const INCH: i64 = 25_400_000;

pub(crate) fn distance_value(doc: &archviz_core::Document, nm: i64) -> Uuid {
    doc.constraints
        .iter()
        .find(|(_, c)| {
            matches!(&c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                if value.nanometers() == nm)
        })
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("a distance of {nm} nm"))
}

pub(crate) fn doc_of(app: &App) -> archviz_core::Document {
    app.session
        .as_ref()
        .unwrap_or_else(|| panic!("a project"))
        .document()
}

/// The scene the app drew last, for tests.
pub(crate) fn scene_of(app: &App) -> &Scene {
    match &app.scene {
        Some((_, Ok(scene))) => scene,
        _ => panic!("no scene"),
    }
}

/// Where a click on `host` at `at` along it lands: on its centerline.
pub(crate) fn centerline(doc: &archviz_core::Document, host: Uuid, at: i64) -> (i64, i64) {
    let wall = &doc.walls[&host];
    let node = &doc.nodes[&wall.node_a];
    match scene::along(wall.direction) {
        Axis::X => (at, node.y.nanometers()),
        Axis::Y => (node.x.nanometers(), at),
    }
}
