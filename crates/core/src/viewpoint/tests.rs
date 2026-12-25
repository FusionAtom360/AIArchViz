use super::*;
use crate::command::tests::{cmd, genesis, set_storey};
use crate::command::{Action, Command, apply};
use crate::delete::{DeleteEntity, EntitySet};
use crate::document::Point;
use crate::grid::check_user_grid;
use crate::log::{Event, History, LogEntry};
use crate::params::proposed_items;
use crate::proposal::{ProposedAction, propose};

const IN: i64 = 25_400_000;
const LIMIT: i64 = 1_000_000_000_000_000;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * IN)
}

fn stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn storey_id() -> Uuid {
    Uuid::derive(
        cmd(1, set_storey(None, "Ground")).idempotency_key,
        "command",
        "0",
    )
}

fn base() -> Document {
    apply(&genesis(), &cmd(1, set_storey(None, "Ground"))).unwrap()
}

fn entry_view() -> SetCameraBookmark {
    SetCameraBookmark {
        bookmark: None,
        name: "Entry".into(),
        storey: storey_id(),
        position: Point {
            x: inches(12),
            y: inches(24),
        },
        heading: Millidegrees::new(90_000).unwrap(),
        eye_height: None,
    }
}

fn save(n: u8, args: SetCameraBookmark) -> Command {
    cmd(n, Action::SetCameraBookmark(args))
}

fn start(n: u8, bookmark: Option<Uuid>) -> Command {
    cmd(n, Action::SetWalkStart(SetWalkStart { bookmark }))
}

fn delete(n: u8, id: Uuid) -> Command {
    let entities = EntitySet::new([id]).unwrap();
    cmd(n, Action::DeleteEntity(DeleteEntity { entities }))
}

fn made(command: &Command) -> Uuid {
    Uuid::derive(command.idempotency_key, "command", "0")
}

/// A storey with the viewpoint "Entry", and its id.
fn saved() -> (Document, Uuid) {
    let command = save(2, entry_view());
    let doc = apply(&base(), &command).unwrap();
    (doc, made(&command))
}

#[test]
fn a_new_viewpoint_takes_the_default_eye_height_as_proposed() {
    let (doc, id) = saved();
    assert_eq!(
        doc.camera_bookmarks.get(&id),
        Some(&CameraBookmark {
            name: "Entry".into(),
            storey: storey_id(),
            position: entry_view().position,
            eye_height: Sourced {
                value: EYE_HEIGHT,
                source: Source::Proposed,
            },
            heading: Millidegrees::new(90_000).unwrap(),
        })
    );
    assert_eq!(doc.default_walk_start, None);
    let listed = proposed_items(&doc).unwrap();
    assert!(
        listed
            .iter()
            .any(|p| p.entity == id && p.field == "/eye_height"),
        "{listed:?}"
    );
}

#[test]
fn a_change_replaces_every_value_of_the_same_viewpoint() {
    let (doc, id) = saved();
    let mut args = entry_view();
    args.bookmark = Some(id);
    args.name = "Door".into();
    args.position.x = inches(36);
    args.heading = Millidegrees::new(0).unwrap();
    args.eye_height = Some(stated(inches(60)));
    let changed = apply(&doc, &save(3, args.clone())).unwrap();
    assert_eq!(changed.camera_bookmarks.len(), 1);
    let b = &changed.camera_bookmarks[&id];
    assert_eq!((b.name.as_str(), b.position.x), ("Door", inches(36)));
    assert_eq!(b.eye_height, stated(inches(60)));
    // An eye height not stated is the default again, and Proposed (12.6).
    args.eye_height = None;
    let again = apply(&changed, &save(4, args)).unwrap();
    assert_eq!(
        again.camera_bookmarks[&id].eye_height.source,
        Source::Proposed
    );
}

#[test]
fn the_walk_start_is_set_and_cleared() {
    let (doc, id) = saved();
    let set = apply(&doc, &start(3, Some(id))).unwrap();
    assert_eq!(set.default_walk_start, Some(id));
    let cleared = apply(&set, &start(4, None)).unwrap();
    assert_eq!(cleared, doc);
    assert_eq!(apply(&doc, &start(4, None)), Ok(doc.clone()));
}

#[test]
fn deleting_the_walk_start_viewpoint_clears_it() {
    let (doc, id) = saved();
    let set = apply(&doc, &start(3, Some(id))).unwrap();
    let gone = apply(&set, &delete(4, id)).unwrap();
    assert!(gone.camera_bookmarks.is_empty());
    assert_eq!(gone.default_walk_start, None);
    assert_eq!(
        apply(&gone, &delete(5, id)),
        Err(CommandError::UnknownEntity(id))
    );
}

#[test]
fn each_command_is_undone_exactly() {
    let create = save(2, entry_view());
    let id = made(&create);
    let mut change = entry_view();
    change.bookmark = Some(id);
    change.name = "Door".into();
    let commands = [
        create,
        save(3, change),
        start(4, Some(id)),
        start(5, None),
        start(6, Some(id)),
        delete(7, id),
    ];
    let mut history = History::new(base());
    let mut sequence = 0;
    let mut apply_event = |history: &mut History, event: Event| {
        sequence += 1;
        history
            .apply_entry(&LogEntry {
                sequence,
                timestamp_ms: 1,
                actor: "user".into(),
                event,
            })
            .unwrap();
    };
    for command in commands {
        let before = history.document().clone();
        let commit = Event::Commit {
            commands: vec![command],
            demoted: Vec::new(),
            group: None,
        };
        apply_event(&mut history, commit.clone());
        let after = history.document().clone();
        assert_ne!(after, before);
        apply_event(&mut history, Event::Undo);
        assert_eq!(history.document(), &before);
        apply_event(&mut history, Event::Redo);
        assert_eq!(history.document(), &after);
    }
}

#[test]
fn what_cannot_be_is_refused() {
    let (doc, id) = saved();
    let nobody = Uuid::from_bytes([9; 16]);
    let refused = |spoil: &dyn Fn(&mut SetCameraBookmark)| {
        let mut args = entry_view();
        spoil(&mut args);
        apply(&doc, &save(3, args))
    };
    assert_eq!(
        refused(&|a| a.bookmark = Some(nobody)),
        Err(CommandError::UnknownEntity(nobody))
    );
    assert_eq!(
        refused(&|a| a.storey = nobody),
        Err(CommandError::UnknownEntity(nobody))
    );
    for name in ["", "  "] {
        assert_eq!(
            refused(&|a| a.name = name.into()),
            Err(CommandError::InvalidArguments(
                "a viewpoint needs a name".into()
            ))
        );
    }
    for height in [0, -1] {
        assert_eq!(
            refused(&|a| a.eye_height = Some(stated(inches(height)))),
            Err(CommandError::InvalidArguments(
                "the eye height must be above zero".into()
            ))
        );
    }
    assert_eq!(
        apply(&doc, &start(3, Some(nobody))),
        Err(CommandError::UnknownEntity(nobody))
    );
    // A storey is not a viewpoint.
    assert_eq!(
        apply(&doc, &start(3, Some(storey_id()))),
        Err(CommandError::UnknownEntity(storey_id()))
    );
    // The same command again collides with what it made.
    assert_eq!(
        apply(&doc, &save(2, entry_view())),
        Err(CommandError::IdCollision(id))
    );
    // Above what an export can hold, though the value itself is within it.
    let high = refused(&|a| {
        a.eye_height = Some(stated(Length::from_nanometers(LIMIT)));
    });
    assert!(high.is_ok(), "{high:?}");
    let raised = apply(
        &doc,
        &cmd(
            4,
            Action::SetStorey(crate::command::SetStorey {
                storey: Some(storey_id()),
                name: "Ground".into(),
                elevation: stated(inches(1)),
                floor_to_floor: stated(inches(120)),
                default_ceiling_height: stated(inches(108)),
            }),
        ),
    )
    .unwrap();
    let mut args = entry_view();
    args.eye_height = Some(stated(Length::from_nanometers(LIMIT)));
    let beyond = apply(&raised, &save(5, args));
    assert!(
        matches!(&beyond, Err(CommandError::InvalidArguments(m)) if m.contains("eye height")),
        "{beyond:?}"
    );
}

#[test]
fn stated_lengths_are_on_the_grid_and_within_the_limit() {
    let fine = Length::from_nanometers(IN + 1);
    for (spoil, argument) in [
        (0, "/args/position/x"),
        (1, "/args/position/y"),
        (2, "/args/eye_height"),
    ] {
        let mut args = entry_view();
        match spoil {
            0 => args.position.x = fine,
            1 => args.position.y = fine,
            _ => args.eye_height = Some(stated(fine)),
        }
        let refused = check_user_grid(&Action::SetCameraBookmark(args));
        assert!(
            matches!(&refused, Err(CommandError::OffGrid { argument: a, .. }) if a == argument),
            "{refused:?}"
        );
    }
    // A Proposed eye height is not the user's, so it may be off the grid.
    let mut args = entry_view();
    args.eye_height = Some(Sourced {
        value: fine,
        source: Source::Proposed,
    });
    assert_eq!(check_user_grid(&Action::SetCameraBookmark(args)), Ok(()));

    let mut args = entry_view();
    args.position.x = Length::from_nanometers(LIMIT + IN);
    let action = ProposedAction::Commands {
        commands: vec![save(2, args)],
    };
    assert!(propose(&History::new(base()), &action).is_err());
}

#[test]
fn a_proposal_shows_the_walk_start_in_its_diff() {
    let (doc, id) = saved();
    let action = ProposedAction::Commands {
        commands: vec![start(3, Some(id))],
    };
    let proposal = propose(&History::new(doc), &action).unwrap();
    assert!(
        proposal
            .diff
            .iter()
            .any(|d| d.collection == "default_walk_start"),
        "{:?}",
        proposal.diff
    );
}
