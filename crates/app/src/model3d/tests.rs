use super::*;
use crate::camera::Mode;
use archviz_core::{Action, Axis, Direction, SetOpeningStyle, StyleRequest, wall_geometry};

const IN: i128 = 25_400_000;
const FT: i128 = 12 * IN;
const SIZE: [f64; 2] = [1280.0, 720.0];

fn shop_model() -> (Document, Model) {
    let (_, doc) = crate::scene::tests::shop("model3d");
    let model = Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    (doc, model)
}

fn fitted(model: &Model) -> Camera {
    let mut c = Camera::default();
    let (lo, hi) = model.bounds().unwrap_or_else(|| panic!("empty"));
    c.fit(lo, hi);
    c
}

/// The pixel of `p`, nudged 3 px `toward` another point and off the
/// pixel grid by a fraction.
fn pointer(c: &Camera, p: P3, toward: P3, frac: [f64; 2]) -> [f64; 2] {
    let a = c.project(p, SIZE).unwrap_or_else(|| panic!("behind"));
    let b = c.project(toward, SIZE).unwrap_or_else(|| panic!("behind"));
    let s = 3.0 / ((b[0] - a[0]).hypot(b[1] - a[1])).max(3.0);
    [
        a[0] + (b[0] - a[0]) * s + frac[0],
        a[1] + (b[1] - a[1]) * s + frac[1],
    ]
}

#[test]
fn measuring_a_known_wall_length_reads_exactly() {
    let (doc, model) = shop_model();
    let geometry = wall_geometry(&doc).unwrap_or_else(|e| panic!("{e}"));
    let mut checked = 0;
    for (id, wall) in &doc.walls {
        let Some(g) = geometry.get(id) else { continue };
        // The wall's longest footprint edge, read from core: a known
        // length, and the top of the solid at its ends.
        let fp: Vec<(i128, i128)> = g
            .footprint
            .iter()
            .map(|p| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers())))
            .collect();
        let n = fp.len();
        let Some((p, q)) = (0..n)
            .map(|i| (fp[i], fp[(i + 1) % n]))
            .max_by_key(|(p, q)| ((q.0 - p.0).abs() + (q.1 - p.1).abs(), *p))
        else {
            continue;
        };
        let known = (q.0 - p.0).abs() + (q.1 - p.1).abs();
        assert!(p.0 == q.0 || p.1 == q.1, "walls are axis-aligned");
        let Some(item) = model.items.iter().position(|i| i.id == *id) else {
            panic!("{} has no solid", wall.label);
        };
        let top = |xy: (i128, i128)| {
            model.items[item]
                .triangles
                .iter()
                .flatten()
                .filter(|v| (v[0], v[1]) == xy)
                .map(|v| v[2])
                .max()
                .unwrap_or_else(|| panic!("{} has no vertex at {xy:?}", wall.label))
        };
        let (a, b) = ([p.0, p.1, top(p)], [q.0, q.1, top(q)]);
        // The middle of the wall's top face, to nudge the pointer into it.
        let tops: Vec<P3> = model.items[item]
            .triangles
            .iter()
            .flatten()
            .filter(|v| v[2] == a[2])
            .copied()
            .collect();
        let middle =
            [0, 1, 2].map(|k| tops.iter().map(|v| v[k]).sum::<i128>() / tops.len() as i128);
        for (orbit, frac) in [((0.0, 0.0), [0.37, -0.29]), ((140.0, 35.0), [-0.41, 0.13])] {
            // Each end framed 8 ft away, as a user zooms in to click it.
            let click = |end: P3| {
                let mut c = fitted(&model);
                c.drag(orbit.0, orbit.1);
                c.look_at(end, 8.0 * FT as f64);
                // Toward the face's middle, 6 in from the corner.
                let span: Vec<f64> = (0..3).map(|k| (middle[k] - end[k]) as f64).collect();
                let k = 6.0 * IN as f64 / span.iter().map(|v| v * v).sum::<f64>().sqrt();
                let toward = [0, 1, 2].map(|i| end[i] + (span[i] * k).round() as i128);
                model.pick_vertex(&c, pointer(&c, end, toward, frac), SIZE)
            };
            let (Some(pa), Some(pb)) = (click(a), click(b)) else {
                continue;
            };
            if pa.0.id != *id || pb.0.id != *id {
                continue;
            }
            let m = Measure { a: pa.1, b: pb.1 };
            assert_eq!((m.a, m.b), (a, b), "{}", wall.label);
            let d = m.distance().unwrap_or_else(|| panic!());
            assert!(d.exact, "{}", wall.label);
            assert_eq!(i128::from(d.length.nanometers()), known);
            assert_eq!(
                d.text(),
                format_length(Length::from_nanometers(known as i64))
            );
            assert!(!d.text().starts_with('~'), "{}", d.text());
            checked += 1;
        }
    }
    assert!(checked >= 4, "only {checked} walls measured");
}

#[test]
fn a_wall_from_two_inches_to_seventy_reads_five_feet_eight() {
    // Exact vertices 68 in apart along X, one raised: the distance and
    // each axis read in feet and inches.
    let m = Measure {
        a: [2 * IN, 2 * IN, 0],
        b: [70 * IN, 2 * IN, 0],
    };
    assert_eq!(m.text(), "5'-8\" (X 5'-8\", Y 0'-0\", Z 0'-0\")");
    let m = Measure {
        a: [0, 0, 0],
        b: [3 * FT, 4 * FT, 0],
    };
    assert_eq!(m.distance().map(|d| d.text()), Some("5'-0\"".to_string()));
    // The diagonal of a 1 in square is irrational: marked ~.
    let m = Measure {
        a: [0, 0, 0],
        b: [IN, IN, 0],
    };
    let d = m.distance().unwrap_or_else(|| panic!());
    assert!(!d.exact);
    assert_eq!(d.length.nanometers(), 35_921_024); // 25.4e6 * sqrt 2 = 35,921,023.9...
    assert!(d.text().starts_with('~'), "{}", d.text());
    // Beyond i128 squares: refused, not wrapped.
    let far = Measure {
        a: [i128::MIN / 2, 0, 0],
        b: [i128::MAX / 2, 0, 0],
    };
    assert_eq!(far.distance(), None);
    assert_eq!(far.text(), "too far to measure");
}

#[test]
fn a_section_keeps_one_side_and_cuts_on_the_plane() {
    let (_, model) = shop_model();
    let at = 4 * FT as i64;
    for keep_below in [true, false] {
        let s = Section {
            axis: 2,
            at,
            keep_below,
        };
        let cut = model.cut(&s);
        let mut cut_walls = 0;
        for item in &cut.items {
            for p in item
                .triangles
                .iter()
                .flatten()
                .chain(item.edges.iter().flatten())
            {
                assert!(s.keeps(p), "{} {p:?}", item.name);
            }
            for p in item.cuts.iter().flatten() {
                assert_eq!(p[2], i128::from(at));
            }
            if item.kind == "wall" && !item.cuts.is_empty() {
                cut_walls += 1;
            }
        }
        let walls = model.items.iter().filter(|i| i.kind == "wall").count();
        assert_eq!(cut_walls, walls, "a plane at 4 ft cuts every wall");
    }
    // X and Y sections too: vertices on the kept side only.
    let (lo, hi) = model.bounds().unwrap_or_else(|| panic!());
    for axis in 0..2 {
        let mid = i64::try_from((lo[axis] + hi[axis]) / 2).unwrap_or(0);
        let s = Section {
            axis,
            at: mid,
            keep_below: false,
        };
        let cut = model.cut(&s);
        assert!(cut.items.iter().any(|i| !i.triangles.is_empty()));
        assert!(
            cut.items
                .iter()
                .flat_map(|i| i.triangles.iter().flatten())
                .all(|p| p[axis] >= i128::from(mid))
        );
    }
}

#[test]
fn crossings_lie_on_the_plane_and_round_half_to_even() {
    let s = Section {
        axis: Axis::X as usize,
        at: 1,
        keep_below: true,
    };
    let x = s.crossing(&[0, 0, 0], &[2, 3, 0]);
    assert_eq!(x, [1, 2, 0]); // y = 1.5, rounded half to even
    let x = s.crossing(&[0, 0, 0], &[2, 5, 0]);
    assert_eq!(x, [1, 2, 0]); // y = 2.5
    let x = s.crossing(&[2, 5, 0], &[0, 0, 0]);
    assert_eq!(x, [1, 2, 0]); // the same from the other end
}

#[test]
fn picking_finds_the_front_element_and_a_section_lets_you_see_inside() {
    let (_, model) = shop_model();
    let mut c = fitted(&model);
    let center = [SIZE[0] / 2.0, SIZE[1] / 2.0];
    let hit = model
        .pick(&c, center, SIZE)
        .unwrap_or_else(|| panic!("nothing under the center"));
    // Cut a foot below where the ray met the model, keeping what is
    // below: what is hit now lies farther along the ray, or nothing is.
    let d = c.ray(center, SIZE);
    let z = c.pose().z.nanometers() as f64 + d[2] * hit.depth;
    let cut = model.cut(&Section {
        axis: 2,
        at: (z - FT as f64).round() as i64,
        keep_below: true,
    });
    let kind = model.items[hit.item].kind;
    assert!(
        cut.pick(&c, center, SIZE)
            .is_none_or(|h| h.depth > hit.depth),
        "{kind}"
    );
    // Walk mode: nothing behind the eye is picked.
    c.mode = Mode::Walk;
    c.drag(0.0, 2e6);
    assert!(cut.pick(&c, center, SIZE).is_none_or(|h| h.depth > 0.0));
}

#[test]
fn every_wall_door_and_slab_has_a_solid() {
    let (doc, model) = shop_model();
    for id in doc.walls.keys().chain(doc.slabs.keys()) {
        assert!(model.items.iter().any(|i| i.id == *id));
    }
    assert!(
        model
            .items
            .iter()
            .all(|i| !i.triangles.is_empty() && !i.edges.is_empty())
    );
}

/// Done when: the 3D view shows the barn model, not a plain slab, and the
/// model follows the leaf thickness exactly (T-579).
#[test]
fn a_barn_door_is_drawn_as_planks_and_a_rail() {
    use crate::test_support::doors::{add_opening, barn, door_room};
    let (_, mut app) = door_room("model3d-barn");
    let id = add_opening(&mut app, Direction::PosX, 4, 3, barn());
    let bounds = |app: &crate::App| {
        let doc = crate::test_support::document(app);
        let model = Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let door = model.items.iter().find(|i| i.id == id).unwrap();
        // A slab is one box of 12 triangles.
        assert!(door.triangles.len() > 200, "{}", door.triangles.len());
        door.bounds().unwrap()
    };
    let (lo, hi) = bounds(&app);
    // The rail spans the 40 in leaf closed (2 in past each jamb of the
    // 36 in door) and slid from the far jamb.
    assert_eq!(hi[0] - lo[0], 78 * IN);
    app.propose_actions(
        "Thickness",
        vec![Action::SetOpeningStyle(SetOpeningStyle {
            opening: id,
            style: Some(StyleRequest::Barn {
                slide_toward: None,
                mount_face: None,
                overlap: None,
                standoff: None,
                rail_height: None,
                leaf_thickness: Some(Length::from_nanometers(3 * 25_400_000)),
            }),
        })],
    );
    crate::test_support::confirm_offscreen(&mut app);
    let (lo3, hi3) = bounds(&app);
    assert_eq!((lo3[0], hi3[0]), (lo[0], hi[0]));
    assert_eq!(hi3[1] - hi[1], 5 * IN / 4);
}
