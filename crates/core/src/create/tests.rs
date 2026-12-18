use super::*;
use crate::command::tests::{cmd, genesis, set_storey};
use crate::command::{Action, Command, CreateNode, CreateOpening, SetStorey, apply};
use crate::document::{Authority, Axis, OpeningEdge, OpeningKind, QuarterTurns, WallSide};
use crate::log::History;
use crate::proposal::{ProposedAction, derive, propose};

const IN: i64 = 25_400_000;

fn len(inches: i64) -> Length {
    Length::from_nanometers(inches * IN)
}

fn user(inches: i64) -> Sourced<Length> {
    Sourced {
        value: len(inches),
        source: Source::UserStated,
    }
}

fn command(index: usize, action: Action) -> Command {
    cmd(u8::try_from(index + 1).unwrap_or(u8::MAX), action)
}

/// The id of the first entity the command at `index` creates.
fn id(index: usize) -> Uuid {
    let key = command(
        index,
        Action::CreateNode(CreateNode {
            x: len(0),
            y: len(0),
        }),
    )
    .idempotency_key;
    Uuid::derive(key, "command", "0")
}

fn build(actions: Vec<Action>) -> Result<Document, String> {
    let mut doc = genesis();
    for (i, action) in actions.into_iter().enumerate() {
        doc = apply(&doc, &command(i, action)).map_err(|e| format!("command {i}: {e}"))?;
    }
    Ok(doc)
}

fn node(x: i64, y: i64) -> Action {
    Action::CreateNode(CreateNode {
        x: len(x),
        y: len(y),
    })
}

fn wall(a: usize, b: usize, direction: Direction) -> Action {
    Action::CreateWall(CreateWall {
        storey: id(STOREY),
        node_a: id(a),
        node_b: id(b),
        direction,
        function: Function::Existing,
        layers: None,
        left_extent: None,
        base_offset: None,
        top: None,
        join_priority: None,
    })
}

fn at(i: usize) -> Reference {
    Reference::Node { node: id(i) }
}

fn distance(a: Reference, b: Reference, axis: Axis, value: Length, source: Source) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Distance {
            a,
            b,
            axis,
            value,
            tolerance: None,
        },
        status: None,
        source,
        provenance: None,
    })
}

// Command indexes in `room`.
const STOREY: usize = 0;
const DATUM: usize = 1;
const SW: usize = 2;
const SE: usize = 3;
const NE: usize = 4;
const NW: usize = 5;
const SOUTH: usize = 6;
const FIRST_DIMENSION: usize = 10;
const MEASURED: usize = 14;
const SPACE: usize = 16;
const TYPE: usize = 19;
const ITEM: usize = 20;

/// A 10 ft x 8 ft room (wall centerlines) built only from commands:
/// storey, datum, four catalog walls, dimensions (one redundant and
/// Measured), a door, a space, a slab from it, a shed roof, a box type
/// and an occurrence of it. Node positions start at a deliberately
/// wrong 100 x 100 in, so the dimensions must move them.
fn room() -> Vec<Action> {
    let datum = Reference::Datum { datum: id(DATUM) };
    let storey = id(STOREY);
    vec![
        set_storey(None, "Ground"),
        Action::CreateDatum(CreateDatum {
            name: "SW".into(),
            geometry: DatumGeometry::Point {
                x: len(0),
                y: len(0),
            },
        }),
        node(0, 0),
        node(100, 0),
        node(100, 100),
        node(0, 100),
        wall(SW, SE, Direction::PosX),
        wall(SE, NE, Direction::PosY),
        wall(NE, NW, Direction::NegX),
        wall(NW, SW, Direction::NegY),
        distance(datum, at(SW), Axis::X, len(0), Source::UserStated),
        distance(datum, at(SW), Axis::Y, len(0), Source::UserStated),
        distance(at(SW), at(SE), Axis::X, len(120), Source::UserStated),
        distance(at(SW), at(NW), Axis::Y, len(96), Source::UserStated),
        // Redundant and 1/8 in off: within the 1/4 in default.
        distance(
            at(SW),
            at(SE),
            Axis::X,
            Length::from_nanometers(120 * IN + IN / 8),
            Source::Measured,
        ),
        Action::CreateOpening(CreateOpening {
            kind: OpeningKind::Door,
            host: id(SOUTH),
            reference: at(SW),
            anchor: OpeningEdge::Start,
            offset: user(24),
            width: None,
            height: None,
            sill: None,
            centered: false,
        }),
        Action::CreateSpace(CreateSpace {
            storey,
            name: "Room".into(),
            seed: Point {
                x: len(60),
                y: len(48),
            },
            finishes: None,
        }),
        Action::CreateSlab(CreateSlab {
            storey,
            boundary: Boundary::FromSpace { space: id(SPACE) },
            thickness: None,
            elevation: None,
        }),
        Action::CreateRoof(CreateRoof {
            storey,
            footprint: Boundary::FromSpace { space: id(SPACE) },
            slope_direction: Some(Direction::NegY),
            high_edge_height: Some(user(120)),
            low_edge_height: Some(user(108)),
            pitch: None,
            ledger: None,
            overhang: None,
            thickness: None,
            fascia_depth: None,
            material_slots: BTreeMap::new(),
        }),
        Action::CreateElementType(CreateElementType {
            name: "Bench".into(),
            declared_dimensions: DeclaredDimensions {
                width: len(24),
                depth: len(24),
                height: len(30),
                authority: Authority::UserStatedExact,
            },
            fidelity: None,
            properties: Properties::new(),
            source: "parametric box".into(),
            license: "n/a".into(),
        }),
        Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type: id(TYPE),
            placement: Placement::Floor {
                x: user(60),
                y: user(30),
                rotation: QuarterTurns::new(0).unwrap_or_else(|| unreachable!()),
                elevation: user(0),
            },
            clearance: None,
            fixed: false,
            overlap_allowed: false,
            light: None,
        }),
    ]
}

fn room_commands() -> Vec<Command> {
    room()
        .into_iter()
        .enumerate()
        .map(|(i, a)| command(i, a))
        .collect()
}

#[test]
fn a_room_built_from_commands_solves_cleanly() -> Result<(), String> {
    let history = History::new(genesis());
    let p = propose(
        &history,
        &ProposedAction::Commands {
            commands: room_commands(),
        },
    )
    .map_err(|e| e.to_string())?;
    assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
    assert!(p.violations.is_empty(), "{:?}", p.violations);
    assert!(!p.blocked());
    let derived = derive(build(room())?).map_err(|e| format!("{e:?}"))?;
    let d = &derived.document;
    assert_eq!(d.walls.len(), 4);
    assert_eq!(
        d.nodes.get(&id(NE)).map(|n| (n.x, n.y)),
        Some((len(120), len(96)))
    );
    // The redundant Measured dimension is now a Reference (7.5).
    assert_eq!(
        derived
            .solution
            .constraints
            .get(&id(MEASURED))
            .map(|r| (r.outcome, r.residual)),
        Some((
            crate::solver::Outcome::Demoted,
            Some(Length::from_nanometers(-IN / 8))
        ))
    );
    assert_eq!(d.spaces.get(&id(SPACE)).map(|s| s.boundary.len()), Some(4));
    assert_eq!(
        d.occurrences.get(&id(ITEM)).map(|o| o.center),
        Some(Point {
            x: len(60),
            y: len(30)
        })
    );
    assert!(derived.solution.conflicts.is_empty());
    Ok(())
}

mod errors;
mod materials;
mod shapes;
