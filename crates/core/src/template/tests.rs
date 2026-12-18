use super::*;
use proptest::prelude::*;

const IN: i64 = 25_400_000;

fn l(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn inches(n: i64) -> Length {
    l(n * IN)
}

fn desk() -> Template {
    Template::Desk {
        width: inches(60),
        depth: inches(30),
        height: inches(30),
        top_thickness: inches(1),
        leg_side: inches(2),
    }
}

fn shelving() -> Template {
    Template::ShelvingUnit {
        width: inches(36),
        depth: inches(12),
        height: inches(72),
        panel_thickness: inches(1),
        shelf_count: 5,
    }
}

fn workbench() -> Template {
    Template::Workbench {
        width: inches(72),
        depth: inches(30),
        height: inches(36),
        top_thickness: inches(2),
        leg_side: inches(3),
        lower_shelf_height: inches(8),
    }
}

fn toolbox() -> Template {
    Template::Toolbox {
        width: inches(24),
        depth: inches(10),
        height: inches(12),
        lid_height: inches(3),
    }
}

fn machine() -> Template {
    Template::MachineBox {
        width: inches(40),
        depth: inches(30),
        height: inches(50),
        label: "Press 1".to_string(),
    }
}

fn all() -> Vec<(&'static str, Template)> {
    vec![
        ("desk", desk()),
        ("shelving_unit", shelving()),
        ("workbench", workbench()),
        ("toolbox", toolbox()),
        ("machine_box", machine()),
    ]
}

fn bounds(m: &TemplateMesh) -> ([i64; 3], [i64; 3]) {
    let mut min = [i64::MAX; 3];
    let mut max = [i64::MIN; 3];
    for p in &m.points {
        for a in 0..3 {
            min[a] = min[a].min(p[a].nanometers());
            max[a] = max[a].max(p[a].nanometers());
        }
    }
    (min, max)
}

fn assert_exact(t: &Template) {
    let m = t.mesh().unwrap_or_else(|e| panic!("{e}"));
    let (min, max) = bounds(&m);
    let d = t.dimensions();
    assert!(!m.points.is_empty());
    for a in 0..3 {
        assert_eq!(max[a] - min[a], d[a].nanometers(), "axis {a}");
    }
    assert_eq!(min[2], 0, "base on the floor");
    assert!(min[0] <= 0 && max[0] >= 0 && min[1] <= 0 && max[1] >= 0);
    assert!(
        max[0] + min[0] >= 0 && max[0] + min[0] <= 1,
        "centered in x"
    );
    assert!(
        max[1] + min[1] >= 0 && max[1] + min[1] <= 1,
        "centered in y"
    );
}

/// Six times the signed volume; positive when winding is outward.
fn six_volume(m: &TemplateMesh) -> i128 {
    let p = |i: u32| m.points[i as usize].map(|v| i128::from(v.nanometers()));
    m.triangles
        .iter()
        .map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum()
}

fn vol(w: i64, d: i64, h: i64) -> i128 {
    i128::from(w) * i128::from(d) * i128::from(h)
}

#[test]
fn every_template_has_exactly_its_declared_dimensions() {
    for (_, t) in all() {
        assert_exact(&t);
    }
}

#[test]
fn odd_nanometer_extents_stay_exact() {
    let t = Template::MachineBox {
        width: l(1_000_001),
        depth: l(999_999),
        height: l(7),
        label: "x".to_string(),
    };
    assert_exact(&t);
}

#[test]
fn a_box_has_8_points_and_12_triangles() {
    let m = machine().mesh().unwrap();
    assert_eq!((m.points.len(), m.triangles.len()), (8, 12));
    assert_eq!(m.label.as_deref(), Some("Press 1"));
    let m = toolbox().mesh().unwrap();
    assert_eq!((m.points.len(), m.triangles.len()), (16, 24));
    assert_eq!(m.label, None);
}

#[test]
fn winding_is_outward_and_volumes_are_the_sum_of_the_boxes() {
    let (w, d, h) = (60 * IN, 30 * IN, 30 * IN);
    let (t, s) = (IN, 2 * IN);
    assert_eq!(
        six_volume(&desk().mesh().unwrap()),
        6 * (vol(w, d, t) + 4 * vol(s, s, h - t))
    );
    assert_eq!(
        six_volume(&machine().mesh().unwrap()),
        6 * vol(40 * IN, 30 * IN, 50 * IN)
    );
    assert_eq!(
        six_volume(&toolbox().mesh().unwrap()),
        6 * vol(24 * IN, 10 * IN, 12 * IN)
    );
    // Shelving: 2 sides, a back between them, 5 shelves between the sides.
    let (w, d, h, p) = (36 * IN, 12 * IN, 72 * IN, IN);
    let expect = 2 * vol(p, d, h) + vol(w - 2 * p, p, h) + 5 * vol(w - 2 * p, d - p, p);
    // Shelves overlap the back panel's depth, so only the shelf in front of it counts.
    assert_eq!(six_volume(&shelving().mesh().unwrap()), 6 * expect);
    // Workbench: top, 4 legs under it, a shelf between the legs.
    let (w, d, h, t, s, z) = (72 * IN, 30 * IN, 36 * IN, 2 * IN, 3 * IN, 8 * IN);
    let expect = vol(w, d, t) + 4 * vol(s, s, h - t) + vol(w - 2 * s, d - 2 * s, t);
    let _ = z;
    assert_eq!(six_volume(&workbench().mesh().unwrap()), 6 * expect);
}

#[test]
fn triangles_are_flat_on_an_axis_plane_and_not_degenerate() {
    for (name, t) in all() {
        let m = t.mesh().unwrap();
        for tri in &m.triangles {
            let p: Vec<[i64; 3]> = tri
                .iter()
                .map(|&i| m.points[i as usize].map(Length::nanometers))
                .collect();
            assert!(
                (0..3).any(|a| p[0][a] == p[1][a] && p[1][a] == p[2][a]),
                "{name}: triangle off the axis planes"
            );
            let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let cross = [
                i128::from(u[1]) * i128::from(v[2]) - i128::from(u[2]) * i128::from(v[1]),
                i128::from(u[2]) * i128::from(v[0]) - i128::from(u[0]) * i128::from(v[2]),
                i128::from(u[0]) * i128::from(v[1]) - i128::from(u[1]) * i128::from(v[0]),
            ];
            assert!(cross.iter().any(|c| *c != 0), "{name}: zero-area triangle");
        }
        for tri in &m.triangles {
            assert!(tri.iter().all(|&i| (i as usize) < m.points.len()));
        }
    }
}

#[test]
fn shelves_are_evenly_spaced_with_the_first_on_the_floor_and_last_flush_with_the_top() {
    let m = shelving().mesh().unwrap();
    let zs: std::collections::BTreeSet<i64> = m.points.iter().map(|p| p[2].nanometers()).collect();
    // Shelf bottoms and tops: (72-1)/4 = 17.75 in apart.
    for i in 0..5 {
        let b = i * (71 * IN) / 4;
        assert!(zs.contains(&b), "shelf {i} bottom");
        assert!(zs.contains(&(b + IN)), "shelf {i} top");
    }
    assert_eq!(zs.iter().next_back().copied(), Some(72 * IN));
}

#[test]
fn the_same_input_gives_equal_output() {
    for (_, t) in all() {
        assert_eq!(t.mesh(), t.clone().mesh());
    }
}

#[test]
fn bad_parameters_are_errors_not_panics() {
    let zero = l(0);
    let neg = l(-1);
    let big = inches(100);
    let cases: Vec<Template> = vec![
        Template::MachineBox {
            width: zero,
            depth: inches(1),
            height: inches(1),
            label: "a".into(),
        },
        Template::MachineBox {
            width: inches(1),
            depth: neg,
            height: inches(1),
            label: "a".into(),
        },
        Template::MachineBox {
            width: inches(1),
            depth: inches(1),
            height: inches(1),
            label: "  ".into(),
        },
        Template::MachineBox {
            width: inches(1),
            depth: inches(1),
            height: inches(1),
            label: "x".repeat(65),
        },
        Template::Desk {
            width: inches(60),
            depth: inches(30),
            height: inches(30),
            top_thickness: zero,
            leg_side: inches(2),
        },
        Template::Desk {
            width: inches(60),
            depth: inches(30),
            height: inches(30),
            top_thickness: inches(30),
            leg_side: inches(2),
        },
        Template::Desk {
            width: inches(60),
            depth: inches(30),
            height: inches(30),
            top_thickness: inches(1),
            leg_side: inches(15),
        },
        Template::Desk {
            width: inches(60),
            depth: inches(30),
            height: inches(30),
            top_thickness: inches(1),
            leg_side: big,
        },
        Template::ShelvingUnit {
            width: inches(36),
            depth: inches(12),
            height: inches(72),
            panel_thickness: inches(1),
            shelf_count: 1,
        },
        Template::ShelvingUnit {
            width: inches(36),
            depth: inches(12),
            height: inches(72),
            panel_thickness: inches(1),
            shelf_count: 0,
        },
        Template::ShelvingUnit {
            width: inches(36),
            depth: inches(12),
            height: inches(4),
            panel_thickness: inches(1),
            shelf_count: 5,
        },
        Template::ShelvingUnit {
            width: inches(2),
            depth: inches(12),
            height: inches(72),
            panel_thickness: inches(1),
            shelf_count: 3,
        },
        Template::ShelvingUnit {
            width: inches(36),
            depth: inches(1),
            height: inches(72),
            panel_thickness: inches(1),
            shelf_count: 3,
        },
        Template::Workbench {
            width: inches(72),
            depth: inches(30),
            height: inches(36),
            top_thickness: inches(2),
            leg_side: inches(3),
            lower_shelf_height: zero,
        },
        Template::Workbench {
            width: inches(72),
            depth: inches(30),
            height: inches(36),
            top_thickness: inches(2),
            leg_side: inches(3),
            lower_shelf_height: inches(33),
        },
        Template::Toolbox {
            width: inches(24),
            depth: inches(10),
            height: inches(12),
            lid_height: inches(12),
        },
        Template::Toolbox {
            width: inches(24),
            depth: inches(10),
            height: inches(12),
            lid_height: zero,
        },
        Template::Desk {
            width: l(i64::MAX),
            depth: l(i64::MAX),
            height: l(i64::MAX),
            top_thickness: l(i64::MAX),
            leg_side: l(i64::MAX),
        },
        Template::ShelvingUnit {
            width: l(i64::MAX),
            depth: l(i64::MAX),
            height: l(i64::MAX),
            panel_thickness: l(1),
            shelf_count: u32::MAX,
        },
    ];
    for t in cases {
        assert!(t.mesh().is_err(), "{t:?}");
        assert!(
            t.element_type("x", Authority::ProposedDefault).is_err(),
            "{t:?}"
        );
    }
}

#[test]
fn extreme_valid_dimensions_do_not_overflow() {
    let t = Template::Desk {
        width: l(i64::MAX),
        depth: l(i64::MAX),
        height: l(i64::MAX),
        top_thickness: l(1),
        leg_side: l(1),
    };
    assert_exact(&t);
}

fn text(m: &TemplateMesh) -> String {
    let mut s = String::new();
    if let Some(label) = &m.label {
        s.push_str(&format!("label {label}\n"));
    }
    for p in &m.points {
        s.push_str(&format!(
            "p {} {} {}\n",
            p[0].nanometers(),
            p[1].nanometers(),
            p[2].nanometers()
        ));
    }
    for t in &m.triangles {
        s.push_str(&format!("t {} {} {}\n", t[0], t[1], t[2]));
    }
    s
}

#[test]
fn golden_desk() {
    insta::assert_snapshot!(text(&desk().mesh().unwrap()));
}

#[test]
fn golden_shelving_unit() {
    insta::assert_snapshot!(text(&shelving().mesh().unwrap()));
}

#[test]
fn golden_workbench() {
    insta::assert_snapshot!(text(&workbench().mesh().unwrap()));
}

#[test]
fn golden_toolbox() {
    insta::assert_snapshot!(text(&toolbox().mesh().unwrap()));
}

#[test]
fn golden_machine_box() {
    insta::assert_snapshot!(text(&machine().mesh().unwrap()));
}

proptest! {
    #[test]
    fn valid_desks_and_workbenches_are_exact(
        w in 100i64..4_000_000_000_000, d in 100i64..4_000_000_000_000,
        h in 200i64..4_000_000_000_000, t in 1i64..50, s in 1i64..50,
    ) {
        let desk = Template::Desk { width: l(w), depth: l(d), height: l(h), top_thickness: l(t), leg_side: l(s) };
        assert_exact(&desk);
        let m = desk.mesh().unwrap();
        prop_assert_eq!(six_volume(&m), 6 * (vol(w, d, t) + 4 * vol(s, s, h - t)));
        prop_assert_eq!(desk.mesh(), desk.mesh());
        let bench = Template::Workbench {
            width: l(w), depth: l(d), height: l(h), top_thickness: l(t), leg_side: l(s),
            lower_shelf_height: l(t),
        };
        assert_exact(&bench);
    }

    #[test]
    fn valid_shelving_toolbox_and_machine_are_exact(
        w in 100i64..4_000_000_000_000, d in 100i64..4_000_000_000_000,
        h in 2_000i64..4_000_000_000_000, p in 1i64..50, n in 2u32..40, lid in 1i64..50,
    ) {
        assert_exact(&Template::ShelvingUnit { width: l(w), depth: l(d), height: l(h), panel_thickness: l(p), shelf_count: n });
        assert_exact(&Template::Toolbox { width: l(w), depth: l(d), height: l(h), lid_height: l(lid) });
        assert_exact(&Template::MachineBox { width: l(w), depth: l(d), height: l(h), label: "m".into() });
    }

    #[test]
    fn any_parameters_return_a_result_without_panicking(
        a in any::<i64>(), b in any::<i64>(), c in any::<i64>(), e in any::<i64>(), f in any::<i64>(), n in any::<u32>(),
    ) {
        let _ = Template::Desk { width: l(a), depth: l(b), height: l(c), top_thickness: l(e), leg_side: l(f) }.mesh();
        let _ = Template::Workbench { width: l(a), depth: l(b), height: l(c), top_thickness: l(e), leg_side: l(f), lower_shelf_height: l(a ^ b) }.mesh();
        let _ = Template::ShelvingUnit { width: l(a), depth: l(b), height: l(c), panel_thickness: l(e), shelf_count: n }.mesh();
        let _ = Template::Toolbox { width: l(a), depth: l(b), height: l(c), lid_height: l(e) }.mesh();
    }
}

mod element_type;
