use super::*;

#[test]
fn the_parser_echoes_or_refuses() {
    let echo = |t: &str| parse_value(t, ProjectUnit::Feet).map(format_length);
    assert_eq!(echo("10'-4 1/2\""), Ok("10'-4 1/2\"".into()));
    assert_eq!(echo("10 ft 4.5 in"), Ok("10'-4 1/2\"".into()));
    assert_eq!(echo("124.5in"), Ok("10'-4 1/2\"".into()));
    assert_eq!(
        echo("12"),
        Ok("12'-0\"".into()),
        "bare numbers in the project unit"
    );
    assert_eq!(
        parse_value("12", ProjectUnit::Inches).map(format_length),
        Ok("1'-0\"".into())
    );
    assert_eq!(echo("0"), Ok("0'-0\"".into()));
    assert_eq!(
        echo("1/32\""),
        Err("finer than 1/16 in; the nearest value is 0'-0\"".into())
    );
    assert_eq!(
        echo("3.03in"),
        Err("finer than 1/16 in; the nearest value is 0'-3\"".into())
    );
    assert_eq!(echo("-2'"), Err("a distance cannot be negative".into()));
    assert!(echo("").is_err());
    assert!(echo("ten feet").is_err());
    assert!(echo("300mm").is_err(), "metric only in asset fields");
    for t in ["7 13/16\"", "1'", "99' 11 15/16\""] {
        let v = parse_value(t, ProjectUnit::Feet).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(v.nanometers() % GRID_NM, 0);
    }
}

#[test]
fn underconstrained_walls_include_walls_with_a_free_end() {
    let doc = crate::interview::tests::four_walls();
    let mut ids = doc.walls.iter();
    let (w1, wall1) = ids
        .next()
        .map(|(k, v)| (*k, v.clone()))
        .unwrap_or_else(|| panic!());
    let (w2, _) = ids
        .next()
        .map(|(k, v)| (*k, v.clone()))
        .unwrap_or_else(|| panic!());
    let solution = serde_json::json!({
        "underconstrained": [
            {"axis": "x", "members": [{"wall": w2}]},
            {"axis": "y", "members": [{"node": wall1.node_a}]},
        ]
    });
    let free = underconstrained_walls(&doc, &solution);
    assert!(free.contains(&w1) && free.contains(&w2));
    let none = underconstrained_walls(&doc, &serde_json::json!({"underconstrained": []}));
    assert!(none.is_empty());
}

#[test]
fn each_kind_picks_in_its_own_way() {
    let s = scene();
    let datum = pick(&s, (-60 * IN, -60 * IN), IN);
    let left = pick(&s, (60 * IN, 2 * IN), IN);
    let right = pick(&s, (60 * IN, -2 * IN), IN);

    // Align: two references on one axis, no value.
    let mut t = DimensionTool::default();
    t.set_kind(Kind::Align);
    assert_eq!(t.kind(), Kind::Align);
    assert_eq!(t.click(left.clone()), Pick::First);
    let Pick::Align(pair) = t.click(right.clone()) else {
        panic!("an Align pair")
    };
    assert_eq!(pair.axis, Axis::Y);
    assert_eq!(
        t.click(None),
        Pick::Refused("no reference there: pick a wall face, wall center or datum")
    );

    // Fixed: one reference with an axis.
    t.set_kind(Kind::Fixed);
    assert!(matches!(t.click(left.clone()), Pick::Fixed(p) if p.axis == Some(Axis::Y)));
    assert_eq!(
        t.click(datum),
        Pick::Refused("a point has no axis: pick a wall face, wall center or datum line")
    );
    assert!(matches!(t.click(None), Pick::Refused(_)));

    // Equal: two Distance dimensions, never references.
    t.set_kind(Kind::Equal);
    assert!(matches!(t.click(left.clone()), Pick::Refused(_)));
    assert_eq!(
        t.click_dimension(uid(7), false),
        Pick::Refused("Equal ties two distance dimensions")
    );
    assert_eq!(t.click_dimension(uid(7), true), Pick::First);
    assert_eq!(t.first_dimension(), Some(uid(7)));
    assert_eq!(
        t.click_dimension(uid(7), true),
        Pick::Refused("pick a second, different dimension")
    );
    assert_eq!(
        t.click_dimension(uid(8), true),
        Pick::Equal([uid(7), uid(8)])
    );
    assert_eq!(t.first_dimension(), None);

    // Changing the kind drops a held pick; a dimension is not a reference.
    t.set_kind(Kind::Distance);
    assert_eq!(t.click(left), Pick::First);
    t.set_kind(Kind::Align);
    assert!(t.first().is_none());
    assert_eq!(
        t.click_dimension(uid(7), true),
        Pick::Refused("pick a reference, not a dimension")
    );
    let _ = right;
}

#[test]
fn the_actions_of_each_kind_state_what_the_user_picked() {
    let (_, doc) = crate::session::dimension_tests::t203_room("kinds-actions");
    let (id, kind) = doc
        .constraints
        .iter()
        .find_map(|(id, c)| match &c.kind {
            ConstraintKind::Distance { value, .. } if value.nanometers() > 0 => {
                Some((*id, c.kind.clone()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("a distance"));
    let ConstraintKind::Distance {
        a, b, axis, value, ..
    } = kind
    else {
        panic!("a distance")
    };
    let ten = Length::from_nanometers(120 * IN);

    // Retyping and the status keep to the constraint named.
    assert_eq!(shown_value(&doc, id), Some(value));
    assert_eq!(
        set_value_action(&doc, id, ten),
        Ok(Action::SetConstraintValue(SetConstraintValue {
            target: DimensionTarget::Constraint { constraint: id },
            value: ten,
            status: None,
            source: None,
        }))
    );
    assert_eq!(
        set_status_action(&doc, id, ConstraintStatus::Reference),
        Ok(Action::SetConstraintValue(SetConstraintValue {
            target: DimensionTarget::Constraint { constraint: id },
            value,
            status: Some(ConstraintStatus::Reference),
            source: None,
        }))
    );
    assert!(set_value_action(&doc, uid(99), ten).is_err());

    // Align and Equal carry no value.
    let named = |reference| Picked {
        reference,
        axis: Some(axis),
        name: String::new(),
    };
    let pair = Pair {
        a: named(a),
        b: named(b),
        axis,
    };
    let Action::AddConstraint(add) = align_action(&pair) else {
        panic!("AddConstraint")
    };
    assert_eq!(add.kind, ConstraintKind::Align { a, b, axis });
    assert_eq!((add.status, add.source), (None, Source::UserStated));
    assert_eq!(
        set_value_action(&doc, uid(1), ten),
        Err("no such dimension".into())
    );
    let Action::AddConstraint(add) = equal_action(uid(1), uid(2)) else {
        panic!("AddConstraint")
    };
    assert_eq!(
        add.kind,
        ConstraintKind::Equal {
            first: uid(1),
            second: uid(2)
        }
    );

    // Fixed is measured from the origin datum, wherever it lies.
    let mut moved = doc.clone();
    for d in moved.datums.values_mut() {
        if d.name == "Origin" {
            d.geometry = DatumGeometry::Point {
                x: Length::from_nanometers(24 * IN),
                y: Length::from_nanometers(36 * IN),
            };
        }
    }
    assert_eq!(origin_coordinate(&moved, Axis::X).nanometers(), 24 * IN);
    assert_eq!(origin_coordinate(&doc, Axis::X).nanometers(), 0);
    let face = |axis| Picked {
        reference: a,
        axis: Some(axis),
        name: String::new(),
    };
    let five = Length::from_nanometers(60 * IN);
    for (axis, origin) in [(Axis::X, 24 * IN), (Axis::Y, 36 * IN)] {
        let Ok(Action::AddConstraint(add)) = fixed_action(&moved, &face(axis), five) else {
            panic!("a Fixed")
        };
        let ConstraintKind::Fixed {
            reference,
            axis: got,
            value,
        } = add.kind
        else {
            panic!("a Fixed")
        };
        assert_eq!((reference, got), (a, axis));
        assert_eq!(value.nanometers(), origin + 60 * IN, "origin plus typed");
        assert_eq!(from_origin(&moved, axis, value), five);
    }
    let point = Picked {
        reference: a,
        axis: None,
        name: String::new(),
    };
    assert!(fixed_action(&doc, &point, five).is_err());
}
