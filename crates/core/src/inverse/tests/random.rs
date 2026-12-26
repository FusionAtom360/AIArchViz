use super::*;

// Property test: random documents and random commands of each kind.

/// A random plan: walls running +Y in a chain from the west datum (each
/// spacing in sixteenths), a window and a 24 in panel on chain walls, a
/// free bench north of the walls, and optionally an east pin (case
/// (c)), a free wall (Q-38) and a Fixed y on the first wall's start node.
#[derive(Debug, Clone)]
struct Plan {
    spacings: Vec<i64>,
    east_pin: bool,
    free_wall: bool,
    fix_y: bool,
    opening: (usize, i64),
    panel: (usize, i64),
    bench_x: i64,
    /// The source of every dimension before the command.
    prior: Source,
}

const BENCH_Y: i64 = 140 * 16;
const FREE_X: i64 = -60 * 16;
const OPENING: Uuid = Uuid::from_bytes([10; 16]);
const PANEL: Uuid = Uuid::from_bytes([14; 16]);
const BENCH: Uuid = Uuid::from_bytes([15; 16]);
const FREE_WALL: u8 = 9;

fn plan() -> impl Strategy<Value = Plan> {
    (
        proptest::collection::vec(48 * 16..=72 * 16i64, 1..=3),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        (0usize..3, 6 * 16..=30 * 16i64),
        (0usize..3, 72 * 16..=80 * 16i64),
        30 * 16..=210 * 16i64,
        prop_oneof![
            Just(Source::UserStated),
            Just(Source::Measured),
            Just(Source::Proposed)
        ],
    )
        .prop_map(
            |(spacings, east_pin, free_wall, fix_y, opening, panel, bench_x, prior)| Plan {
                prior,
                spacings,
                east_pin,
                free_wall,
                fix_y,
                opening,
                panel,
                bench_x,
            },
        )
}

fn small(n: usize) -> u8 {
    u8::try_from(n).unwrap_or(u8::MAX)
}

fn wall_id(i: usize) -> Uuid {
    uid(2, small(i + 1))
}

/// Chain link i joins wall i - 1 (or the west datum) to wall i.
fn link_id(i: usize) -> Uuid {
    uid(3, small(i + 1))
}

fn start_node(i: usize) -> Uuid {
    uid(1, 2 * small(i + 1))
}

fn sixteenths(s: i64) -> Length {
    len(s * SIXTEENTH)
}

fn distance(doc: &mut Document, id: Uuid, a: Reference, b: Reference, s: i64) {
    doc.constraints.insert(
        id,
        Constraint {
            kind: ConstraintKind::Distance {
                a,
                b,
                axis: Axis::X,
                value: sixteenths(s),
                tolerance: None,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
}

fn occurrence(
    label: &str,
    element_type: Uuid,
    placement: Placement,
    center: Point,
) -> Result<Occurrence, String> {
    Ok(Occurrence {
        label: Label::try_from(label.to_string()).map_err(|e| e.to_string())?,
        name: None,
        storey: STOREY,
        element_type,
        placement,
        clearance: Clearance {
            front: sourced(0),
            back: sourced(0),
            left: sourced(0),
            right: sourced(0),
        },
        fixed: false,
        overlap_allowed: false,
        light: None,
        center,
    })
}

fn build(p: &Plan) -> Result<Document, String> {
    let mut doc = base();
    let k = p.spacings.len();
    let mut x = 0;
    for (i, s) in p.spacings.iter().enumerate() {
        x += s;
        let w = wall_at(&mut doc, small(i + 1), x / 16);
        let from = match i {
            0 => datum(WEST),
            _ => center(wall_id(i - 1)),
        };
        distance(&mut doc, link_id(i), from, center(w), *s);
    }
    if p.east_pin {
        let last = center(wall_id(k - 1));
        distance(&mut doc, link_id(k), last, datum(EAST), 240 * 16 - x);
    }
    if p.free_wall {
        wall_at(&mut doc, FREE_WALL, FREE_X / 16);
    }
    if p.fix_y {
        fix_y(&mut doc, 20, start_node(0));
    }
    for (i, w) in doc.walls.values_mut().enumerate() {
        w.label = Label::try_from(format!("W-{:03}", i + 1)).map_err(|e| e.to_string())?;
    }
    let (ow, offset) = (p.opening.0 % k, p.opening.1);
    doc.openings.insert(
        OPENING,
        Opening {
            kind: OpeningKind::Window,
            host: wall_id(ow),
            reference: Reference::Node {
                node: start_node(ow),
            },
            anchor: OpeningEdge::Start,
            offset: sourced(offset * SIXTEENTH),
            width: sourced(36 * IN),
            height: sourced(48 * IN),
            sill: sourced(36 * IN),
            start: sixteenths(offset),
            centered: false,
            style: None,
            material: None,
        },
    );
    let (panel_type, bench_type) = (uid(13, 1), uid(13, 2));
    let exact = Authority::UserStatedExact;
    let (w24, d6, h12) = (len(24 * IN), len(6 * IN), len(12 * IN));
    let panel = crate::items::proxy_box("Panel", w24, d6, h12, exact);
    doc.element_types.insert(panel_type, panel);
    let (w48, h30) = (len(48 * IN), len(30 * IN));
    let bench = crate::items::proxy_box("Bench", w48, w24, h30, exact);
    doc.element_types.insert(bench_type, bench);
    let (pw, poff) = (p.panel.0 % k, p.panel.1);
    let mounted = Placement::WallMounted {
        wall: wall_id(pw),
        side: WallSide::Right,
        reference: Reference::Node {
            node: start_node(pw),
        },
        offset: sourced(poff * SIXTEENTH),
        elevation: sourced(0),
    };
    let at = Point {
        x: len(0),
        y: sixteenths(poff),
    };
    doc.occurrences
        .insert(PANEL, occurrence("EQ-001", panel_type, mounted, at)?);
    let floor = Placement::Floor {
        x: sourced(p.bench_x * SIXTEENTH),
        y: sourced(BENCH_Y * SIXTEENTH),
        rotation: QuarterTurns::new(0).ok_or("rotation")?,
        elevation: sourced(0),
    };
    let at = Point {
        x: sixteenths(p.bench_x),
        y: sixteenths(BENCH_Y),
    };
    doc.occurrences
        .insert(BENCH, occurrence("EQ-002", bench_type, floor, at)?);
    for c in doc.constraints.values_mut() {
        c.source = p.prior;
    }
    if let Some(o) = doc.openings.get_mut(&OPENING) {
        o.offset.source = p.prior;
    }
    for o in doc.occurrences.values_mut() {
        match &mut o.placement {
            Placement::WallMounted { offset, .. } => offset.source = p.prior,
            Placement::Floor { x, y, .. } => (x.source, y.source) = (p.prior, p.prior),
            Placement::CeilingMounted { .. } => {}
        }
    }
    // A node holds a source only while Proposed.
    if p.free_wall && p.prior == Source::Proposed {
        for end in [0, 1] {
            if let Some(n) = doc.nodes.get_mut(&uid(1, 2 * FREE_WALL + end)) {
                (n.x_source, n.y_source) = (Some(p.prior), Some(p.prior));
            }
        }
    }
    Ok(doc)
}

/// A command of one of the four kinds in plan terms; `d` is in sixteenths.
#[derive(Debug, Clone)]
enum Op {
    Wall {
        which: usize,
        target: bool,
        absorb: bool,
        d: i64,
    },
    Opening {
        target: bool,
        d: i64,
    },
    Occurrence {
        bench: bool,
        x: bool,
        target: bool,
        d: i64,
    },
    Set {
        which: usize,
        link: usize,
        d: i64,
    },
}

fn op() -> impl Strategy<Value = Op> {
    let d = -12 * 16..=12 * 16i64;
    prop_oneof![
        (0usize..4, any::<bool>(), any::<bool>(), d.clone()).prop_map(
            |(which, target, absorb, d)| Op::Wall {
                which,
                target,
                absorb,
                d
            }
        ),
        (any::<bool>(), d.clone()).prop_map(|(target, d)| Op::Opening { target, d }),
        (any::<bool>(), any::<bool>(), any::<bool>(), d.clone()).prop_map(
            |(bench, x, target, d)| Op::Occurrence {
                bench,
                x,
                target,
                d
            }
        ),
        (0usize..5, 0usize..3, d).prop_map(|(which, link, d)| Op::Set { which, link, d }),
    ]
}

fn motion(target: bool, at: i64, d: i64) -> Motion {
    if target {
        Motion::Target {
            target: sixteenths(at + d),
            source: None,
        }
    } else {
        delta(d * SIXTEENTH)
    }
}

fn set(target: DimensionTarget, s: i64) -> Action {
    Action::SetConstraintValue(SetConstraintValue {
        target,
        value: sixteenths(s),
        status: None,
        source: None,
    })
}

/// `action` with its amount said to be approximate.
fn approximate(mut action: Action) -> Action {
    let proposed = |m: &mut Motion| match m {
        Motion::Delta { source, .. } | Motion::Target { source, .. } => {
            *source = Some(Source::Proposed);
        }
    };
    match &mut action {
        Action::MoveWall(m) => proposed(&mut m.motion),
        Action::MoveOpening(m) => proposed(&mut m.motion),
        Action::MoveOccurrence(m) => proposed(&mut m.motion),
        Action::SetConstraintValue(s) => s.source = Some(Source::Proposed),
        _ => {}
    }
    action
}

fn action(p: &Plan, op: &Op) -> Action {
    let k = p.spacings.len();
    match *op {
        Op::Wall {
            which,
            target,
            absorb,
            d,
        } => {
            let i = which % (k + usize::from(p.free_wall));
            if i == k {
                let free = uid(2, FREE_WALL);
                return move_wall(free, motion(target, FREE_X, d), None, vec![]);
            }
            let at: i64 = p.spacings.iter().take(i + 1).sum();
            let edit = p.east_pin.then(|| link_id(i));
            let absorb = if absorb && !p.east_pin && i + 1 < k {
                vec![link_id(i + 1)]
            } else {
                vec![]
            };
            move_wall(wall_id(i), motion(target, at, d), edit, absorb)
        }
        Op::Opening { target, d } => Action::MoveOpening(MoveOpening {
            opening: OPENING,
            motion: motion(target, p.opening.1, d),
            edit: None,
            absorb: vec![],
        }),
        Op::Occurrence {
            bench,
            x,
            target,
            d,
        } => {
            let (occurrence, axis, at) = match (bench, x) {
                (true, true) => (BENCH, Axis::X, p.bench_x),
                (true, false) => (BENCH, Axis::Y, BENCH_Y),
                (false, _) => (PANEL, Axis::Y, p.panel.1),
            };
            move_occurrence(occurrence, axis, motion(target, at, d))
        }
        Op::Set { which, link, d } => {
            let l = link % k;
            let spacing = p.spacings.get(l).copied().unwrap_or(0);
            match which {
                0 => set(
                    DimensionTarget::Constraint {
                        constraint: link_id(l),
                    },
                    spacing + d,
                ),
                1 => set(
                    DimensionTarget::OpeningOffset { opening: OPENING },
                    p.opening.1 + d,
                ),
                2 => set(
                    DimensionTarget::OccurrenceOffset { occurrence: PANEL },
                    p.panel.1 + d,
                ),
                3 => set(
                    DimensionTarget::OccurrenceCoordinate {
                        occurrence: BENCH,
                        axis: Axis::X,
                    },
                    p.bench_x + d,
                ),
                _ if p.free_wall => set(
                    DimensionTarget::NodeCoordinate {
                        node: uid(1, 2 * FREE_WALL + 1),
                        axis: Axis::Y,
                    },
                    96 * 16 + d,
                ),
                _ => set(
                    DimensionTarget::OccurrenceCoordinate {
                        occurrence: BENCH,
                        axis: Axis::Y,
                    },
                    BENCH_Y + d,
                ),
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// 13.2, 8.4: committing a move or set-value command, approximate or
    /// not, and then its inverse or an undo gives back the document byte
    /// for byte (no acknowledgments: Q-75 (a)).
    #[test]
    fn a_command_then_its_inverse_is_byte_identical(
        p in plan(),
        op in op(),
        vague in any::<bool>(),
    ) {
        let doc = build(&p).map_err(TestCaseError::fail)?;
        let derived = derive(doc).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assume!(derived.violations.is_empty());
        let mut h = History::new(derived.document);
        let before = h.document().clone();
        let action = action(&p, &op);
        let forward = cmd(1, if vague { approximate(action) } else { action });
        prop_assume!(commit_all(&mut h, vec![forward.clone()]).is_ok());
        let mut undone = h.clone();
        let step = propose(&undone, &ProposedAction::Undo)
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        commit(&mut undone, &step, 0, "user")
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(bytes(undone.document()), bytes(&before));
        let undo = inverse(&before, std::slice::from_ref(&forward))
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert!(undo.iter().all(|c| c.action.kind() == "set_constraint_value"));
        commit_all(&mut h, undo).map_err(TestCaseError::fail)?;
        prop_assert_eq!(bytes(h.document()), bytes(&before));
    }
}
