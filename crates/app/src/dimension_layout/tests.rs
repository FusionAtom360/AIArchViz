use super::*;
use crate::session::dimension_tests::t203_room;
use archviz_core::{Constraint, Length, Source};

const IN: i64 = 25_400_000;

/// A layout without ids: what two documents built the same way share.
fn shape(l: &[Placed]) -> Vec<Placed> {
    l.iter()
        .map(|p| Placed {
            constraint: Uuid::from_bytes([0; 16]),
            ..p.clone()
        })
        .collect()
}

fn room(tag: &str) -> (Document, Vec<Placed>) {
    let (_, doc) = t203_room(tag);
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let placed = scene.dimensions.clone();
    assert_eq!(placed, layout(&doc, &scene), "the scene holds the layout");
    (doc, placed)
}

/// Done when: the same document always gives the same layout. The
/// layout of the T-203 room is computed twice, from the document read
/// back from its canonical JSON, and from a second room built by the
/// same steps (other ids, other insertion order of constraints).
#[test]
fn the_same_document_always_gives_the_same_layout() {
    let (doc, placed) = room("layout-a");
    assert_eq!(placed.len(), 4);
    let again = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(layout(&doc, &again), placed);
    let json = archviz_core::to_canonical_json(&doc).unwrap_or_else(|e| panic!("{e}"));
    let back: Document = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
    let scene = Scene::build(&back).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(layout(&back, &scene), placed);
    let (other, other_placed) = room("layout-b");
    assert_ne!(
        doc.constraints.keys().collect::<Vec<_>>(),
        other.constraints.keys().collect::<Vec<_>>(),
        "the second room has its own ids"
    );
    assert_eq!(shape(&other_placed), shape(&placed));
}

/// The T-203 room: the two zero dimensions from the origin datum lie
/// below (X, from the west wall) and left (Y, from the south wall); the
/// 14'-6 1/2" one is below, stacked outside the 0'-0" one, and the
/// 11'-3" one left of the 0'-0" one. Each value as typed.
#[test]
fn the_t203_room_places_its_four_dimensions_outside_the_plan() {
    let (doc, placed) = room("layout-room");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let ((x0, y0), (x1, y1)) = scene.bounds().unwrap_or_else(|| panic!("bounds"));
    let got: Vec<(Axis, Side, usize, &str)> = placed
        .iter()
        .map(|p| (p.axis, p.side, p.row, p.text.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (Axis::X, Side::Below, 0, "0'-0\""),
            (Axis::X, Side::Below, 1, "14'-6 1/2\""),
            (Axis::Y, Side::Left, 0, "0'-0\""),
            (Axis::Y, Side::Left, 1, "11'-3\""),
        ]
    );
    for p in &placed {
        assert_eq!(p.status, ConstraintStatus::Driving);
        let (lo, hi) = match p.axis {
            Axis::X => (x0, x1),
            Axis::Y => (y0, y1),
        };
        for e in p.ends {
            assert!(lo <= e && e <= hi, "{} ends inside the box", p.name);
        }
        for f in p.feet.iter().flatten() {
            let base = match p.side {
                Side::Below => y0,
                Side::Left => x0,
                Side::Above => y1,
                Side::Right => x1,
            };
            assert!(
                matches!(p.side, Side::Below | Side::Left) && *f >= base
                    || matches!(p.side, Side::Above | Side::Right) && *f <= base,
                "{} starts inside the box",
                p.name
            );
        }
    }
    let wide = placed.iter().find(|p| p.text == "14'-6 1/2\"");
    assert_eq!(
        wide.map(|p| p.ends[1] - p.ends[0]),
        Some((14 * 12 + 6) * IN + IN / 2)
    );
}

/// Rows go by value then name; a reference constraint shows its measured
/// value in parentheses; a constraint nearer the top goes above; an off
/// grid value shows the ~.
#[test]
fn rows_sides_and_reference_constraints() {
    let (mut doc, _) = room("layout-rows");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let (south, north) = {
        let mut ws: Vec<_> = scene.walls.iter().filter(|w| w.across == Axis::Y).collect();
        ws.sort_by_key(|w| w.left.min(w.right));
        (ws[0].id, ws[1].id)
    };
    let (west, east) = {
        let mut ws: Vec<_> = scene.walls.iter().filter(|w| w.across == Axis::X).collect();
        ws.sort_by_key(|w| w.left.min(w.right));
        (ws[0].id, ws[1].id)
    };
    let center = |wall| Reference::WallCenter { wall };
    let add = |doc: &mut Document, n: u8, a, b, axis, value: i64, status| {
        doc.constraints.insert(
            Uuid::from_bytes([n; 16]),
            Constraint {
                kind: ConstraintKind::Distance {
                    a,
                    b,
                    axis,
                    value: Length::from_nanometers(value),
                    tolerance: None,
                },
                status,
                source: Source::UserStated,
                provenance: None,
            },
        );
    };
    // West to east center along X, a reference constraint, and north
    // to south center along Y, driving and off the grid.
    add(
        &mut doc,
        0xF1,
        center(west),
        center(east),
        Axis::X,
        IN + 1,
        ConstraintStatus::Reference,
    );
    add(
        &mut doc,
        0xF2,
        center(north),
        center(south),
        Axis::Y,
        IN + 1,
        ConstraintStatus::Driving,
    );
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let l = layout(&doc, &scene);
    let f1 = l
        .iter()
        .find(|p| p.constraint == Uuid::from_bytes([0xF1; 16]))
        .unwrap_or_else(|| panic!());
    // Both walls span the whole height: a tie goes below; its value
    // (1 in + 1 nm) sorts after 0'-0" and before 14'-6 1/2".
    assert_eq!((f1.side, f1.row), (Side::Below, 1));
    assert!(
        f1.text.starts_with('(') && f1.text.ends_with(')'),
        "{}",
        f1.text
    );
    let measured = f1.ends[1] - f1.ends[0];
    assert_eq!(
        f1.text,
        format!("({})", format_length(Length::from_nanometers(measured)))
    );
    let f2 = l
        .iter()
        .find(|p| p.constraint == Uuid::from_bytes([0xF2; 16]))
        .unwrap_or_else(|| panic!());
    assert_eq!((f2.side, f2.row), (Side::Left, 1));
    assert!(f2.text.starts_with('~'), "{}", f2.text);
    // Rows on each side are 0, 1, 2, ... in value order.
    for side in [Side::Below, Side::Left] {
        let on_side: Vec<&Placed> = l.iter().filter(|p| p.side == side).collect();
        for (i, p) in on_side.iter().enumerate() {
            assert_eq!(p.row, i);
        }
    }
    // A dimension between two point datums at the top goes above.
    let top = scene
        .walls
        .iter()
        .find(|w| w.id == north)
        .map(|w| w.left.max(w.right))
        .unwrap_or_default();
    let point = |doc: &mut Document, n: u8, x: i64| {
        let id = Uuid::from_bytes([n; 16]);
        doc.datums.insert(
            id,
            archviz_core::Datum {
                name: format!("High {n}"),
                geometry: DatumGeometry::Point {
                    x: Length::from_nanometers(x),
                    y: Length::from_nanometers(top),
                },
            },
        );
        Reference::Datum { datum: id }
    };
    let (d1, d2) = (point(&mut doc, 0xF3, 0), point(&mut doc, 0xF5, 60 * IN));
    add(
        &mut doc,
        0xF4,
        d1,
        d2,
        Axis::X,
        60 * IN,
        ConstraintStatus::Driving,
    );
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let l = layout(&doc, &scene);
    let f4 = l
        .iter()
        .find(|p| p.constraint == Uuid::from_bytes([0xF4; 16]))
        .unwrap_or_else(|| panic!());
    assert_eq!((f4.side, f4.row), (Side::Above, 0));
    assert_eq!(f4.feet[0], Some(top), "a point datum's foot is the point");
}

/// Align, Equal and Fixed are laid out by the same rules as a Distance:
/// Align and Fixed take rows beside the Distances on their side; an Equal
/// takes none and names the two dimensions it ties.
#[test]
fn align_equal_and_fixed_are_laid_out_beside_the_distances() {
    let (mut doc, placed) = room("layout-kinds");
    assert!(placed.iter().all(|p| p.kind == Kind::Distance));
    // The two zero dimensions from the origin datum, X then Y. They are
    // picked by what they say, never by id: the ids differ on every run
    // and the solver accepts constraints in id order, so a first
    // constraint by id would sometimes be one that the Align and the
    // Fixed below contradict (T-220).
    let mut distances: Vec<(Uuid, ConstraintKind)> = doc
            .constraints
            .iter()
            .filter(|(_, c)| {
                matches!(&c.kind, ConstraintKind::Distance { value, .. } if value.nanometers() == 0)
            })
            .map(|(id, c)| (*id, c.kind.clone()))
            .collect();
    distances.sort_by_key(|(id, k)| match k {
        ConstraintKind::Distance { axis, .. } => (*axis == Axis::Y, *id),
        _ => (true, *id),
    });
    assert_eq!(distances.len(), 2, "one zero dimension on each axis");
    let ConstraintKind::Distance { a, b, axis, .. } = distances[0].1.clone() else {
        panic!("a distance")
    };
    let at = reference_coordinate(&doc, &b, axis).unwrap_or_else(|e| panic!("{e}"));
    let add = |doc: &mut Document, n: u8, kind: ConstraintKind| {
        doc.constraints.insert(
            Uuid::from_bytes([n; 16]),
            Constraint {
                kind,
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
    };
    add(&mut doc, 200, ConstraintKind::Align { a, b, axis });
    add(
        &mut doc,
        201,
        ConstraintKind::Fixed {
            reference: b,
            axis,
            value: at,
        },
    );
    add(
        &mut doc,
        202,
        ConstraintKind::Equal {
            first: distances[0].0,
            second: distances[1].0,
        },
    );
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let all = layout(&doc, &scene);
    assert_eq!(
        all,
        layout(&doc, &scene),
        "the same document, the same layout"
    );
    assert_eq!(all, scene.dimensions);
    let kinds = |k: Kind| all.iter().filter(|p| p.kind == k).collect::<Vec<_>>();
    assert_eq!(kinds(Kind::Distance).len(), 4);
    let (align, fixed, equal) = (kinds(Kind::Align), kinds(Kind::Fixed), kinds(Kind::Equal));
    assert_eq!((align.len(), fixed.len(), equal.len()), (1, 1, 1));
    assert_eq!(align[0].text, "ALIGN");
    assert_eq!(fixed[0].text, format_length(from_origin(&doc, axis, at)));
    assert_eq!(fixed[0].ends[0], origin_coordinate(&doc, axis).nanometers());
    assert_eq!(fixed[0].ends[1], at.nanometers());
    assert_eq!(equal[0].tied, Some([distances[0].0, distances[1].0]));
    assert_eq!(equal[0].text, "=");
    assert_eq!(all.last().map(|p| p.kind), Some(Kind::Equal), "Equals last");
    // Rows on a side are 0, 1, 2 ... with no gap and none shared; an
    // Equal takes none.
    for side in [Side::Below, Side::Above, Side::Left, Side::Right] {
        let mut rows: Vec<usize> = all
            .iter()
            .filter(|p| p.side == side && p.kind != Kind::Equal)
            .map(|p| p.row)
            .collect();
        rows.sort_unstable();
        assert_eq!(rows, (0..rows.len()).collect::<Vec<_>>(), "{side:?}");
    }
    // A Reference Fixed shows its measured value in parentheses.
    doc.constraints
        .get_mut(&Uuid::from_bytes([201; 16]))
        .unwrap_or_else(|| panic!("the Fixed"))
        .status = ConstraintStatus::Reference;
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let text = scene
        .dimensions
        .iter()
        .find(|p| p.kind == Kind::Fixed)
        .map(|p| p.text.clone());
    assert_eq!(
        text,
        Some(format!("({})", format_length(from_origin(&doc, axis, at))))
    );
    let _ = IN;
}
