//! The document a material choice would give, for the 3D view (T-572): core
//! applies the same actions a click would propose to a copy, as a commit
//! does. Nothing is proposed or stored, and the app computes no geometry.

use archviz_core::{Action, Command, Document, Event, History, LogEntry, Uuid, VariantKind};

/// `document` after `actions`, or None when core refuses them. A material
/// variant slot of an element the actions paint is left out, or its selected
/// option would hide the choice (DEC-82).
pub(crate) fn after(document: &Document, actions: &[Action]) -> Option<Document> {
    let mut start = document.clone();
    for action in actions {
        let owner = match action {
            Action::SetWallLayers(a) => Some(a.wall),
            Action::SetSpace(a) => Some(a.space),
            Action::SetRoof(a) => Some(a.roof),
            _ => None,
        };
        start
            .variant_slots
            .retain(|_, s| s.kind != VariantKind::Material || Some(s.owner) != owner);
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
