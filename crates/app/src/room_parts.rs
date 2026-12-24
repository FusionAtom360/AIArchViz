//! "Create floor" and "Create ceiling" for a room that lacks one (T-607):
//! offered on the selected room, floor, ceiling and roof, and in the Room
//! tool's list. Each proposes what the Room tool does for that part alone.

use crate::App;
use crate::room;
use crate::scene::Entity;
use archviz_core::Boundary;
use archviz_core::Document;
use archviz_core::Uuid;
use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Floor,
    Ceiling,
}

/// One button: the part, the room and its words.
pub(crate) type Offer = (Part, Uuid, String);

/// What `entity` offers: for a room, each part it lacks; for a floor, the
/// ceilings of its rooms; for a ceiling, the floors under its rooms; for a
/// roof, the ceilings of the rooms under it. Words name the room unless
/// `entity` is that room's alone.
pub(crate) fn offers(doc: &Document, entity: Entity) -> Vec<Offer> {
    let of = |boundary: &Boundary| match boundary {
        Boundary::FromSpace { space } => vec![*space],
        Boundary::FromSpaces { spaces } => spaces.clone(),
        Boundary::Explicit { .. } => Vec::new(),
    };
    let (parts, spaces): (&[Part], Vec<Uuid>) = match entity {
        Entity::Space(space) => (&[Part::Floor, Part::Ceiling], vec![space]),
        Entity::Slab(id) => (
            &[Part::Ceiling],
            doc.slabs.get(&id).map_or(Vec::new(), |s| of(&s.boundary)),
        ),
        Entity::Ceiling(id) => (
            &[Part::Floor],
            doc.ceilings
                .get(&id)
                .map_or(Vec::new(), |c| of(&c.boundary)),
        ),
        Entity::Roof(id) => (
            &[Part::Ceiling],
            doc.spaces
                .keys()
                .copied()
                .filter(|space| room::roofs_over(doc, *space).contains(&id))
                .collect(),
        ),
        _ => (&[], Vec::new()),
    };
    let named = spaces.len() > 1 || matches!(entity, Entity::Roof(_));
    let mut rooms: Vec<(&str, Uuid)> = spaces
        .into_iter()
        .filter_map(|space| Some((doc.spaces.get(&space)?.name.as_str(), space)))
        .collect();
    rooms.sort();
    let mut out = Vec::new();
    for (name, space) in rooms {
        let (lacks_floor, lacks_ceiling) = room::missing(doc, space);
        for part in parts {
            let (lacks, word, joint) = match part {
                Part::Floor => (lacks_floor, "floor", "under"),
                Part::Ceiling => (lacks_ceiling, "ceiling", "over"),
            };
            if !lacks {
                continue;
            }
            let words = if named {
                format!("Create {word} {joint} {name}")
            } else {
                format!("Create {word}")
            };
            out.push((*part, space, words));
        }
    }
    out
}

/// Draws the offers as buttons; the one clicked.
pub(crate) fn buttons(ui: &mut egui::Ui, offers: &[Offer]) -> Option<(Part, Uuid)> {
    let mut clicked = None;
    for (part, space, words) in offers {
        let hover = match part {
            Part::Floor => "Propose a floor under this room",
            Part::Ceiling => "Propose a ceiling over this room",
        };
        if ui.button(words).on_hover_text(hover).clicked() {
            clicked = Some((*part, *space));
        }
    }
    clicked
}

impl App {
    /// Proposes `part` of the room `space`, as the Room tool does for a room
    /// that lacks only that.
    pub(crate) fn create_part(&mut self, doc: &Document, part: Part, space: Uuid) {
        let (Some(session), Some(found)) = (&self.session, doc.spaces.get(&space)) else {
            return;
        };
        let draft = room::Draft {
            space: Some(space),
            slab: part == Part::Floor,
            ceiling: part == Part::Ceiling,
            ..room::Draft::new((0, 0))
        };
        let what = format!("Room {}", found.name);
        let unit = doc.project.default_unit;
        match draft.commands(doc, unit, found.storey, || session.ids()) {
            Ok(commands) => {
                self.propose(&what, commands);
            }
            Err(e) => self.refuse(format!("{what}: {e}")),
        }
    }
}
