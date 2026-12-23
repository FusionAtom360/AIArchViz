//! The document a material choice would give, for the 3D view (T-572): core
//! applies the same actions a click would propose to a copy, as a commit
//! does. Nothing is proposed or stored, and the app computes no geometry.

use archviz_core::{
    Action, Command, Document, Event, History, LogEntry, SetWallLayers, Uuid, VariantKind, WallSide,
};

/// The faces of the wall that `action`'s layers give another material; no
/// face is the whole of a slot from before faces.
fn repainted(document: &Document, action: &SetWallLayers) -> Vec<Option<WallSide>> {
    let old = document
        .walls
        .get(&action.wall)
        .and_then(|w| document.layer_sets.get(&w.layer_set))
        .map_or(&[][..], |s| &s.layers[..]);
    let mut out = vec![None];
    if old.first().map(|l| l.material) != action.layers.first().map(|l| l.material) {
        out.push(Some(WallSide::Left));
    }
    if old.last().map(|l| l.material) != action.layers.last().map(|l| l.material) {
        out.push(Some(WallSide::Right));
    }
    out
}

/// `document` after `actions`, or None when core refuses them. A material
/// variant slot of what the actions paint is left out, or its selected option
/// would hide the choice (DEC-82); of a wall, the face they paint.
pub(crate) fn after(document: &Document, actions: &[Action]) -> Option<Document> {
    let mut start = document.clone();
    for action in actions {
        let (owner, faces) = match action {
            Action::SetWallLayers(a) => (Some(a.wall), repainted(document, a)),
            Action::SetSurfaceMaterial(a) => (Some(a.surface), vec![None]),
            Action::SetRoof(a) => (Some(a.roof), vec![None]),
            _ => (None, Vec::new()),
        };
        start.variant_slots.retain(|_, s| {
            s.kind != VariantKind::Material || Some(s.owner) != owner || !faces.contains(&s.face)
        });
    }
    let commands = actions
        .iter()
        .enumerate()
        .map(|(n, action)| {
            let id = Uuid::derive(start.project.id, "material-preview", &n.to_string());
            Command {
                id,
                idempotency_key: id,
                action: action.clone(),
            }
        })
        .collect();
    let mut history = History::new(start);
    let entry = LogEntry {
        sequence: history.version().saturating_add(1),
        timestamp_ms: 0,
        actor: "preview".to_string(),
        event: Event::Commit {
            commands,
            demoted: Default::default(),
            group: None,
        },
    };
    history.apply_entry(&entry).ok()?;
    Some(history.document().clone())
}
