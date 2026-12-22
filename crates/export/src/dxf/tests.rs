//! DXF export tests.

mod doors;
mod fixture;

use super::*;
use archviz_core::*;
use fixture::*;
use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

fn written() -> String {
    write_dxf(&plan()).unwrap_or_else(|e| panic!("{e}"))
}

fn read(text: &str) -> ::dxf::Drawing {
    ::dxf::Drawing::load(&mut text.as_bytes()).unwrap_or_else(|e| panic!("independent reader: {e}"))
}

#[test]
fn golden_plan_dxf() {
    insta::assert_binary_snapshot!("plan.dxf", written().into_bytes());
}

/// Done when: an independent DXF reader parses the output.
#[test]
fn an_independent_reader_parses_it() {
    let drawing = read(&written());
    assert_eq!(drawing.header.version, ::dxf::enums::AcadVersion::R2000);
    assert_eq!(
        drawing.header.default_drawing_units,
        ::dxf::enums::Units::Inches
    );
    // $LUNITS 4 is architectural (11.1); this reader names the value 4
    // ArchitecturalStacked because it shares the enum with $DIMLUNIT.
    assert_eq!(drawing.header.unit_format as i32, 4);
    assert_eq!(drawing.header.unit_precision, 4);
    let layers: BTreeSet<String> = drawing.layers().map(|l| l.name.clone()).collect();
    for name in [
        "0",
        "WALLS",
        "WALLS-EXISTING",
        "WALLS-DEMOLISHED",
        "OPENINGS",
        "SLABS",
        "EQUIPMENT",
        "EQUIPMENT-LABELS",
        "DIMENSIONS",
        "DATUMS",
        "DOOR-SWING",
    ] {
        assert!(layers.contains(name), "missing layer {name}: {layers:?}");
    }
    let on = |layer: &str| {
        drawing
            .entities()
            .filter(|e| e.common.layer == layer)
            .count()
    };
    assert_eq!(
        (on("WALLS"), on("WALLS-EXISTING"), on("WALLS-DEMOLISHED")),
        (2, 1, 1)
    );
    assert_eq!(
        (
            on("OPENINGS"),
            on("SLABS"),
            on("EQUIPMENT"),
            on("EQUIPMENT-LABELS")
        ),
        (1, 1, 2, 2)
    );
    let texts: BTreeSet<String> = drawing
        .entities()
        .filter_map(|e| match &e.specific {
            ::dxf::entities::EntityType::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .collect();
    for t in ["EQ-001", "L-001", "20'-0\"", "12'-0\""] {
        assert!(texts.contains(t), "missing text {t}: {texts:?}");
    }
    // Two dimensions, each a dimension line and two extension lines.
    assert_eq!(on("DIMENSIONS"), 2 * 4);
}

/// Done when: coordinates round-trip to the nanometer (within six decimals, Q-53).
#[test]
fn wall_vertices_round_trip_to_the_nanometer() {
    let doc = plan();
    let drawing = read(&write_dxf(&doc).unwrap_or_else(|e| panic!("{e}")));
    let read_back: BTreeSet<(i64, i64)> = drawing
        .entities()
        .filter_map(|e| match &e.specific {
            ::dxf::entities::EntityType::LwPolyline(p) if e.common.layer.starts_with("WALLS") => {
                Some(p.vertices.clone())
            }
            _ => None,
        })
        .flatten()
        .map(|v| {
            (
                (v.x * 25_400_000.0).round() as i64,
                (v.y * 25_400_000.0).round() as i64,
            )
        })
        .collect();
    let expected: BTreeSet<(i64, i64)> = wall_geometry(&doc)
        .unwrap_or_else(|e| panic!("{e}"))
        .values()
        .flat_map(|g| {
            g.footprint
                .iter()
                .map(|p| (p.x.nanometers(), p.y.nanometers()))
        })
        .collect();
    assert_eq!(read_back, expected);
}

/// The objects of a DXF text: (type, group pairs), in file order.
fn objects(text: &str) -> Vec<(String, Vec<(i32, String)>)> {
    let lines: Vec<&str> = text.split("\r\n").collect();
    let mut out: Vec<(String, Vec<(i32, String)>)> = Vec::new();
    for pair in lines.chunks(2) {
        let [code, value] = pair else { continue };
        let code: i32 = code.trim().parse().unwrap_or(-1);
        if code == 0 {
            out.push((value.to_string(), Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push((code, value.to_string()));
        }
    }
    out
}

fn value(pairs: &[(i32, String)], code: i32) -> Option<String> {
    pairs
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, v)| v.clone())
}

/// G-3, first attempt: AutoCAD 2018 refused the file with "Error in
/// LAYER Table. Did not receive PlotStyleName". Every R2000 layer must
/// name the Normal plot style placeholder through group 390.
#[test]
fn every_layer_names_the_normal_plot_style() {
    let objects = objects(&written());
    let handle_of = |kind: &str| -> Vec<String> {
        objects
            .iter()
            .filter(|(t, _)| t == kind)
            .filter_map(|(_, p)| value(p, 5))
            .collect()
    };
    let placeholders = handle_of("ACDBPLACEHOLDER");
    assert_eq!(placeholders.len(), 1);
    let layers: Vec<&Vec<(i32, String)>> = objects
        .iter()
        .filter(|(t, _)| t == "LAYER")
        .map(|(_, p)| p)
        .collect();
    assert_eq!(layers.len(), 11);
    assert!(
        layers
            .iter()
            .any(|l| value(l, 2).as_deref() == Some("DATUMS")),
        "{layers:?}"
    );
    for layer in layers {
        assert_eq!(
            value(layer, 390),
            Some(placeholders[0].clone()),
            "{layer:?}"
        );
    }
    // The placeholder is the default, named Normal, of ACAD_PLOTSTYLENAME.
    let with_default = objects
        .iter()
        .find(|(t, _)| t == "ACDBDICTIONARYWDFLT")
        .map(|(_, p)| p.clone())
        .unwrap_or_default();
    assert_eq!(value(&with_default, 3), Some("Normal".to_string()));
    assert_eq!(value(&with_default, 350), Some(placeholders[0].clone()));
    assert_eq!(value(&with_default, 340), Some(placeholders[0].clone()));
    let root = objects
        .iter()
        .find(|(t, p)| t == "DICTIONARY" && value(p, 330).as_deref() == Some("0"))
        .map(|(_, p)| p.clone())
        .unwrap_or_default();
    let named: Vec<(String, String)> = root
        .iter()
        .zip(root.iter().skip(1))
        .filter(|(a, b)| a.0 == 3 && b.0 == 350)
        .map(|(a, b)| (a.1.clone(), b.1.clone()))
        .collect();
    assert!(
        named.contains(&(
            "ACAD_PLOTSTYLENAME".to_string(),
            value(&with_default, 5).unwrap_or_default()
        )),
        "{named:?}"
    );
}

/// The POINTs on DATUMS by the TEXT label written at each, in
/// nanometers read back from the decimal inches; panics on a POINT with
/// no label or a label on no POINT.
fn datums(text: &str) -> BTreeMap<String, (i64, i64)> {
    let at = |p: &[(i32, String)]| {
        let c = |code| value(p, code).and_then(|v| parse_inches(&v));
        (c(10).unwrap_or(i64::MIN), c(20).unwrap_or(i64::MIN))
    };
    let on_datums = |kind: &str| -> Vec<Vec<(i32, String)>> {
        objects(text)
            .into_iter()
            .filter(|(t, p)| t == kind && value(p, 8).as_deref() == Some("DATUMS"))
            .map(|(_, p)| p)
            .collect()
    };
    let points: BTreeSet<(i64, i64)> = on_datums("POINT").iter().map(|p| at(p)).collect();
    let labels: BTreeMap<String, (i64, i64)> = on_datums("TEXT")
        .iter()
        .map(|p| (value(p, 1).unwrap_or_default(), at(p)))
        .collect();
    let labelled: BTreeSet<(i64, i64)> = labels.values().copied().collect();
    assert_eq!(points, labelled, "every POINT and only POINTs are labeled");
    labels
}

/// T-191 Done when: the L-room DXF read back has F-A to F-D at (0, 0),
/// (240, 0), (240, 96) and (0, 180) in inches, exact to the nanometer,
/// each labeled with its name (S-3, spec 5.4).
#[test]
fn l_room_fiducials_read_back_from_the_dxf() {
    let doc = derive(crate::gltf::tests::l_room(true))
        .map(|d| d.document)
        .unwrap_or_else(|e| panic!("derive: {e}"));
    let text = write_dxf(&doc).unwrap_or_else(|e| panic!("{e}"));
    let expected: BTreeMap<String, (i64, i64)> = [
        ("F-A", (0, 0)),
        ("F-B", (240 * IN, 0)),
        ("F-C", (240 * IN, 96 * IN)),
        ("F-D", (0, 180 * IN)),
    ]
    .into_iter()
    .map(|(n, p)| (n.to_string(), p))
    .collect();
    assert_eq!(datums(&text), expected);
    // An independent reader sees four POINTs on DATUMS.
    let drawing = read(&text);
    let points = drawing
        .entities()
        .filter(|e| e.common.layer == "DATUMS")
        .filter(|e| matches!(e.specific, ::dxf::entities::EntityType::ModelPoint(_)))
        .count();
    assert_eq!(points, 4);
}

/// T-195 Done when: the DXF of a provisional document lists every item
/// of `proposed_items`, in order, on the PROPOSED layer below the
/// drawing, and supplying the values removes the list.
#[test]
fn a_provisional_dxf_lists_its_proposed_items() {
    let doc = crate::gltf::tests::provisional(plan());
    let items = proposed_items(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(items.len(), 2);
    let text = write_dxf(&doc).unwrap_or_else(|e| panic!("{e}"));
    let drawing = read(&text);
    assert!(drawing.layers().any(|l| l.name == "PROPOSED"));
    let notes: Vec<(String, f64, f64)> = drawing
        .entities()
        .filter(|e| e.common.layer == "PROPOSED")
        .filter_map(|e| match &e.specific {
            ::dxf::entities::EntityType::Text(t) => {
                Some((t.value.clone(), t.location.x, t.location.y))
            }
            _ => None,
        })
        .collect();
    let mut expected = vec!["PROVISIONAL MODEL: 2 PROPOSED ITEMS".to_string()];
    for p in &items {
        let name = p.label.clone().unwrap_or_else(|| p.entity.to_string());
        let value = p.proposed_display.clone().unwrap_or_default();
        expected.push(format!("{name} {} = {value}", p.field));
    }
    assert!(
        expected[1..]
            .iter()
            .any(|l| l.ends_with("/layers/0/thickness = 0'-4\""))
    );
    let values: Vec<String> = notes.iter().map(|n| n.0.clone()).collect();
    assert_eq!(values, expected);
    // Left-aligned in one column, top to bottom, below everything else.
    let lowest = drawing
        .entities()
        .filter(|e| e.common.layer != "PROPOSED")
        .filter_map(|e| match &e.specific {
            ::dxf::entities::EntityType::LwPolyline(p) => {
                p.vertices.iter().map(|v| v.y).reduce(f64::min)
            }
            _ => None,
        })
        .reduce(f64::min)
        .unwrap_or(0.0);
    assert!(notes.iter().all(|n| n.1 == notes[0].1 && n.2 < lowest));
    assert!(notes.windows(2).all(|w| w[1].2 < w[0].2));
    // Supplied: the list and its layer are gone, the file is as before.
    let mut supplied = doc;
    for set in supplied.layer_sets.values_mut() {
        for layer in &mut set.layers {
            layer.thickness.source = Source::UserStated;
        }
    }
    for storey in supplied.storeys.values_mut() {
        storey.default_ceiling_height.source = Source::UserStated;
    }
    assert_eq!(write_dxf(&supplied).ok(), Some(written()));
}

/// T-196 Done when: a zero driving Distance, such as the anchors that pin
/// a plan to its origin datum, draws no dimension; every other driving
/// Distance still draws one.
#[test]
fn zero_distances_draw_no_dimension() {
    let mut doc = plan();
    doc.datums.insert(
        uid(4, 0),
        Datum {
            name: "Origin".into(),
            geometry: DatumGeometry::Point {
                x: len(0),
                y: len(0),
            },
        },
    );
    for (n, axis) in [(10u8, Axis::X), (11, Axis::Y)] {
        doc.constraints.insert(
            uid(3, n),
            Constraint {
                kind: ConstraintKind::Distance {
                    a: Reference::Datum { datum: uid(4, 0) },
                    b: Reference::Node { node: uid(1, 0) },
                    axis,
                    value: len(0),
                    tolerance: None,
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
    }
    let doc = derive(doc)
        .map(|d| d.document)
        .unwrap_or_else(|e| panic!("derive: {e}"));
    let drawing = read(&write_dxf(&doc).unwrap_or_else(|e| panic!("{e}")));
    let (mut texts, mut lines) = (Vec::new(), Vec::new());
    for e in drawing
        .entities()
        .filter(|e| e.common.layer == "DIMENSIONS")
    {
        match &e.specific {
            ::dxf::entities::EntityType::Text(t) => texts.push(t.value.clone()),
            ::dxf::entities::EntityType::Line(l) => lines.push(l.clone()),
            _ => {}
        }
    }
    texts.sort();
    assert_eq!(texts, ["12'-0\"", "20'-0\""]);
    assert_eq!(lines.len(), 2 * 3);
    assert!(lines.iter().all(|l| l.p1 != l.p2));
}

#[test]
fn numbers_are_written_with_eight_decimals() {
    assert_eq!(inches(0), "0.00000000");
    assert_eq!(inches(25_400_000), "1.00000000");
    assert_eq!(inches(-12_700_000), "-0.50000000");
    assert_eq!(inches(1), "0.00000004");
    assert_eq!(inches(1_587_500), "0.06250000");
    assert_eq!(parse_inches("-0.50000000"), Some(-12_700_000));
}

proptest! {
    /// Every stored nanometer reads back exactly.
    #[test]
    fn inches_round_trip(nm in -(1i64 << 50)..(1i64 << 50)) {
        prop_assert_eq!(parse_inches(&inches(nm)), Some(nm));
    }
}
