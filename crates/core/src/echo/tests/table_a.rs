use super::*;

/// The first rows of the table: one row per command kind, plus a target move with an
/// absorber.
pub(super) fn table(
    walls: [Uuid; 3],
    constraints: [Uuid; 3],
    window: Uuid,
) -> Vec<(Action, &'static str)> {
    let [a, b, c] = walls;
    let [_, c2, c3] = constraints;
    vec![
        (
            Action::CreateNode(CreateNode {
                x: l(144 * IN),
                y: l(0),
            }),
            r#"Create a node at (12'-0", 0'-0")"#,
        ),
        (
            Action::CreateWall(CreateWall {
                storey: STOREY,
                node_a: uid(1, 2),
                node_b: uid(1, 4),
                direction: Direction::PosX,
                function: Function::New,
                layers: Some(vec![Layer {
                    material: STUD,
                    thickness: user(4 * IN),
                    core: true,
                }]),
                left_extent: Some(user(2 * IN)),
                base_offset: None,
                top: None,
                join_priority: None,
            }),
            r#"Create wall W-004 on storey "Ground" from node at (10'-0", 0'-0") to node at (18'-0", 0'-0"), toward +X, new; layers 0'-4" material "Stud" (core); left extent 0'-2"; top at the storey height"#,
        ),
        (
            Action::SplitWall(SplitWall {
                wall: c,
                from: WallEnd::NodeA,
                offset: l(12 * IN),
                keep_length: true,
            }),
            r#"Split W-003 at 1'-0" from node at (24'-0", 0'-0"); new wall W-004 from node at (24'-0", 1'-0") to node at (24'-0", 8'-0"); moves the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to W-004"#,
        ),
        // Parallel walls: refused, so only the request is named.
        (
            Action::MergeWalls(MergeWalls { walls: [b, a] }),
            "Merge W-001 and W-002",
        ),
        (
            Action::SetWallLayers(SetWallLayers {
                wall: b,
                layers: vec![
                    Layer {
                        material: STUD,
                        thickness: user(4 * IN),
                        core: true,
                    },
                    Layer {
                        material: OAK,
                        thickness: prop(IN / 2),
                        core: false,
                    },
                ],
                left_extent: user(9 * IN / 4),
            }),
            r#"Set the layers of W-002 to 0'-4" material "Stud" (core), 0'-0 1/2" (Proposed) material "Oak"; left extent 0'-2 1/4""#,
        ),
        (
            Action::MoveWall(MoveWall {
                wall: b,
                reference: center(b),
                motion: Motion::Delta {
                    delta: l(12 * IN),
                    source: None,
                },
                edit: None,
                absorb: vec![],
            }),
            r#"Move W-002 center 1'-0" toward +X"#,
        ),
        (
            Action::MoveWall(MoveWall {
                wall: b,
                reference: center(b),
                motion: Motion::Target {
                    target: l(228 * IN),
                    source: None,
                },
                edit: None,
                absorb: vec![c3],
            }),
            r#"Move W-002 center 1'-0" toward +X, to X = 19'-0", absorbed by the distance from W-002 center to W-003 center along X"#,
        ),
        (
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Door,
                host: a,
                reference: Reference::Node { node: uid(1, 2) },
                anchor: OpeningEdge::Start,
                offset: user(36 * IN),
                width: None,
                height: Some(prop(80 * IN)),
                sill: None,
                centered: false,
            }),
            r#"Create a door in W-001, start edge 3'-0" from node at (10'-0", 0'-0"), height 6'-8" (Proposed)"#,
        ),
        (
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Window,
                host: a,
                reference: Reference::Node { node: uid(1, 2) },
                anchor: OpeningEdge::Center,
                offset: user(0),
                width: None,
                height: None,
                sill: None,
                centered: true,
            }),
            "Create a window in W-001, centered on W-001",
        ),
        (
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Door,
                host: a,
                reference: Reference::WallCenter { wall: a },
                anchor: OpeningEdge::Start,
                offset: user(0),
                width: Some(user(36 * IN)),
                height: None,
                sill: None,
                centered: false,
            }),
            r#"Create a door in W-001, centered on W-001, width 3'-0""#,
        ),
        (
            Action::MoveOpening(MoveOpening {
                opening: window,
                motion: Motion::Delta {
                    delta: l(-6 * IN),
                    source: None,
                },
                edit: None,
                absorb: vec![],
            }),
            r#"Move the window in W-003 at 2'-0" from node at (24'-0", 0'-0") 0'-6" toward -Y"#,
        ),
        (
            Action::PlaceOccurrence(PlaceOccurrence {
                storey: STOREY,
                element_type: SAW_TYPE,
                placement: Placement::Floor {
                    x: user(96 * IN),
                    y: prop(48 * IN),
                    rotation: turns(1),
                    elevation: user(0),
                },
                clearance: None,
                fixed: true,
                overlap_allowed: false,
                light: None,
            }),
            r#"Place EQ-002 (type "Band saw") on storey "Ground", on the floor at (8'-0", 4'-0" (Proposed)), rotated 1 quarter turn, elevation 0'-0"; Fixed"#,
        ),
        (
            Action::MoveOccurrence(MoveOccurrence {
                occurrence: SAW,
                axis: Axis::Y,
                motion: Motion::Delta {
                    delta: l(6 * IN),
                    source: None,
                },
                edit: None,
                absorb: vec![],
            }),
            r#"Move EQ-001 center 0'-6" toward +Y"#,
        ),
        (
            Action::RotateOccurrence(RotateOccurrence {
                occurrence: SAW,
                turns: crate::rotate::Turns::new(2).unwrap_or_else(|| unreachable!()),
            }),
            r#"Rotate EQ-001 180° about its center at (5'-0", 3'-0")"#,
        ),
        (
            Action::DeleteEntity(DeleteEntity {
                entities: crate::delete::EntitySet::new([window]).unwrap_or_else(|| unreachable!()),
            }),
            r#"Delete the window in W-003 at 2'-0" from node at (24'-0", 0'-0")"#,
        ),
        (
            Action::AddConstraint(AddConstraint {
                kind: ConstraintKind::Distance {
                    a: datum(EAST),
                    b: center(c),
                    axis: Axis::X,
                    value: l(48 * IN),
                    tolerance: None,
                },
                status: None,
                source: Source::UserStated,
                provenance: None,
            }),
            r#"Add the distance from datum "East" to W-003 center along X: 4'-0""#,
        ),
        (
            Action::RemoveConstraint(RemoveConstraint { constraint: c2 }),
            r#"Remove the distance from W-001 center to W-002 center along X (8'-0")"#,
        ),
    ]
}
