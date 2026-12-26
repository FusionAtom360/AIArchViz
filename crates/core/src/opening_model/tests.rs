//! The slider window and the generator table (T-554).

use std::collections::BTreeMap;

use proptest::prelude::*;

use super::*;
use crate::document::{Building, Project, Sourced};
use crate::units::{ProjectUnit, format_length};

mod barn;
mod doors;
mod garage;
mod motion;
mod photos;

const IN: i64 = 25_400_000;

fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn document() -> Document {
    Document::new(
        Project {
            id: Uuid::from_bytes([1; 16]),
            name: "p".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: Uuid::from_bytes([2; 16]),
            name: "b".into(),
        },
    )
}

fn make(
    table: &[OpeningGenerator],
    style: &OpeningStyle,
    width: i64,
    height: i64,
    thickness: i64,
) -> Option<Result<OpeningModel, OpeningModelError>> {
    let document = document();
    opening_model(
        table,
        &OpeningInput {
            document: &document,
            id: Uuid::from_bytes([3; 16]),
            width: len(width),
            height: len(height),
            sill: len(36 * IN),
            wall_thickness: len(thickness),
            style,
        },
    )
}

fn slider(width: i64, height: i64, thickness: i64) -> Result<OpeningModel, OpeningModelError> {
    make(
        OPENING_GENERATORS,
        &OpeningStyle::Slider2,
        width,
        height,
        thickness,
    )
    .expect("slider_2 has a generator")
}

/// The usual window: 3 ft by 4 ft in a 4 1/2 in wall.
fn usual() -> OpeningModel {
    slider(36 * IN, 48 * IN, 4 * IN + IN / 2).unwrap()
}

fn bounds<'a>(solids: impl Iterator<Item = &'a ModelSolid>) -> ([i64; 3], [i64; 3]) {
    let (mut lo, mut hi) = ([i64::MAX; 3], [i64::MIN; 3]);
    for p in solids.flatten().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k].nanometers());
            hi[k] = hi[k].max(p[k].nanometers());
        }
    }
    (lo, hi)
}

fn slot<'a>(model: &'a OpeningModel, name: &str) -> &'a OpeningSlot {
    model.slots.iter().find(|s| s.name == name).expect(name)
}

/// Frame outer box exactly the opening, and every vertex inside it.
fn assert_fills(model: &OpeningModel, width: i64, height: i64, thickness: i64) {
    let (lo, hi) = bounds(slot(model, "frame").solids.iter());
    assert_eq!((lo[0], hi[0]), (-(width / 2), width - width / 2));
    assert_eq!((lo[2], hi[2]), (0, height));
    assert!(hi[1] - lo[1] <= thickness);
    for s in &model.slots {
        let (l, h) = bounds(s.solids.iter());
        for k in 0..3 {
            assert!(
                lo[k] <= l[k] && h[k] <= hi[k],
                "{} leaves the frame",
                s.name
            );
        }
    }
}

/// Every directed edge of a solid is met by its reverse, and the volume
/// seen from the faces is positive.
fn assert_closed_and_outward(model: &OpeningModel) {
    for solid in model.slots.iter().flat_map(|s| &s.solids) {
        let mut edges = BTreeMap::new();
        let mut volume = 0i128;
        for face in solid {
            for (a, b) in face.iter().zip(face.iter().cycle().skip(1)) {
                *edges.entry((*a, *b)).or_insert(0) += 1;
                *edges.entry((*b, *a)).or_insert(0) -= 1;
            }
            let v = |p: &ModelPoint| p.map(|l| i128::from(l.nanometers()) / 1000);
            let a = v(&face[0]);
            for pair in face[1..].windows(2) {
                let (b, c) = (v(&pair[0]), v(&pair[1]));
                volume += a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
            }
        }
        assert!(edges.values().all(|n| *n == 0));
        assert!(volume > 0);
    }
}

#[test]
fn the_slots_are_frame_sash_glass_and_hardware() {
    assert_eq!(usual().slot_names(), ["frame", "sash", "glass", "hardware"]);
    assert_eq!(usual().stored().primitives.len(), 4);
}

#[test]
fn the_frame_fills_the_opening_exactly_and_holds_every_vertex() {
    for (w, h, t) in [
        (36 * IN, 48 * IN, 4 * IN + IN / 2),
        (36 * IN + 1, 48 * IN + 1, 6 * IN + 1),
        (72 * IN, 24 * IN, 12 * IN),
        // A wall thinner than the catalog frame depth.
        (36 * IN, 48 * IN, IN),
    ] {
        let model = slider(w, h, t).unwrap();
        assert_fills(&model, w, h, t);
        assert_closed_and_outward(&model);
    }
}

#[test]
fn the_panes_run_in_two_tracks_and_overlap_at_the_meeting_rail() {
    let model = usual();
    // Glass: the fixed pane toward node_a, the sliding one toward node_b,
    // in separate tracks, the sliding one toward the left face.
    let glass = &slot(&model, "glass").solids;
    assert_eq!(glass.len(), 2);
    let (fixed, sliding) = (bounds(glass[..1].iter()), bounds(glass[1..].iter()));
    assert!(fixed.1[1] < sliding.0[1]);
    assert!(fixed.0[0] < sliding.0[0]);
    // Four rails around each pane.
    let sash = &slot(&model, "sash").solids;
    assert_eq!(sash.len(), 8);
    let (a, b) = (bounds(sash[..4].iter()), bounds(sash[4..].iter()));
    assert_eq!(a.1[1], b.0[1], "the tracks are side by side");
    assert_eq!(a.1[0] - b.0[0], crate::defaults::SASH_WIDTH.nanometers());
    // The lock is on the sliding sash's face, at the meeting rail.
    let (lock_lo, lock_hi) = bounds(slot(&model, "hardware").solids.iter());
    assert_eq!(lock_lo[1], b.1[1]);
    assert!(b.0[0] <= lock_lo[0] && lock_hi[0] <= a.1[0]);
}

#[test]
fn the_same_input_gives_the_same_model() {
    assert_eq!(usual(), usual());
    assert_eq!(usual().stored(), usual().stored());
}

#[test]
fn an_impossible_window_is_refused() {
    let t = 4 * IN;
    for (w, h) in [(5 * IN, 48 * IN), (36 * IN, 4 * IN)] {
        assert!(matches!(
            slider(w, h, t),
            Err(OpeningModelError::DoesNotFit(_))
        ));
    }
    for (w, h, t) in [(0, IN, IN), (IN, -1, IN), (i64::MAX, IN, IN), (IN, IN, 0)] {
        assert!(matches!(
            slider(w, h, t),
            Err(OpeningModelError::BadSize(_))
        ));
    }
    assert!(matches!(
        slider(36 * IN, 48 * IN, 1),
        Err(OpeningModelError::DoesNotFit(_))
    ));
}

#[test]
fn the_window_is_within_the_triangle_budget() {
    let model = usual();
    assert!(model.triangle_count() > 0);
    assert!(model.triangle_count() <= TRIANGLE_BUDGET);
    let indices: usize = model
        .stored()
        .primitives
        .iter()
        .map(|p| p.indices.len())
        .sum();
    assert_eq!(indices, 3 * model.triangle_count());
}

/// A second style, as a later task adds one: an entry in a table.
const SECOND: OpeningGenerator = OpeningGenerator {
    handles: |style| matches!(style, OpeningStyle::Barn { .. }),
    build: |input| {
        let h = input.height;
        Ok(vec![OpeningSlot {
            name: "panel",
            material: usual().slots[0].material.clone(),
            solids: vec![cuboid(
                [len(0), len(0), len(0)],
                [input.width, input.wall_thickness, h],
            )],
        }])
    },
};

/// A style the tables below give a model of their own.
fn barn_style() -> OpeningStyle {
    fn proposed<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            source: crate::document::Source::Proposed,
        }
    }
    OpeningStyle::Barn {
        slide_toward: proposed(crate::document::HostEnd::NodeB),
        mount_face: proposed(crate::document::WallSide::Left),
        overlap: proposed(len(IN)),
        standoff: proposed(len(IN)),
        rail_height: proposed(len(IN)),
        leaf_thickness: None,
    }
}

#[test]
fn a_second_style_needs_only_a_table_entry() {
    assert_eq!(
        make(&OPENING_GENERATORS[..1], &barn_style(), IN, IN, IN),
        None
    );
    let table = [OPENING_GENERATORS[0], SECOND];
    let model = make(&table, &barn_style(), IN, IN, IN).unwrap().unwrap();
    assert_eq!(model.slot_names(), ["panel"]);
    assert_eq!(model.stored().primitives.len(), 1);
    assert_closed_and_outward(&model);
    let slid = make(&table, &OpeningStyle::Slider2, 36 * IN, 48 * IN, 4 * IN);
    assert_eq!(slid.unwrap().unwrap().slot_names().len(), 4);
}

#[test]
fn a_model_over_the_budget_is_refused() {
    let table = [OpeningGenerator {
        handles: |_| true,
        build: |_| {
            let one = cuboid([len(0); 3], [len(1); 3]);
            Ok(vec![OpeningSlot {
                name: "frame",
                material: usual().slots[0].material.clone(),
                solids: vec![one; TRIANGLE_BUDGET / 12 + 1],
            }])
        },
    }];
    assert_eq!(
        make(&table, &barn_style(), IN, IN, IN),
        Some(Err(OpeningModelError::TooManyTriangles))
    );
}

/// The whole mesh of a model, a face per line, in the local frame.
fn listing(model: &OpeningModel) -> String {
    let mut text = String::new();
    for s in &model.slots {
        for (n, solid) in s.solids.iter().enumerate() {
            text.push_str(&format!("{} {n}\n", s.name));
            for face in solid {
                let points: Vec<String> = face
                    .iter()
                    .map(|p| {
                        let [x, y, z] = p.map(format_length);
                        format!("({x}, {y}, {z})")
                    })
                    .collect();
                text.push_str(&format!("  {}\n", points.join(" ")));
            }
        }
    }
    assert!(!text.contains('~'), "a value is off the 1/16 in grid");
    text
}

#[test]
fn golden_slider_2() {
    let text = listing(&usual());
    insta::assert_snapshot!(text);
}

proptest! {
    #[test]
    fn any_size_is_refused_or_fills_the_opening(
        w in -10i64..400 * IN,
        h in -10i64..400 * IN,
        t in -10i64..48 * IN,
    ) {
        if let Ok(model) = slider(w, h, t) {
            assert_fills(&model, w, h, t);
            assert_closed_and_outward(&model);
        }
    }
}
