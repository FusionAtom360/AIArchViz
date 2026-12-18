use super::*;
use crate::scene::{DatumShape, WallShape};
use archviz_core::{Direction, Function, GRID_NM};

const IN: i64 = 25_400_000;

/// T-282: references nothing ties have no computed value, which is said
/// rather than shown as agreeing; a Fixed reads from the origin datum.
#[test]
fn the_residual_text_says_when_there_is_none_and_reads_a_fixed_from_the_origin() {
    let l = |inches: i64| Some(Length::from_nanometers(inches * IN));
    let (_, mut doc) = crate::draw::tests::empty_project("residual-text");
    doc.datums.clear();
    doc.datums.insert(
        uid(1),
        archviz_core::Datum {
            name: "Origin".into(),
            geometry: DatumGeometry::Point {
                x: Length::from_nanometers(12 * IN),
                y: Length::from_nanometers(0),
            },
        },
    );
    let fixed = ConstraintKind::Fixed {
        reference: Reference::Node { node: uid(2) },
        axis: Axis::X,
        value: Length::from_nanometers(36 * IN),
    };
    assert_eq!(
        residual_text(&doc, &fixed, l(36), l(35), l(-1)).as_deref(),
        Some("typed 2'-0\", computed 1'-11\", residual -0'-1\"")
    );
    assert_eq!(
        residual_text(&doc, &fixed, l(36), None, None).as_deref(),
        Some(
            "typed 2'-0\"; no driving dimensions tie its references, so there is no computed value or residual"
        )
    );
    assert_eq!(residual_text(&doc, &fixed, None, None, None), None);
}

fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

/// A +X wall from x 0 to 10 ft, left face at y 2 1/4 in, right at -2 1/4
/// in; a north-south wall; a point datum at the origin and an X line.
fn scene() -> Scene {
    let ft = 12 * IN;
    let h = 9 * IN / 4;
    Scene {
        walls: vec![
            WallShape {
                id: uid(1),
                label: "W-001".into(),
                function: Function::New,
                direction: Direction::PosX,
                footprint: vec![(0, -h), (10 * ft, -h), (10 * ft, h), (0, h)],
                across: Axis::Y,
                left: h,
                right: -h,
                ends: [(0, 0), (10 * ft, 0)],
                nodes: [uid(11), uid(12)],
            },
            WallShape {
                id: uid(2),
                label: "W-002".into(),
                function: Function::New,
                direction: Direction::PosY,
                footprint: vec![
                    (20 * ft - h, 0),
                    (20 * ft + h, 0),
                    (20 * ft + h, ft),
                    (20 * ft - h, ft),
                ],
                across: Axis::X,
                left: 20 * ft - h,
                right: 20 * ft + h,
                ends: [(20 * ft, 0), (20 * ft, ft)],
                nodes: [uid(13), uid(14)],
            },
        ],
        datums: vec![
            DatumShape {
                id: uid(3),
                name: "Origin".into(),
                geometry: DatumGeometry::Point {
                    x: Length::from_nanometers(-5 * ft),
                    y: Length::from_nanometers(-5 * ft),
                },
            },
            DatumShape {
                id: uid(4),
                name: "Grid A".into(),
                geometry: DatumGeometry::XLine {
                    x: Length::from_nanometers(30 * ft),
                },
            },
        ],
        ..Scene::default()
    }
}

mod edges;
mod kinds;
mod picks;
