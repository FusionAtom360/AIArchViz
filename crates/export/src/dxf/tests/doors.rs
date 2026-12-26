//! Door leaves, arcs, barn rails and garage tracks on DOOR-SWING (T-553).
//!
//! The fixture is the plan one. Its 4 in walls have their faces 2 in from the
//! centerlines: the south wall (existing, along +X at y = 0), the east wall
//! (along +Y at x = 240), the north wall (along -X at y = 144) and the west
//! wall (demolished).

use super::fixture::*;
use super::*;

/// The barn door's overlap and standoff here, and its leaf thickness (the
/// catalog's 1 3/4 in).
const OVER: i64 = 2 * IN;
const STANDOFF: i64 = 2 * IN;
const LEAF_THICKNESS: i64 = 7 * IN / 4;

fn stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn hinged(hinge: HostEnd, swing_to: WallSide, angle: u32) -> OpeningStyle {
    OpeningStyle::Hinged {
        hinge: stated(hinge),
        swing_to: stated(swing_to),
        swing_angle: stated(angle),
    }
}

/// Adds opening `n` to wall `wall` of the fixture, `offset` and `width` in
/// inches from the wall's node_a.
fn add(
    doc: &mut Document,
    n: u8,
    wall: u8,
    (offset, width): (i64, i64),
    kind: OpeningKind,
    style: OpeningStyle,
) {
    doc.openings.insert(
        uid(10, n),
        Opening {
            kind,
            host: uid(2, wall),
            reference: Reference::Node { node: uid(1, wall) },
            anchor: OpeningEdge::Start,
            offset: user(offset * IN),
            width: user(width * IN),
            height: user(80 * IN),
            sill: user(0),
            start: len(0),
            centered: false,
            style: Some(style),
            material: None,
        },
    );
}

fn derived(doc: Document) -> Document {
    derive(doc)
        .map(|d| d.document)
        .unwrap_or_else(|e| panic!("derive: {e}"))
}

/// One door of each style, and a second hinged door that opens clockwise
/// past 90 degrees, out of the room.
fn doors() -> Document {
    let mut doc = plan();
    if let Some(o) = doc.openings.get_mut(&uid(10, 0)) {
        o.style = Some(hinged(HostEnd::NodeA, WallSide::Left, 90));
    }
    add(
        &mut doc,
        1,
        2,
        (60, 36),
        OpeningKind::Door,
        hinged(HostEnd::NodeA, WallSide::Right, 135),
    );
    let barn = OpeningStyle::Barn {
        slide_toward: stated(HostEnd::NodeB),
        mount_face: stated(WallSide::Left),
        overlap: stated(len(OVER)),
        standoff: stated(len(STANDOFF)),
        rail_height: stated(len(4 * IN)),
        leaf_thickness: Some(stated(len(LEAF_THICKNESS))),
    };
    add(&mut doc, 2, 1, (20, 36), OpeningKind::Door, barn);
    let garage = OpeningStyle::Garage {
        panel_count: stated(4),
        open_to: stated(WallSide::Left),
    };
    add(&mut doc, 3, 0, (120, 96), OpeningKind::Door, garage);
    derived(doc)
}

/// The entities on DOOR-SWING, as (type, group pairs), in file order.
fn on_door_swing(doc: &Document) -> Vec<(String, Vec<(i32, String)>)> {
    let text = write_dxf(doc).unwrap_or_else(|e| panic!("{e}"));
    objects(&text)
        .into_iter()
        .filter(|(t, p)| t != "LAYER" && value(p, 8).as_deref() == Some("DOOR-SWING"))
        .collect()
}

/// The nanometers of every group `code` of an entity.
fn lengths(pairs: &[(i32, String)], code: i32) -> Vec<i64> {
    pairs
        .iter()
        .filter(|(c, _)| *c == code)
        .map(|(_, v)| parse_inches(v).unwrap_or(i64::MIN))
        .collect()
}

/// The points of the entity's `code` (x) and `code + 10` (y) groups.
fn points(pairs: &[(i32, String)], code: i32) -> Vec<(i64, i64)> {
    lengths(pairs, code)
        .into_iter()
        .zip(lengths(pairs, code + 10))
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Drawn {
    Line((i64, i64), (i64, i64)),
    /// Center, radius, start and end angles.
    Arc((i64, i64), i64, String, String),
    /// The lowest and highest corner of a closed four-point polyline.
    Rect((i64, i64), (i64, i64)),
}

fn drawn(doc: &Document) -> Vec<Drawn> {
    on_door_swing(doc)
        .iter()
        .map(|(kind, p)| match kind.as_str() {
            "LINE" => Drawn::Line(points(p, 10)[0], points(p, 11)[0]),
            "ARC" => Drawn::Arc(
                points(p, 10)[0],
                lengths(p, 40)[0],
                value(p, 50).unwrap_or_default(),
                value(p, 51).unwrap_or_default(),
            ),
            "LWPOLYLINE" => {
                let at = points(p, 10);
                assert_eq!(at.len(), 4, "{at:?}");
                assert_eq!(value(p, 70).as_deref(), Some("1"), "not closed");
                let min = at
                    .iter()
                    .copied()
                    .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)));
                let max = at
                    .iter()
                    .copied()
                    .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)));
                Drawn::Rect(min.unwrap_or_default(), max.unwrap_or_default())
            }
            other => panic!("unexpected {other} on DOOR-SWING"),
        })
        .collect()
}

fn inch(x: i64, y: i64) -> (i64, i64) {
    (x * IN, y * IN)
}

fn arc(center: (i64, i64), radius: i64, start: &str, end: &str) -> Drawn {
    Drawn::Arc(center, radius * IN, start.into(), end.into())
}

#[test]
fn golden_doors_dxf() {
    let text = write_dxf(&doors()).unwrap_or_else(|e| panic!("{e}"));
    insta::assert_binary_snapshot!("doors.dxf", text.into_bytes());
}

/// Done when: repeat exports are identical.
#[test]
fn repeat_exports_of_doors_are_identical() {
    assert_eq!(write_dxf(&doors()).ok(), write_dxf(&doors()).ok());
}

#[test]
fn each_style_draws_its_symbol_exactly() {
    // 36 in times cos 45 degrees: 914,400,000 * 0.707106781187 =
    // 646,578,440.7 nm, to the nearest nanometer.
    let diagonal = 646_578_441;
    let thick = STANDOFF + LEAF_THICKNESS;
    let over = OVER;
    let leaf = 36 * IN + 2 * over;
    let face = 238 * IN;
    let got = drawn(&doors());
    let want = [
        // The south door: hinge at x = 48 on the face y = 2, open to 90.
        Drawn::Line(inch(48, 2), inch(48, 38)),
        arc(inch(48, 2), 36, "0.0", "90.0"),
        // The north door: hinge at x = 180 on the face y = 146, closed
        // toward -X, open 135 degrees clockwise, out of the room.
        Drawn::Line(inch(180, 146), (180 * IN + diagonal, 146 * IN + diagonal)),
        arc(inch(180, 146), 36, "45.0", "180.0"),
        // The barn door on the east wall's face x = 238: rail, closed leaf,
        // slid leaf.
        Drawn::Line((face, 20 * IN - over), (face, 56 * IN + leaf)),
        Drawn::Rect((face - thick, 20 * IN - over), (face, 56 * IN + over)),
        Drawn::Rect((face - thick, 56 * IN), (face, 56 * IN + leaf)),
        // The garage track: the width by the height, from the face y = 2.
        Drawn::Rect(inch(120, 2), inch(216, 82)),
    ];
    assert_eq!(got, want);
}

/// The barn leaf's outlines follow its thickness exactly (T-579).
#[test]
fn a_barn_leaf_is_drawn_at_its_thickness() {
    let mut doc = doors();
    if let Some(OpeningStyle::Barn { leaf_thickness, .. }) = doc
        .openings
        .get_mut(&uid(10, 2))
        .and_then(|o| o.style.as_mut())
    {
        *leaf_thickness = Some(stated(len(3 * IN)));
    }
    let thick = STANDOFF + 3 * IN;
    let leaf = 36 * IN + 2 * OVER;
    let face = 238 * IN;
    let got = drawn(&derived(doc));
    for rect in [
        Drawn::Rect((face - thick, 20 * IN - OVER), (face, 56 * IN + OVER)),
        Drawn::Rect((face - thick, 56 * IN), (face, 56 * IN + leaf)),
    ] {
        assert!(got.contains(&rect), "{rect:?} not in {got:?}");
    }
}

#[test]
fn an_independent_reader_reads_the_arcs() {
    let drawing = read(&write_dxf(&doors()).unwrap_or_else(|e| panic!("{e}")));
    let arcs: Vec<(f64, f64, f64)> = drawing
        .entities()
        .filter(|e| e.common.layer == "DOOR-SWING")
        .filter_map(|e| match &e.specific {
            ::dxf::entities::EntityType::Arc(a) => Some((a.radius, a.start_angle, a.end_angle)),
            _ => None,
        })
        .collect();
    assert_eq!(arcs, [(36.0, 0.0, 90.0), (36.0, 45.0, 180.0)]);
}

/// The arc's ends are the closed and open ends of the leaf, for every hinge,
/// face, wall direction and angle.
#[test]
fn the_arc_starts_and_ends_on_the_leaf() {
    let ends = [HostEnd::NodeA, HostEnd::NodeB];
    let faces = [WallSide::Left, WallSide::Right];
    for (wall, hinge, face, angle) in [0, 1, 2].into_iter().flat_map(|w| {
        ends.into_iter().flat_map(move |h| {
            faces
                .into_iter()
                .flat_map(move |f| [1, 90, 137, 180].map(|a| (w, h, f, a)))
        })
    }) {
        let mut doc = plan();
        doc.openings.clear();
        add(
            &mut doc,
            0,
            wall,
            (40, 36),
            OpeningKind::Door,
            hinged(hinge, face, angle),
        );
        let doc = derived(doc);
        let swing = match door_zone(&doc, uid(10, 0)).ok().flatten().map(|z| z.shape) {
            Some(ZoneShape::Swing(s)) => s,
            other => panic!("{other:?}"),
        };
        let got = on_door_swing(&doc);
        let entity = &got[1].1;
        let degrees = |code| -> f64 {
            value(entity, code)
                .and_then(|v| v.parse().ok())
                .unwrap_or(f64::NAN)
        };
        let (start, end) = (degrees(50), degrees(51));
        assert_eq!((end - start).rem_euclid(360.0), f64::from(angle));
        let xy = |p: Point| (p.x.nanometers(), p.y.nanometers());
        let at = |deg: f64| {
            let c = xy(swing.pivot);
            let r = swing.radius.nanometers() as f64;
            (
                c.0 + (r * deg.to_radians().cos()).round() as i64,
                c.1 + (r * deg.to_radians().sin()).round() as i64,
            )
        };
        let near = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
        let (closed, open) = (xy(swing.closed_end), xy(swing.open_end));
        assert!(
            near(at(start), closed) && near(at(end), open)
                || near(at(start), open) && near(at(end), closed),
            "wall {wall} {hinge:?} {face:?} {angle}: {start} to {end}"
        );
    }
}

/// Plain openings, windows and doors on a demolished wall draw no symbol.
#[test]
fn openings_without_a_door_zone_draw_nothing() {
    let mut doc = plan();
    add(
        &mut doc,
        1,
        2,
        (60, 36),
        OpeningKind::Window,
        OpeningStyle::Slider2,
    );
    add(
        &mut doc,
        2,
        3,
        (40, 36),
        OpeningKind::Door,
        hinged(HostEnd::NodeA, WallSide::Left, 90),
    );
    assert_eq!(on_door_swing(&derived(doc)), []);
}

/// The extents and the dimensions clear a leaf that swings out of the plan.
#[test]
fn dimensions_and_extents_clear_an_outward_swing() {
    let text = write_dxf(&doors()).unwrap_or_else(|e| panic!("{e}"));
    let drawing = read(&text);
    // The north door reaches y = 146 + 36 = 182.
    let dimension_line = drawing
        .entities()
        .filter(|e| e.common.layer == "DIMENSIONS")
        .find_map(|e| match &e.specific {
            ::dxf::entities::EntityType::Line(l) if l.p1.y == l.p2.y && l.p1.y > 146.0 => {
                Some(l.p1.y)
            }
            _ => None,
        });
    assert_eq!(dimension_line, Some(182.0 + 24.0));
    assert!(drawing.header.maximum_drawing_extents.y >= 206.0);
}
