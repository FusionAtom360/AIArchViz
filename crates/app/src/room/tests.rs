use super::*;

const IN: i64 = 25_400_000;

fn empty() -> Document {
    Document::new(
        archviz_core::Project {
            id: Uuid::from_bytes([1; 16]),
            name: "T".to_string(),
            default_unit: ProjectUnit::Inches,
        },
        archviz_core::Building {
            id: Uuid::from_bytes([2; 16]),
            name: "B".to_string(),
        },
    )
}

fn ids() -> impl FnMut() -> (Uuid, Uuid) {
    let mut n = 0u8;
    move || {
        n += 1;
        (Uuid::from_bytes([n; 16]), Uuid::from_bytes([n + 100; 16]))
    }
}

fn named() -> Draft {
    let mut d = Draft::new((10 * IN, 20 * IN));
    d.name = " Shop ".to_string();
    d
}

#[test]
fn a_room_is_a_space_a_slab_and_a_ceiling_from_that_space() {
    let storey = Uuid::from_bytes([4; 16]);
    let Ok(commands) = named().commands(&empty(), ProjectUnit::Inches, storey, ids()) else {
        panic!("commands");
    };
    assert_eq!(commands.len(), 3);
    let space = Uuid::derive(commands[0].idempotency_key, "command", "0");
    let Action::CreateSpace(s) = &commands[0].action else {
        panic!("space first");
    };
    assert_eq!(s.name, "Shop");
    assert_eq!(s.storey, storey);
    assert_eq!(s.seed.x, Length::from_nanometers(10 * IN));
    assert_eq!(s.seed.y, Length::from_nanometers(20 * IN));
    let (Action::CreateSlab(slab), Action::CreateCeiling(ceiling)) =
        (&commands[1].action, &commands[2].action)
    else {
        panic!("slab then ceiling");
    };
    assert_eq!(
        slab.boundary,
        Boundary::FromSpaces {
            spaces: vec![space]
        }
    );
    assert_eq!(ceiling.boundary, Boundary::FromSpace { space });
    // Blank: core's catalog fills them, Proposed.
    assert!(slab.thickness.is_none() && slab.elevation.is_none());
    assert!(ceiling.thickness.is_none() && ceiling.elevation.is_none());
    let keys: std::collections::BTreeSet<_> =
        commands.iter().map(|c| (c.id, c.idempotency_key)).collect();
    assert_eq!(keys.len(), 3, "each command has its own ids");
}

fn boxes(a: &str, b: &str, c: &str) -> [String; 3] {
    [a.to_string(), b.to_string(), c.to_string()]
}

#[test]
fn blank_boxes_leave_fields_unchanged_and_all_blank_proposes_nothing() {
    let id = Uuid::from_bytes([1; 16]);
    let at = Point {
        x: Length::from_nanometers(10 * IN),
        y: Length::from_nanometers(20 * IN),
    };
    let unit = ProjectUnit::Inches;
    assert_eq!(
        space_action(id, at, &boxes("", " ", ""), unit),
        Ok(None::<Action>)
    );
    let Ok(Some(Action::SetSpace(s))) = space_action(id, at, &boxes(" Den ", "", "-6"), unit)
    else {
        panic!("a space edit");
    };
    assert_eq!(s.name.as_deref(), Some("Den"));
    assert_eq!(
        s.seed,
        Some(Point {
            x: at.x,
            y: Length::from_nanometers(-6 * IN)
        })
    );
    let e = space_action(id, at, &boxes("", "x", ""), unit);
    assert!(e.is_err_and(|e| e.starts_with("seed x: ")));
    let slab = Entity::Slab(id);
    assert_eq!(surface_action(slab, &boxes("", "", ""), unit), Ok(None));
    let Ok(Some(Action::SetSlab(s))) = surface_action(slab, &boxes("", "-2", ""), unit) else {
        panic!("a slab edit");
    };
    assert_eq!(s.thickness, None);
    assert_eq!(s.elevation, Some(Length::from_nanometers(-2 * IN)));
    let Ok(Some(Action::SetCeiling(c))) =
        surface_action(Entity::Ceiling(id), &boxes("1/2", "", ""), unit)
    else {
        panic!("a ceiling edit");
    };
    assert_eq!(c.thickness, Some(Length::from_nanometers(IN / 2)));
    assert_eq!(c.elevation, None);
    // A negative thickness is refused where it is typed.
    let e = surface_action(slab, &boxes("-3", "", ""), unit);
    assert!(e.is_err_and(|e| e.starts_with("thickness: ")));
}

#[test]
fn each_box_adds_its_command_and_a_space_needs_a_name() {
    let storey = Uuid::from_bytes([4; 16]);
    let mut d = named();
    d.slab = false;
    let Ok(commands) = d.commands(&empty(), ProjectUnit::Inches, storey, ids()) else {
        panic!("commands");
    };
    assert!(matches!(commands[1].action, Action::CreateCeiling(_)));
    assert_eq!(commands.len(), 2);
    d.ceiling = false;
    let Ok(commands) = d.commands(&empty(), ProjectUnit::Inches, storey, ids()) else {
        panic!("commands");
    };
    assert_eq!(commands.len(), 1);
    let e = Draft::new((0, 0)).commands(&empty(), ProjectUnit::Inches, storey, ids());
    assert!(e.is_err_and(|e| e.starts_with("name: ")));
}

/// T-247: a draft for an existing space makes only what it lacks, with no
/// CreateSpace and no name, and says why when it can make nothing.
#[test]
fn a_draft_for_an_existing_space_makes_only_its_missing_parts() {
    let storey = Uuid::from_bytes([4; 16]);
    let space = Uuid::from_bytes([9; 16]);
    let mut doc = empty();
    doc.spaces.insert(
        space,
        archviz_core::Space {
            storey,
            name: "Shop".to_string(),
            seed: Point {
                x: Length::from_nanometers(0),
                y: Length::from_nanometers(0),
            },
            boundary: Vec::new(),
            finishes: archviz_core::Finishes {
                floor: None,
                walls: None,
                ceiling: None,
            },
        },
    );
    let mut d = Draft::new((0, 0));
    d.space = Some(space);
    assert_eq!(missing(&doc, space), (true, true));
    let Ok(commands) = d.commands(&doc, ProjectUnit::Inches, storey, ids()) else {
        panic!("commands");
    };
    let [slab, ceiling] = commands.as_slice() else {
        panic!("two commands: {commands:?}");
    };
    assert!(matches!(&slab.action, Action::CreateSlab(s)
            if s.boundary == Boundary::FromSpaces { spaces: vec![space] }));
    assert!(matches!(&ceiling.action, Action::CreateCeiling(c)
            if c.boundary == Boundary::FromSpace { space }));
    d.slab = false;
    d.ceiling = false;
    let e = d.commands(&doc, ProjectUnit::Inches, storey, ids());
    assert_eq!(e, Err("tick Floor slab or Ceiling".to_string()));
    d.space = Some(Uuid::from_bytes([8; 16]));
    let e = d.commands(&doc, ProjectUnit::Inches, storey, ids());
    assert_eq!(e, Err("the space is gone".to_string()));
}

#[test]
fn typed_thickness_and_elevation_are_user_stated() {
    let storey = Uuid::from_bytes([4; 16]);
    let mut d = named();
    d.slab_thickness = "4".to_string();
    d.slab_elevation = "-2".to_string();
    d.ceiling_thickness = "1/2".to_string();
    d.ceiling_elevation = "96".to_string();
    let Ok(commands) = d.commands(&empty(), ProjectUnit::Inches, storey, ids()) else {
        panic!("commands");
    };
    let (Action::CreateSlab(slab), Action::CreateCeiling(ceiling)) =
        (&commands[1].action, &commands[2].action)
    else {
        panic!("slab then ceiling");
    };
    assert_eq!(
        slab.thickness,
        Some(user_stated(Length::from_nanometers(4 * IN)))
    );
    assert_eq!(
        slab.elevation,
        Some(user_stated(Length::from_nanometers(-2 * IN)))
    );
    assert_eq!(
        ceiling.thickness,
        Some(user_stated(Length::from_nanometers(IN / 2)))
    );
    assert_eq!(
        ceiling.elevation,
        Some(user_stated(Length::from_nanometers(96 * IN)))
    );
}

#[test]
fn a_bad_or_non_positive_value_names_its_field() {
    let storey = Uuid::from_bytes([4; 16]);
    for (field, prefix) in [
        ("slab_thickness", "slab thickness: "),
        ("slab_elevation", "slab elevation: "),
        ("ceiling_thickness", "ceiling thickness: "),
        ("ceiling_elevation", "ceiling elevation: "),
    ] {
        let mut d = named();
        match field {
            "slab_thickness" => d.slab_thickness = "x".to_string(),
            "slab_elevation" => d.slab_elevation = "x".to_string(),
            "ceiling_thickness" => d.ceiling_thickness = "x".to_string(),
            _ => d.ceiling_elevation = "x".to_string(),
        }
        let e = d.commands(&empty(), ProjectUnit::Inches, storey, ids());
        assert!(e.as_ref().is_err_and(|e| e.starts_with(prefix)), "{e:?}");
    }
    let mut d = named();
    d.slab_thickness = "0".to_string();
    let e = d.commands(&empty(), ProjectUnit::Inches, storey, ids());
    assert!(e.is_err_and(|e| e.starts_with("slab thickness: ")));
    // A box that is off is not read.
    d.slab = false;
    assert!(
        d.commands(&empty(), ProjectUnit::Inches, storey, ids())
            .is_ok()
    );
}
