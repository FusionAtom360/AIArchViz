use super::*;

/// The shop wall labeled `label`, as the plan draws it.
pub(crate) fn wall_shape(app: &App, label: &str) -> crate::scene::WallShape {
    match &app.scene {
        Some((_, Ok(scene))) => scene
            .walls
            .iter()
            .find(|w| w.label == label)
            .cloned()
            .unwrap_or_else(|| panic!("{label}")),
        _ => panic!("no scene"),
    }
}

pub(crate) fn document(app: &App) -> archviz_core::Document {
    app.session
        .as_ref()
        .map(Session::document)
        .unwrap_or_else(|| panic!("open"))
}

/// Where a wall's node lies after a split: (end, other) nodes of the
/// kept wall, as world points.
pub(crate) fn kept_ends(doc: &archviz_core::Document, wall: Uuid) -> [(i64, i64); 2] {
    let w = doc.walls.get(&wall).unwrap_or_else(|| panic!("wall"));
    [w.node_a, w.node_b].map(|n| {
        let n = doc.nodes.get(&n).unwrap_or_else(|| panic!("node"));
        (n.x.nanometers(), n.y.nanometers())
    })
}

/// The split point a click at `fraction` of the way along `wall`, plus
/// a fraction of a pixel, gives: it is shown under the pointer, and the
/// click fills the offset box with it.
pub(crate) fn click_split_point(
    ctx: &Context,
    app: &mut App,
    wall: &crate::scene::WallShape,
    fraction: (i64, i64),
    nudge: egui::Vec2,
) -> split::SplitPoint {
    let [a, b] = wall.ends;
    let world = (
        a.0 + (b.0 - a.0) / fraction.1 * fraction.0,
        a.1 + (b.1 - a.1) / fraction.1 * fraction.0,
    );
    let at = app
        .plan
        .screen_of(world)
        .unwrap_or_else(|| panic!("no view"))
        + nudge;
    shapes_after(ctx, app, at, Vec::new());
    let hover = app
        .plan
        .split_hover
        .unwrap_or_else(|| panic!("no split point under {at:?}"));
    assert_eq!(hover.offset.nanometers() % archviz_core::GRID_NM, 0);
    let shown = format_length(hover.offset);
    assert!(
        app.status()
            .contains(&format!("split at {shown} from node at")),
        "{}",
        app.status()
    );
    click_at(ctx, app, at);
    let (point, text) = app.split.clone().unwrap_or_else(|| panic!("no offset box"));
    assert_eq!(point, hover, "the click splits where the pointer showed");
    assert_eq!(text, shown, "the box is filled with the shown offset");
    point
}

/// Checks that the wall `id` now runs from its `from` end to a node
/// exactly `offset` from that end, toward where its far end was.
pub(crate) fn assert_split_at(
    before: &archviz_core::Document,
    after: &archviz_core::Document,
    id: Uuid,
    from: archviz_core::WallEnd,
    offset: Length,
) {
    let [a, b] = kept_ends(before, id);
    let (end, far) = match from {
        archviz_core::WallEnd::NodeA => (a, b),
        archviz_core::WallEnd::NodeB => (b, a),
    };
    let d = offset.nanometers();
    let toward = |e: i64, f: i64| e + (f - e).signum() * d;
    let want = (toward(end.0, far.0), toward(end.1, far.1));
    let [na, nb] = kept_ends(after, id);
    let (kept_end, cut) = match from {
        archviz_core::WallEnd::NodeA => (na, nb),
        archviz_core::WallEnd::NodeB => (nb, na),
    };
    assert_eq!(kept_end, end, "the chosen end stays");
    assert_eq!(cut, want, "the new node lies exactly at the offset");
    assert_eq!(after.walls.len(), before.walls.len() + 1);
}

/// The labels of every other wall core accepts MergeWalls with `wall`
/// for, trying every wall of the document.
pub(crate) fn core_merges(doc: &archviz_core::Document, wall: Uuid) -> Vec<String> {
    let mut out: Vec<String> = doc
        .walls
        .iter()
        .filter(|(other, _)| **other != wall)
        .filter(|(other, _)| {
            let action = Action::MergeWalls(MergeWalls {
                walls: [wall, **other],
            });
            propose_locally(doc, wall, "test", action).is_ok()
        })
        .map(|(_, w)| w.label.to_string())
        .collect();
    out.sort();
    out
}

/// The Merge buttons drawn for the selected wall, by label.
pub(crate) fn merge_buttons(ctx: &Context, app: &mut App, wall: Uuid) -> Vec<String> {
    app.plan.selected = Some(Entity::Wall(wall));
    let mut out: Vec<String> = texts(ctx, app)
        .into_iter()
        .filter_map(|(t, _)| t.strip_prefix("Merge with ").map(str::to_string))
        .collect();
    out.sort();
    out
}

/// The quarter turns stored for occurrence `id`.
pub(crate) fn floor_rotation(doc: &archviz_core::Document, id: Uuid) -> Option<u8> {
    match doc.occurrences.get(&id)?.placement {
        archviz_core::Placement::Floor { rotation, .. } => Some(rotation.turns()),
        _ => None,
    }
}

/// A key press with Ctrl (and Shift when `shift`).
pub(crate) fn ctrl(key: egui::Key, shift: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            shift,
            ..egui::Modifiers::default()
        },
    }
}
