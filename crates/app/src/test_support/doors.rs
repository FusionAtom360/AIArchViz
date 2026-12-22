//! A 30 ft by 20 ft room named Bedroom with styled openings, built through
//! the app's own proposals (T-552).

use super::*;
use crate::draw::tests::empty_project;
use crate::draw::{Run, run_commands, setup_actions, storey_for};
use archviz_core::{
    Action, CreateOpening, CreateSpace, Direction, OpeningEdge, OpeningKind, Point, Reference,
    SetOpeningStyle, Source, Sourced, StyleRequest,
};

const FT: i64 = 12 * 25_400_000;

pub(crate) fn hinged() -> StyleRequest {
    StyleRequest::Hinged {
        hinge: None,
        swing_to: None,
        swing_angle: None,
    }
}

pub(crate) fn barn() -> StyleRequest {
    StyleRequest::Barn {
        slide_toward: None,
        mount_face: None,
        overlap: None,
        standoff: None,
        rail_height: None,
        leaf_thickness: None,
    }
}

pub(crate) fn garage() -> StyleRequest {
    StyleRequest::Garage {
        panel_count: None,
        open_to: None,
    }
}

/// Confirms the proposal just made, saying why when there is none.
fn confirm(app: &mut App) {
    assert!(app.pending.is_some(), "{}", app.message);
    confirm_offscreen(app);
}

/// The room, open in the app and drawn. Its walls run counterclockwise, so
/// each wall's left face looks into the room.
pub(crate) fn door_room(tag: &str) -> (Context, App) {
    let (dir, _) = empty_project(tag);
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let doc = document(&app);
    app.propose_actions("Setup", setup_actions(&doc));
    confirm(&mut app);
    let storey = storey_for(&document(&app)).unwrap_or_else(|| panic!("a storey"));
    let run = Run {
        points: vec![(0, 0), (30 * FT, 0), (30 * FT, 20 * FT), (0, 20 * FT)],
        nodes: Vec::new(),
        closed: true,
    };
    let session = app.session.as_ref().unwrap_or_else(|| panic!("no session"));
    let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!("no walls"));
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    app.hold("Walls", pending);
    confirm(&mut app);
    let seed = Point {
        x: Length::from_nanometers(15 * FT),
        y: Length::from_nanometers(10 * FT),
    };
    app.propose_actions(
        "Room",
        vec![Action::CreateSpace(CreateSpace {
            storey,
            name: "Bedroom".to_string(),
            seed,
            finishes: None,
        })],
    );
    confirm(&mut app);
    let _ = texts(&ctx, &mut app);
    (ctx, app)
}

/// An opening on the wall running `direction`, its start edge `from` feet
/// from node_a, `width` feet wide, with `style`.
pub(crate) fn add_opening(
    app: &mut App,
    direction: Direction,
    from: i64,
    width: i64,
    style: StyleRequest,
) -> Uuid {
    let doc = document(app);
    let (host, node) = doc
        .walls
        .iter()
        .find(|(_, w)| w.direction == direction)
        .map(|(id, w)| (*id, w.node_a))
        .unwrap_or_else(|| panic!("no wall {direction:?}"));
    let kind = if matches!(style, StyleRequest::Slider2) {
        OpeningKind::Window
    } else {
        OpeningKind::Door
    };
    let stated = |nm| {
        Some(Sourced {
            value: Length::from_nanometers(nm),
            source: Source::UserStated,
        })
    };
    app.propose_actions(
        "Opening",
        vec![Action::CreateOpening(CreateOpening {
            kind,
            host,
            reference: Reference::Node { node },
            anchor: OpeningEdge::Start,
            offset: stated(from * FT).unwrap_or_else(|| panic!()),
            width: stated(width * FT),
            height: stated(if kind == OpeningKind::Door {
                7 * FT
            } else {
                4 * FT
            }),
            sill: (kind == OpeningKind::Window)
                .then(|| stated(3 * FT))
                .flatten(),
            centered: false,
        })],
    );
    confirm(app);
    let id = document(app)
        .openings
        .keys()
        .find(|id| !doc.openings.contains_key(id))
        .copied()
        .unwrap_or_else(|| panic!("no opening: {}", app.message));
    app.propose_actions(
        "Style",
        vec![Action::SetOpeningStyle(SetOpeningStyle {
            opening: id,
            style: Some(style),
        })],
    );
    confirm(app);
    id
}
