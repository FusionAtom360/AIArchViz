//! T-327 (spec 6.2, 7.3, 8.2; Q-126; FEEDBACK-3 item 7): an opening
//! centered on its host. Core derives the offset, half the host's length,
//! from the host's end nodes and keeps it when the host is resized.

use crate::document::{Direction, Document, OpeningEdge, Reference, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Half of `n`, a tie rounding to even (as the solver's `half`).
fn half(n: i64) -> i64 {
    let q = n / 2;
    let r = n % 2;
    if r != 0 && q % 2 != 0 { q + r } else { q }
}

/// Half the host's length along its axis, from its end nodes' stored
/// positions, and the host's first node. None when the host or a node is
/// missing, or the length does not fit.
pub(crate) fn centered_offset(doc: &Document, host: Uuid) -> Option<(Uuid, Length)> {
    let wall = doc.walls.get(&host)?;
    let a = doc.nodes.get(&wall.node_a)?;
    let b = doc.nodes.get(&wall.node_b)?;
    let (from, to) = match wall.direction {
        Direction::PosX | Direction::NegX => (a.x, b.x),
        Direction::PosY | Direction::NegY => (a.y, b.y),
    };
    let length = i128::from(to.nanometers()) - i128::from(from.nanometers());
    let length = i64::try_from(length.abs()).ok()?;
    Some((wall.node_a, Length::from_nanometers(half(length))))
}

/// The reference, anchor and offset a centered opening on `host` holds.
pub(crate) fn centered_placement(
    doc: &Document,
    host: Uuid,
) -> Option<(Reference, OpeningEdge, Sourced<Length>)> {
    let (node, offset) = centered_offset(doc, host)?;
    Some((
        Reference::Node { node },
        OpeningEdge::Center,
        Sourced {
            value: offset,
            source: Source::Derived,
        },
    ))
}

/// Sets every centered opening's placement from its host's current end
/// nodes. True when any changed, so the caller solves again.
pub(crate) fn recenter(doc: &mut Document) -> bool {
    let ids: Vec<Uuid> = doc
        .openings
        .iter()
        .filter(|(_, o)| o.centered)
        .map(|(id, _)| *id)
        .collect();
    let mut changed = false;
    for id in ids {
        let Some(host) = doc.openings.get(&id).map(|o| o.host) else {
            continue;
        };
        let Some((reference, anchor, offset)) = centered_placement(doc, host) else {
            continue;
        };
        if let Some(o) = doc.openings.get_mut(&id)
            && (o.reference != reference || o.anchor != anchor || o.offset != offset)
        {
            o.reference = reference;
            o.anchor = anchor;
            o.offset = offset;
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use crate::command::tests::{cmd, create_node, set_storey};
    use crate::command::{
        Action, Command, CreateOpening, DimensionTarget, SetConstraintValue, apply,
    };
    use crate::create::{AddConstraint, CreateWall};
    use crate::document::{
        Axis, ConstraintKind, Direction, Document, Function, OpeningEdge, OpeningKind, Reference,
        Source, Sourced,
    };
    use crate::identity::Uuid;
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{ProposedAction, commit, propose};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;
    const FT: i64 = 12 * IN;

    fn len(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    fn stated(nm: i64) -> Sourced<Length> {
        Sourced {
            value: len(nm),
            source: Source::UserStated,
        }
    }

    fn made(c: &Command) -> Uuid {
        Uuid::derive(c.idempotency_key, "command", "0")
    }

    /// A drawn room: its history, wall ids and node ids, in drawing order.
    struct Room {
        history: History,
        nodes: Vec<Uuid>,
        walls: Vec<Uuid>,
        next: u8,
    }

    fn direction(from: (i64, i64), to: (i64, i64)) -> Direction {
        match (to.0 - from.0, to.1 - from.1) {
            (dx, 0) if dx > 0 => Direction::PosX,
            (dx, 0) if dx < 0 => Direction::NegX,
            (0, dy) if dy > 0 => Direction::PosY,
            _ => Direction::NegY,
        }
    }

    fn fixed(node: Uuid, axis: Axis, value: i64) -> Action {
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node },
                axis,
                value: len(value),
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        })
    }

    fn distance(a: Uuid, b: Uuid, axis: Axis, value: i64) -> Action {
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Distance {
                a: Reference::Node { node: a },
                b: Reference::Node { node: b },
                axis,
                value: len(value),
                tolerance: None,
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        })
    }

    impl Room {
        fn command(&mut self, action: Action) -> Command {
            self.next += 1;
            cmd(self.next, action)
        }

        fn commit(&mut self, commands: Vec<Command>) {
            let proposal = propose(&self.history, &ProposedAction::Commands { commands })
                .unwrap_or_else(|e| panic!("{e}"));
            assert!(
                !proposal.blocked(),
                "blocked: {:?} {:?} {:?} {:?}",
                proposal.echo,
                proposal.violations,
                proposal.conflicts,
                proposal.ambiguities
            );
            commit(&mut self.history, &proposal, 0, "user").unwrap_or_else(|e| panic!("{e}"));
        }

        /// The room with corners `points` (counter-clockwise), and, when
        /// `dimensioned`, an anchor on the first corner and the first two
        /// walls' lengths.
        fn draw(points: &[(i64, i64)], dimensioned: bool) -> Room {
            let mut room = Room {
                history: History::new(crate::command::tests::genesis()),
                nodes: Vec::new(),
                walls: Vec::new(),
                next: 0,
            };
            let storey = room.command(set_storey(None, "Ground"));
            let storey_id = made(&storey);
            let mut commands = vec![storey];
            for (x, y) in points {
                let c = room.command(create_node(*x, *y));
                room.nodes.push(made(&c));
                commands.push(c);
            }
            for i in 0..points.len() {
                let j = (i + 1) % points.len();
                let (from, to) = (points[i], points[j]);
                let c = room.command(Action::CreateWall(CreateWall {
                    storey: storey_id,
                    node_a: room.nodes[i],
                    node_b: room.nodes[j],
                    direction: direction(from, to),
                    function: Function::New,
                    layers: None,
                    left_extent: None,
                    base_offset: None,
                    top: None,
                    join_priority: None,
                }));
                room.walls.push(made(&c));
                commands.push(c);
            }
            room.commit(commands);
            if dimensioned {
                let (n, p) = (room.nodes.clone(), points);
                let mut commands = Vec::new();
                for action in [
                    fixed(n[0], Axis::X, p[0].0),
                    fixed(n[0], Axis::Y, p[0].1),
                    distance(n[0], n[1], Axis::X, p[1].0 - p[0].0),
                    distance(n[1], n[2], Axis::Y, p[2].1 - p[1].1),
                ] {
                    commands.push(room.command(action));
                }
                room.commit(commands);
            }
            room
        }

        /// A door or window centered on wall `wall`, as the agent sends it.
        fn center(&mut self, kind: OpeningKind, wall: usize) -> (Command, Uuid) {
            let host = self.walls[wall];
            let c = self.command(Action::CreateOpening(CreateOpening {
                kind,
                host,
                reference: Reference::Node {
                    node: self.nodes[wall],
                },
                anchor: OpeningEdge::Center,
                offset: stated(0),
                width: None,
                height: None,
                sill: None,
                centered: true,
            }));
            let id = made(&c);
            self.commit(vec![c.clone()]);
            (c, id)
        }

        fn doc(&self) -> &Document {
            self.history.document()
        }

        fn start(&self, opening: Uuid) -> Option<i64> {
            self.doc()
                .openings
                .get(&opening)
                .map(|o| o.start.nanometers())
        }
    }

    const RECT: [(i64, i64); 4] = [(0, 0), (12 * FT, 0), (12 * FT, 14 * FT), (0, 14 * FT)];

    fn l_room() -> [(i64, i64); 6] {
        [
            (0, 0),
            (20 * FT, 0),
            (20 * FT, 8 * FT),
            (8 * FT, 8 * FT),
            (8 * FT, 15 * FT),
            (0, 15 * FT),
        ]
    }

    /// A door and a window, both 3 ft wide by default, centered on walls:
    /// each starts a half width (1'-6") before its wall's middle.
    #[test]
    fn a_door_and_a_window_center_in_the_12_by_14_ft_room() {
        for dimensioned in [false, true] {
            let mut room = Room::draw(&RECT, dimensioned);
            let (_, door) = room.center(OpeningKind::Door, 0);
            let (_, window) = room.center(OpeningKind::Window, 1);
            // South wall, +X, 12 ft: middle at X = 6'-0". East wall, +Y,
            // 14 ft: middle at Y = 7'-0".
            assert_eq!(room.start(door), Some(6 * FT - 18 * IN), "{dimensioned}");
            assert_eq!(room.start(window), Some(7 * FT - 18 * IN), "{dimensioned}");
        }
    }

    #[test]
    fn a_door_and_a_window_center_in_the_l_shaped_room() {
        for dimensioned in [false, true] {
            let mut room = Room::draw(&l_room(), dimensioned);
            let (_, door) = room.center(OpeningKind::Door, 0);
            // W3 runs -X from (20', 8') to (8', 8'): the middle is at 14'-0",
            // and the start edge is the one nearer its first node.
            let (_, window) = room.center(OpeningKind::Window, 2);
            // W4 runs +Y from (8', 8') to (8', 15'): the middle is at 11'-6".
            let (_, other) = room.center(OpeningKind::Window, 3);
            assert_eq!(room.start(door), Some(10 * FT - 18 * IN), "{dimensioned}");
            assert_eq!(room.start(window), Some(14 * FT + 18 * IN), "{dimensioned}");
            assert_eq!(
                room.start(other),
                Some(8 * FT + 42 * IN - 18 * IN),
                "{dimensioned}"
            );
        }
    }

    /// Golden: what the L-shaped room holds for its centered openings.
    #[test]
    fn golden_l_room_openings() {
        let mut room = Room::draw(&l_room(), true);
        room.center(OpeningKind::Door, 0);
        room.center(OpeningKind::Window, 2);
        room.center(OpeningKind::Window, 3);
        let json =
            serde_json::to_string_pretty(&room.doc().openings).unwrap_or_else(|e| panic!("{e}"));
        insta::assert_snapshot!(json);
    }

    /// The offset core derived is half the wall's length, and it is not
    /// the user's.
    #[test]
    fn the_derived_offset_is_half_the_length_and_not_user_stated() {
        let mut room = Room::draw(&RECT, true);
        let (_, door) = room.center(OpeningKind::Door, 0);
        let o = room.doc().openings.get(&door).cloned();
        assert_eq!(o.as_ref().map(|o| o.centered), Some(true));
        assert_eq!(
            o.as_ref().map(|o| (o.anchor, o.offset.clone())),
            Some((
                OpeningEdge::Center,
                Sourced {
                    value: len(6 * FT),
                    source: Source::Derived,
                }
            ))
        );
        assert_eq!(
            o.map(|o| o.reference),
            Some(Reference::Node {
                node: room.nodes[0]
            })
        );
    }

    /// An agent that names the host's own WallCenter as the reference, the
    /// failure FEEDBACK-3 item 7 saw, gets the same result.
    #[test]
    fn the_hosts_own_wall_center_as_reference_means_centered() {
        let mut room = Room::draw(&RECT, false);
        let host = room.walls[0];
        let c = room.command(Action::CreateOpening(CreateOpening {
            kind: OpeningKind::Door,
            host,
            reference: Reference::WallCenter { wall: host },
            anchor: OpeningEdge::Start,
            offset: stated(0),
            width: None,
            height: None,
            sill: None,
            centered: false,
        }));
        let door = made(&c);
        room.commit(vec![c]);
        assert_eq!(room.start(door), Some(6 * FT - 18 * IN));
        assert_eq!(
            room.doc().openings.get(&door).map(|o| o.centered),
            Some(true)
        );
    }

    /// A centered opening takes no offset from anyone.
    #[test]
    fn a_centered_opening_with_an_offset_is_refused() {
        let room = Room::draw(&RECT, false);
        let c = cmd(
            200,
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Door,
                host: room.walls[0],
                reference: Reference::Node {
                    node: room.nodes[0],
                },
                anchor: OpeningEdge::Center,
                offset: stated(FT),
                width: None,
                height: None,
                sill: None,
                centered: true,
            }),
        );
        assert!(apply(room.doc(), &c).is_err());
    }

    /// Done when: the opening stays centered when the wall is resized by its
    /// driving dimension.
    #[test]
    fn the_opening_stays_centered_when_the_wall_is_resized() {
        let mut room = Room::draw(&RECT, true);
        let (_, door) = room.center(OpeningKind::Door, 0);
        let length = room
            .doc()
            .constraints
            .iter()
            .find(|(_, c)| matches!(c.kind, ConstraintKind::Distance { axis: Axis::X, .. }))
            .map(|(id, _)| *id);
        let length = length.unwrap_or_else(|| panic!("no length dimension"));
        for feet in [16, 9] {
            let c = room.command(Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: length },
                value: len(feet * FT),
                status: None,
                source: None,
            }));
            room.commit(vec![c]);
            assert_eq!(
                room.start(door),
                Some(feet * FT / 2 - 18 * IN),
                "after {feet} ft"
            );
            let o = room.doc().openings.get(&door);
            assert_eq!(o.map(|o| o.offset.value), Some(len(feet * FT / 2)));
        }
    }

    /// An explicit offset is the user's: it clears `centered` (Q-126 (2)).
    #[test]
    fn an_explicit_offset_clears_centered() {
        let mut room = Room::draw(&RECT, true);
        let (_, door) = room.center(OpeningKind::Door, 0);
        let c = room.command(Action::SetConstraintValue(SetConstraintValue {
            target: DimensionTarget::OpeningOffset { opening: door },
            value: len(3 * FT),
            status: None,
            source: None,
        }));
        room.commit(vec![c]);
        let o = room.doc().openings.get(&door).cloned();
        assert_eq!(o.map(|o| o.centered), Some(false));
        assert_eq!(room.start(door), Some(3 * FT - 18 * IN));
    }

    /// The opening is created through an apply too (no proposal): the same
    /// offset, so a replay of the log gives the same bytes.
    #[test]
    fn apply_alone_derives_the_offset() {
        let room = Room::draw(&RECT, false);
        let c = cmd(
            201,
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Window,
                host: room.walls[0],
                reference: Reference::Node {
                    node: room.nodes[0],
                },
                anchor: OpeningEdge::Center,
                offset: stated(0),
                width: None,
                height: None,
                sill: None,
                centered: true,
            }),
        );
        let doc = apply(room.doc(), &c).unwrap_or_else(|e| panic!("{e}"));
        let o = doc.openings.get(&made(&c)).cloned();
        assert_eq!(
            o.map(|o| (o.offset.value, o.start)),
            Some((len(6 * FT), len(6 * FT - 18 * IN)))
        );
    }

    proptest! {
        /// For any wall length and opening width, the opening's middle is
        /// the wall's middle (to the nanometer rounding of an odd length),
        /// before and after a resize.
        #[test]
        fn the_middle_of_the_opening_is_the_middle_of_the_wall(
            sixteenths in 1_000i64..4_000,
            resized in 1_000i64..4_000,
        ) {
            let length = sixteenths * (IN / 16);
            let points = [(0, 0), (length, 0), (length, 10 * FT), (0, 10 * FT)];
            let mut room = Room::draw(&points, true);
            let (_, door) = room.center(OpeningKind::Door, 0);
            let id = room.doc().constraints.iter().find_map(|(id, c)| match c.kind {
                ConstraintKind::Distance { axis: Axis::X, .. } => Some(*id),
                _ => None,
            });
            let id = id.unwrap_or_else(|| panic!("no length dimension"));
            let width = 36 * IN;
            let check = |room: &Room, length: i64| {
                let start = room.start(door).unwrap_or(i64::MIN);
                prop_assert!((2 * start + width - length).abs() <= 1, "{start} in {length}");
                Ok(())
            };
            check(&room, length)?;
            let c = room.command(Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: id },
                value: len(resized * (IN / 16)),
                status: None,
                source: None,
            }));
            room.commit(vec![c]);
            check(&room, resized * (IN / 16))?;
        }
    }
}
