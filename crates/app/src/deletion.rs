//! The app's Delete (T-209b, T-249).
//!
//! Core refuses to delete a roof that wall tops follow (Q-85 (2)(a)), so
//! Delete proposes, as one transaction, a SetWallTop to the storey height
//! for each such wall and then DeleteEntity (DEC-22). Refusals are shown
//! with each id core names replaced by a label, name or kind.

use crate::App;
use archviz_core::Action;
use archviz_core::DeleteEntity;
use archviz_core::Document;
use archviz_core::EntitySet;
use archviz_core::SetWallTop;
use archviz_core::Uuid;
use archviz_core::WallTop;
use archviz_core::describe_constraint;

/// The walls whose top is the roof `id`, (label, id), sorted by label. Empty
/// when `id` is not a roof.
fn followers(doc: &Document, id: Uuid) -> Vec<(String, Uuid)> {
    let mut found: Vec<(String, Uuid)> = doc
        .walls
        .iter()
        .filter(|(_, w)| w.top == WallTop::Roof { roof: id })
        .map(|(wall, w)| (w.label.to_string(), *wall))
        .collect();
    found.sort();
    found
}

/// The commands Delete proposes for the entity `id`, as one transaction:
/// DeleteEntity last.
pub(crate) fn actions(doc: &Document, id: Uuid) -> Vec<Action> {
    let tops = followers(doc, id).into_iter().map(|(_, wall)| {
        Action::SetWallTop(SetWallTop {
            wall,
            top: WallTop::Storey,
        })
    });
    // A one-id set is never empty.
    let delete =
        EntitySet::new([id]).map(|entities| Action::DeleteEntity(DeleteEntity { entities }));
    tops.chain(delete).collect()
}

/// What Delete of `id` will do, for the status line, from the echo of its
/// proposal (one line per command of `actions`).
pub(crate) fn summary(doc: &Document, id: Uuid, echo: &[String]) -> String {
    let walls: Vec<String> = followers(doc, id).into_iter().map(|(l, _)| l).collect();
    let mut text = echo.get(walls.len()).map_or_else(
        || "Delete removes the selection".to_string(),
        |line| {
            format!(
                "Delete removes {}",
                line.trim_start_matches("Delete ")
                    .replacen(": also removes ", " and ", 1)
            )
        },
    );
    if !walls.is_empty() {
        let tops = if walls.len() == 1 { "top" } else { "tops" };
        text.push_str(&format!(
            " and sets the {tops} of {} to the storey height",
            walls.join(", ")
        ));
    }
    text
}

/// An entity of `doc` by its label or name, else by its kind.
fn name(doc: &Document, id: Uuid) -> String {
    if let Some(w) = doc.walls.get(&id) {
        return w.label.to_string();
    }
    if let Some(o) = doc.occurrences.get(&id) {
        return o.label.to_string();
    }
    if let Some(x) = doc.spaces.get(&id) {
        return format!("space {:?}", x.name);
    }
    if let Some(x) = doc.element_types.get(&id) {
        return format!("type {:?}", x.name);
    }
    if let Some(x) = doc.storeys.get(&id) {
        return format!("storey {:?}", x.name);
    }
    if let Some(x) = doc.datums.get(&id) {
        return format!("datum {:?}", x.name);
    }
    if let Some(x) = doc.materials.get(&id) {
        return format!("material {:?}", x.name);
    }
    if let Some(x) = doc.layer_sets.get(&id) {
        return format!("layer set {:?}", x.name);
    }
    if let Some(x) = doc.underlays.get(&id) {
        return format!("underlay {:?}", x.name);
    }
    if let Some(c) = doc.constraints.get(&id) {
        return describe_constraint(doc, &c.kind);
    }
    if let Some(o) = doc.openings.get(&id) {
        return doc.walls.get(&o.host).map_or_else(
            || "an opening".to_string(),
            |w| format!("an opening in {}", w.label),
        );
    }
    let kind = [
        (doc.roofs.contains_key(&id), "the roof"),
        (doc.slabs.contains_key(&id), "a slab"),
        (doc.ceilings.contains_key(&id), "a ceiling"),
        (doc.nodes.contains_key(&id), "a wall end"),
        (doc.features.contains_key(&id), "an operator"),
        (doc.variant_slots.contains_key(&id), "a variant slot"),
        (doc.assets.contains_key(&id), "an asset"),
        (doc.camera_bookmarks.contains_key(&id), "a camera bookmark"),
        (doc.project.id == id, "the project"),
        (doc.building.id == id, "the building"),
    ];
    kind.into_iter()
        .find(|(is, _)| *is)
        .map_or("an unknown entity", |(_, kind)| kind)
        .to_string()
}

/// `text`, a refusal of core's, with every id in it replaced by the label,
/// name or kind of that entity in `doc`.
pub(crate) fn readable(doc: &Document, text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        // A hyphenated id is 36 bytes long.
        let id = rest
            .get(..36)
            .filter(|head| head.matches('-').count() == 4)
            .and_then(|head| serde_json::from_value::<Uuid>(head.into()).ok());
        match id {
            Some(id) => {
                out.push_str(&name(doc, id));
                rest = &rest[36..];
            }
            None => {
                out.push(first);
                rest = &rest[first.len_utf8()..];
            }
        }
    }
    out
}

impl App {
    /// Proposes deleting the entity `id` and holds it for review.
    pub(crate) fn delete(&mut self, id: Uuid) {
        if self.refused_by_pending("Delete") {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let commands = actions(&doc, id)
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                archviz_core::Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        match session.propose_commands(commands) {
            Ok(pending) => {
                self.hold("Delete", pending);
            }
            Err(e) => self.refuse(format!("Delete: {}", readable(&doc, &e))),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::scene::Entity;
    use crate::session::Session;
    use crate::session::Step;
    use crate::session::dimension_tests::g5_shed;
    use crate::test_support::*;
    use archviz_core::Direction;
    use archviz_core::Document;
    use archviz_core::Uuid;
    use archviz_core::WallTop;
    use eframe::egui;
    use eframe::egui::Pos2;

    const POINTER: Pos2 = Pos2::new(1200.0, 600.0);

    /// The G-5 shed with a room "Shed" and a shed roof over it, `follow`
    /// being the "Walls follow the roof" box, the space selected. Returns
    /// the space and the roof.
    fn shed_with_roof(tag: &str, follow: bool) -> (egui::Context, App, Uuid, Uuid) {
        let (dir, _) = g5_shed(tag);
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (8 * FT, 6 * FT), "Shed", "");
        click_on(&ctx, &mut app, "Room");
        let space = *doc_of(&app)
            .spaces
            .keys()
            .next()
            .unwrap_or_else(|| panic!("space"));
        app.plan.selected = Some(Entity::Space(space));
        click_on(&ctx, &mut app, "Shed roof");
        let Some(draft) = &mut app.roof else {
            panic!("a form: {}", app.message);
        };
        draft.high = "9'".to_string();
        draft.direction = Some(Direction::PosY);
        draft.walls_follow = follow;
        click_on(&ctx, &mut app, "Propose");
        accept_all(&mut app);
        confirm_offscreen(&mut app);
        let roof = *doc_of(&app)
            .roofs
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a roof: {}", app.message));
        app.plan.selected = Some(Entity::Space(space));
        let _ = texts(&ctx, &mut app);
        (ctx, app, space, roof)
    }

    fn followers(doc: &Document, roof: Uuid) -> Vec<String> {
        let mut labels: Vec<String> = doc
            .walls
            .values()
            .filter(|w| w.top == WallTop::Roof { roof })
            .map(|w| w.label.to_string())
            .collect();
        labels.sort();
        labels
    }

    fn command_kinds(app: &App) -> Vec<String> {
        let (_, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("no review: {}", app.status()));
        review.clone().confirm().pending().action["commands"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| c["kind"].as_str().unwrap_or_default().to_string())
            .collect()
    }

    /// Whether `text` holds a hyphenated UUID.
    fn has_uuid(text: &str) -> bool {
        text.as_bytes().windows(36).any(|w| {
            w.iter().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => *b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
        })
    }

    /// T-249 Done when: in the G-5 shed with a shed roof that its walls
    /// follow, selecting the roof and pressing Delete opens a review naming
    /// those walls; Confirm removes the roof and sets their tops to the
    /// storey height; one Undo restores the document byte for byte.
    #[test]
    fn deleting_a_followed_roof_gives_its_walls_the_storey_height() {
        let (ctx, mut app, _, roof) = shed_with_roof("delete-roof", true);
        let walls = followers(&doc_of(&app), roof);
        assert_eq!(walls, ["W-001", "W-002", "W-003", "W-004"]);
        let before = canonical(&app);
        click_on(&ctx, &mut app, "Select roof");
        assert_eq!(app.plan.selected, Some(Entity::Roof(roof)));

        // The status line says it before the key is pressed.
        let _ = texts(&ctx, &mut app);
        let status = app.status();
        let says = "; Delete removes the roof on storey \"Ground\" and sets the tops of \
                    W-001, W-002, W-003, W-004 to the storey height";
        assert!(status.contains(says), "{status}");

        shapes_after(&ctx, &mut app, POINTER, vec![key(egui::Key::Delete)]);
        let mut kinds = vec!["set_wall_top"; 4];
        kinds.push("delete_entity");
        assert_eq!(command_kinds(&app), kinds);
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        for label in &walls {
            let line = format!("Set the top of {label} to the storey height");
            assert!(
                review.echo.iter().any(|l| l.starts_with(&line)),
                "{label}: {:?}",
                review.echo
            );
        }
        let drawn = texts(&ctx, &mut app);
        for line in &review_of(&app).echo {
            assert!(drawn.iter().any(|(t, _)| t == line), "{line} not drawn");
        }
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");

        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.status());
        let after = doc_of(&app);
        assert!(after.roofs.is_empty());
        assert!(after.walls.values().all(|w| w.top == WallTop::Storey));
        assert_eq!(after.walls.len(), 4);

        app.take_step(Step::Undo);
        assert_eq!(canonical(&app), before, "{}", app.message);
    }

    /// T-249 Done when: a roof no wall follows is deleted as before.
    #[test]
    fn deleting_a_roof_no_wall_follows_is_one_command() {
        let (ctx, mut app, _, roof) = shed_with_roof("delete-roof-free", false);
        assert!(followers(&doc_of(&app), roof).is_empty());
        app.plan.selected = Some(Entity::Roof(roof));
        let _ = texts(&ctx, &mut app);
        let status = app.status();
        assert!(
            status.contains("; Delete removes the roof on storey \"Ground\""),
            "{status}"
        );
        assert!(!status.contains("sets the top"), "{status}");
        shapes_after(&ctx, &mut app, POINTER, vec![key(egui::Key::Delete)]);
        assert_eq!(command_kinds(&app), ["delete_entity"]);
        click_on(&ctx, &mut app, "Confirm");
        assert!(doc_of(&app).roofs.is_empty(), "{}", app.message);
    }

    /// T-249: only a space under a roof gets "Select roof", and it selects
    /// that roof.
    #[test]
    fn a_space_under_a_roof_offers_to_select_it() {
        let (ctx, mut app, space, roof) = shed_with_roof("delete-roof-select", true);
        click_on(&ctx, &mut app, "Select roof");
        assert_eq!(app.plan.selected, Some(Entity::Roof(roof)));
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "Thickness"), "{drawn:?}");
        assert!(drawn.iter().any(|(t, _)| t == "Delete"), "{drawn:?}");

        app.delete(roof);
        confirm_offscreen(&mut app);
        app.plan.selected = Some(Entity::Space(space));
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "Shed roof"), "{drawn:?}");
        assert!(!drawn.iter().any(|(t, _)| t == "Select roof"), "{drawn:?}");
    }

    /// T-249 Done when: no refusal text contains a UUID: a refused Delete
    /// of a space under a roof.
    #[test]
    fn refusing_to_delete_a_space_under_a_roof_names_no_id() {
        let (ctx, mut app, space, _) = shed_with_roof("delete-space-refused", true);
        let before = canonical(&app);
        let status = app.status();
        assert!(status.contains("Delete cannot remove space"), "{status}");
        assert!(!has_uuid(&status), "{status}");
        let drawn = texts(&ctx, &mut app);
        let panel = drawn
            .iter()
            .map(|(t, _)| t)
            .find(|t| t.starts_with("Delete cannot remove space"))
            .unwrap_or_else(|| panic!("{drawn:?}"));
        assert!(!has_uuid(panel), "{panel}");

        shapes_after(&ctx, &mut app, POINTER, vec![key(egui::Key::Delete)]);
        assert!(app.pending.is_none());
        assert!(!has_uuid(&app.message), "{}", app.message);
        assert!(
            app.message
                .ends_with("space \"Shed\" is still used by the roof"),
            "{}",
            app.message
        );
        assert_eq!(
            app.delete_preview.as_ref().map(|p| p.1),
            Some(Entity::Space(space))
        );
        assert_eq!(canonical(&app), before);
    }

    /// T-249 Done when: no refusal text contains a UUID: a refused Delete
    /// of an element type.
    #[test]
    fn refusing_to_delete_an_element_type_names_no_id() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::scene::tests::shop("delete-type-refused");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        let (kind, used) = doc
            .occurrences
            .values()
            .next()
            .map(|o| (o.element_type, o.label.to_string()))
            .unwrap_or_else(|| panic!("an item"));
        app.delete(kind);
        assert!(app.pending.is_none());
        assert!(!has_uuid(&app.message), "{}", app.message);
        let name = format!(
            "type \"{}\" is still used by ",
            doc.element_types[&kind].name
        );
        assert!(app.message.contains(&name), "{}", app.message);
        assert!(app.message.contains(&used), "{}", app.message);
    }
}
