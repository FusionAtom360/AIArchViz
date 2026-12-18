use crate::command::tests::{cmd, create_node, genesis, set_storey};
use crate::command::{Action, Command};
use crate::create::{AddConstraint, CreateWall};
use crate::document::{Axis, ConstraintKind, Direction, Function, Reference};
use crate::identity::Uuid;
use crate::length::Length;
use crate::log::History;
use crate::params::Reason;
use crate::proposal::{ProposedAction, commit, propose};

const FT: i64 = 304_800_000;

fn made(c: &Command) -> Uuid {
    Uuid::derive(c.idempotency_key, "command", "0")
}

fn room_commands() -> Vec<Command> {
    let storey = cmd(1, set_storey(None, "Ground"));
    let corners = [(0, 0), (12 * FT, 0), (12 * FT, 14 * FT), (0, 14 * FT)];
    let nodes: Vec<Command> = corners
        .iter()
        .enumerate()
        .map(|(i, (x, y))| cmd(10 + i as u8, create_node(*x, *y)))
        .collect();
    let directions = [
        Direction::PosX,
        Direction::PosY,
        Direction::NegX,
        Direction::NegY,
    ];
    let walls: Vec<Command> = directions
        .iter()
        .enumerate()
        .map(|(i, d)| {
            cmd(
                20 + i as u8,
                Action::CreateWall(CreateWall {
                    storey: made(&storey),
                    node_a: made(&nodes[i]),
                    node_b: made(&nodes[(i + 1) % 4]),
                    direction: *d,
                    function: Function::New,
                    layers: None,
                    left_extent: None,
                    base_offset: None,
                    top: None,
                    join_priority: None,
                }),
            )
        })
        .collect();
    let mut all = vec![storey];
    all.extend(nodes);
    all.extend(walls);
    all
}

/// A proposal lists the free classes it introduces; one that only
/// dimensions them introduces none; one that frees a class lists it.
#[test]
fn a_proposal_lists_the_classes_it_introduces() -> Result<(), String> {
    let mut history = History::new(genesis());
    let commands = room_commands();
    let nodes: Vec<Uuid> = commands[1..5].iter().map(made).collect();
    let draw = propose(
        &history,
        &ProposedAction::Commands {
            commands: commands.clone(),
        },
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(
        draw.underconstrained.len(),
        4,
        "{:?}",
        draw.underconstrained
    );
    commit(&mut history, &draw, 0, "user").map_err(|e| e.to_string())?;
    let width = cmd(
        40,
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Distance {
                a: Reference::Node { node: nodes[0] },
                b: Reference::Node { node: nodes[1] },
                axis: Axis::X,
                value: Length::from_nanometers(12 * FT),
                tolerance: None,
            },
            status: None,
            source: crate::document::Source::UserStated,
            provenance: None,
        }),
    );
    let dimension = propose(
        &history,
        &ProposedAction::Commands {
            commands: vec![width],
        },
    )
    .map_err(|e| e.to_string())?;
    assert!(dimension.underconstrained.is_empty());
    Ok(())
}

/// `required_parameters` lists the under-dimensioned classes, after the
/// Proposed values, as Underconstrained.
#[test]
fn required_parameters_lists_the_free_classes() -> Result<(), String> {
    let mut history = History::new(genesis());
    let draw = propose(
        &history,
        &ProposedAction::Commands {
            commands: room_commands(),
        },
    )
    .map_err(|e| e.to_string())?;
    commit(&mut history, &draw, 0, "user").map_err(|e| e.to_string())?;
    let result =
        crate::query::required_parameters(history.document(), None).map_err(|e| e.to_string())?;
    let free: Vec<_> = result
        .items
        .iter()
        .filter(|i| i.reason == Reason::Underconstrained)
        .collect();
    assert_eq!(free.len(), 4, "{:?}", result.items);
    assert!(
        result
            .items
            .iter()
            .skip_while(|i| i.reason != Reason::Underconstrained)
            .all(|i| i.reason == Reason::Underconstrained)
    );
    Ok(())
}
