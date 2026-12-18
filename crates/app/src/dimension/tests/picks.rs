use super::*;

#[test]
fn a_pick_takes_the_nearest_face_or_center() {
    let s = scene();
    let at = |y: i64| pick(&s, (5 * 12 * IN, y), IN).map(|p| p.name);
    assert_eq!(at(2 * IN), Some("W-001 left face".into()));
    assert_eq!(at(-2 * IN), Some("W-001 right face".into()));
    assert_eq!(at(IN / 4), Some("W-001 center".into()));
    assert_eq!(at(3 * IN), Some("W-001 left face".into()), "just outside");
    assert_eq!(at(5 * IN), None, "beyond the tolerance");
    let p = pick(&s, (5 * 12 * IN, -2 * IN), IN).unwrap_or_else(|| panic!());
    assert_eq!(
        p.reference,
        Reference::WallFace {
            wall: uid(1),
            side: WallSide::Right,
            boundary: 0
        }
    );
    assert_eq!(p.axis, Some(Axis::Y));
}

/// T-225: near a wall's end the pick is the node, along the wall's axis,
/// and its mark lies across the wall's end.
#[test]
fn a_wall_end_is_picked_as_its_node_and_marked_across_the_end() {
    let s = scene();
    let ft = 12 * IN;
    let h = 9 * IN / 4;
    let p = pick(&s, (10 * ft - IN / 2, IN), IN).unwrap_or_else(|| panic!("end"));
    assert_eq!(p.reference, Reference::Node { node: uid(12) });
    assert_eq!(p.axis, Some(Axis::X), "the wall's along axis");
    assert_eq!(p.name, "W-001 end at node_b");
    assert_eq!(
        mark(&s, &p),
        Some(Mark::Segment((10 * ft, -h), (10 * ft, h)))
    );
    let a = pick(&s, (IN / 2, 0), IN).unwrap_or_else(|| panic!("start"));
    assert_eq!(a.name, "W-001 end at node_a");
    let north = pick(&s, (20 * ft + IN, 0), IN).unwrap_or_else(|| panic!("north"));
    assert_eq!(north.reference, Reference::Node { node: uid(13) });
    assert_eq!(north.axis, Some(Axis::Y));
    assert_eq!(
        mark(&s, &north),
        Some(Mark::Segment((20 * ft - h, 0), (20 * ft + h, 0)))
    );
    // Along the wall, beyond the tolerance, it is a face again.
    let face = pick(&s, (10 * ft - 2 * IN, 2 * IN), IN).unwrap_or_else(|| panic!("face"));
    assert_eq!(face.name, "W-001 left face");
}

#[test]
fn a_datum_is_picked_before_a_wall() {
    let s = scene();
    let p = pick(&s, (-60 * IN + 7, -60 * IN - 3), IN).unwrap_or_else(|| panic!());
    assert_eq!(p.reference, Reference::Datum { datum: uid(3) });
    assert_eq!(p.axis, None);
    assert_eq!(p.name, "datum \"Origin\"");
    let line = pick(&s, (360 * IN + 5, 1_000 * IN), IN).unwrap_or_else(|| panic!());
    assert_eq!(line.axis, Some(Axis::X));
}

#[test]
fn the_mark_lies_on_the_picked_reference() {
    let s = scene();
    let ft = 12 * IN;
    let h = 9 * IN / 4;
    let mark_at = |p: World| {
        let picked = pick(&s, p, IN).unwrap_or_else(|| panic!("nothing at {p:?}"));
        (picked.name.clone(), mark(&s, &picked))
    };
    assert_eq!(
        mark_at((5 * ft, 2 * IN)),
        (
            "W-001 left face".into(),
            Some(Mark::Segment((0, h), (10 * ft, h)))
        )
    );
    assert_eq!(
        mark_at((5 * ft, -2 * IN)),
        (
            "W-001 right face".into(),
            Some(Mark::Segment((0, -h), (10 * ft, -h)))
        )
    );
    assert_eq!(
        mark_at((5 * ft, IN / 4)),
        (
            "W-001 center".into(),
            Some(Mark::Segment((0, 0), (10 * ft, 0)))
        )
    );
    assert_eq!(
        mark_at((20 * ft + 2 * IN, 6 * IN)),
        (
            "W-002 right face".into(),
            Some(Mark::Segment((20 * ft + h, 0), (20 * ft + h, ft)))
        )
    );
    assert_eq!(
        mark_at((-5 * ft, -5 * ft + 3)),
        (
            "datum \"Origin\"".into(),
            Some(Mark::Point((-5 * ft, -5 * ft)))
        )
    );
    assert_eq!(
        mark_at((30 * ft, 7)),
        ("datum \"Grid A\"".into(), Some(Mark::XLine(30 * ft)))
    );
    let gone = Picked {
        reference: Reference::WallCenter { wall: uid(9) },
        axis: Some(Axis::X),
        name: "W-009 center".into(),
    };
    assert_eq!(mark(&s, &gone), None, "a reference the scene lacks");
}

#[test]
fn two_picks_make_a_pair_on_one_axis() {
    let s = scene();
    let datum = pick(&s, (-60 * IN, -60 * IN), IN);
    let face = pick(&s, (60 * IN, 2 * IN), IN);
    let east = pick(&s, (240 * IN + 2 * IN, 6 * IN), IN);
    let line = pick(&s, (360 * IN, 0), IN);
    let mut t = DimensionTool::default();
    assert_eq!(
        t.click(None),
        Pick::Refused("no reference there: pick a wall face, wall center or datum")
    );
    assert_eq!(t.click(datum.clone()), Pick::First);
    assert_eq!(
        t.click(datum.clone()),
        Pick::Refused("pick a second, different reference")
    );
    let Pick::Ready(pair) = t.click(face.clone()) else {
        panic!()
    };
    assert_eq!(pair.axis, Axis::Y, "the datum takes the wall's axis");
    assert!(t.first().is_none());
    assert_eq!(t.click(face), Pick::First);
    assert_eq!(
        t.click(east.clone()),
        Pick::Refused("the two references lie on different axes")
    );
    assert!(t.first().is_some(), "the first pick is kept");
    t.cancel();
    t.click(east);
    assert!(matches!(
        t.click(line),
        Pick::Ready(Pair { axis: Axis::X, .. })
    ));
    let mut u = DimensionTool::default();
    u.click(datum);
    let other_point = Some(Picked {
        reference: Reference::Datum { datum: uid(9) },
        axis: None,
        name: "datum \"B\"".into(),
    });
    assert_eq!(
        u.click(other_point),
        Pick::Refused("two points: pick a wall for one of them")
    );
}
