use super::*;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn ids() -> (Uuid, Uuid) {
    (Uuid::from_bytes([1; 16]), Uuid::from_bytes([2; 16]))
}

fn boxes(typed: [&str; 6]) -> [String; 6] {
    typed.map(str::to_string)
}

#[test]
fn blank_boxes_leave_fields_unchanged_and_all_blank_proposes_nothing() {
    let id = Uuid::from_bytes([9; 16]);
    let unit = ProjectUnit::Inches;
    assert_eq!(
        roof_action(id, &boxes(["", " ", "", "", "", ""]), unit),
        Ok(None)
    );
    let Ok(Some(Action::SetRoof(r))) =
        roof_action(id, &boxes(["", "", " 4 : 12 ", "6", "", "0"]), unit)
    else {
        panic!("a roof edit");
    };
    assert_eq!(r.roof, id);
    assert_eq!(r.pitch, Some(Pitch { rise: 4, run: 12 }));
    assert_eq!(r.overhang, Some(Length::from_nanometers(6 * IN)));
    // Zero is left for core to refuse, so the error shown is core's.
    assert_eq!(r.fascia_depth, Some(Length::from_nanometers(0)));
    assert!(r.high_edge_height.is_none() && r.low_edge_height.is_none());
    assert!(r.thickness.is_none());
}

#[test]
fn a_bad_roof_edit_box_names_itself() {
    let id = Uuid::from_bytes([9; 16]);
    let unit = ProjectUnit::Inches;
    for (at, label) in [(0, "high edge height"), (3, "overhang"), (4, "thickness")] {
        let mut typed = boxes(["", "", "", "", "", ""]);
        typed[at] = "wide".to_string();
        let Err(e) = roof_action(id, &typed, unit) else {
            panic!("{label} should not parse");
        };
        assert!(e.starts_with(label), "{e}");
    }
    let Err(e) = roof_action(id, &boxes(["", "", "3:0", "", "", ""]), unit) else {
        panic!("a pitch with no run");
    };
    assert!(e.starts_with("pitch:"), "{e}");
}

fn command(d: &Draft) -> Result<CreateRoof, String> {
    let storey = Uuid::from_bytes([4; 16]);
    match d.command(ProjectUnit::Inches, storey, ids())? {
        Command {
            action: Action::CreateRoof(r),
            ..
        } => Ok(r),
        other => Err(format!("{other:?}")),
    }
}

fn ledgered() -> Draft {
    let mut d = Draft::new(Uuid::from_bytes([9; 16]));
    d.ledger = Some((Uuid::from_bytes([7; 16]), WallSide::Right));
    d.high = "9'".to_string();
    d.low = "8'".to_string();
    d
}

#[test]
fn a_ledger_roof_names_the_face_and_leaves_the_direction_to_core() {
    let mut d = ledgered();
    d.direction = Some(Direction::NegY);
    let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        r.footprint,
        Boundary::FromSpaces {
            spaces: vec![d.space]
        }
    );
    assert_eq!(r.slope_direction, None, "a ledger derives it");
    assert_eq!(
        r.ledger,
        Some(Reference::WallFace {
            wall: Uuid::from_bytes([7; 16]),
            side: WallSide::Right,
            boundary: 0
        })
    );
    assert_eq!(
        r.high_edge_height,
        Some(user_stated(Length::from_nanometers(9 * FT)))
    );
    assert_eq!(
        r.low_edge_height,
        Some(user_stated(Length::from_nanometers(8 * FT)))
    );
    assert_eq!(r.pitch, None);
    // Blank: core's catalog fills them, Proposed.
    assert_eq!(
        (r.overhang, r.thickness, r.fascia_depth),
        (None, None, None)
    );
    d.with_walls = false;
    let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.footprint, Boundary::FromSpace { space: d.space });
}

#[test]
fn without_a_ledger_the_direction_is_chosen_not_guessed() {
    let mut d = ledgered();
    d.ledger = None;
    assert!(command(&d).is_err_and(|e| e.starts_with("slope direction: ")));
    d.direction = Some(Direction::PosX);
    let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((r.slope_direction, r.ledger), (Some(Direction::PosX), None));
}

#[test]
fn a_high_edge_is_needed_unless_a_low_edge_and_a_pitch_give_it() {
    let mut d = ledgered();
    d.high.clear();
    assert!(command(&d).is_err_and(|e| e.starts_with("high edge height: ")));
    d.pitch = "3:12".to_string();
    let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.high_edge_height, None);
    assert_eq!(r.pitch, Some(user_stated(Pitch { rise: 3, run: 12 })));
    d.low.clear();
    assert!(command(&d).is_err());
}

#[test]
fn a_blank_pitch_and_low_edge_are_left_to_core_s_catalog() {
    let mut d = ledgered();
    d.low.clear();
    let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((r.low_edge_height, r.pitch), (None, None));
}

#[test]
fn typed_overhang_thickness_and_fascia_are_user_stated() {
    let mut d = ledgered();
    d.overhang = "12".to_string();
    d.thickness = "5 1/2".to_string();
    d.fascia = "6".to_string();
    let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
    let each = user_stated(Length::from_nanometers(12 * IN));
    assert_eq!(
        r.overhang,
        Some(Overhang {
            pos_x: each.clone(),
            neg_x: each.clone(),
            pos_y: each.clone(),
            neg_y: each
        })
    );
    assert_eq!(
        r.thickness,
        Some(user_stated(Length::from_nanometers(11 * IN / 2)))
    );
    assert_eq!(
        r.fascia_depth,
        Some(user_stated(Length::from_nanometers(6 * IN)))
    );
}

#[test]
fn a_bad_box_names_itself() {
    for (field, prefix) in [
        ("high", "high edge height: "),
        ("low", "low edge height: "),
        ("pitch", "pitch: "),
        ("overhang", "overhang: "),
        ("thickness", "thickness: "),
        ("fascia", "fascia depth: "),
    ] {
        let mut d = ledgered();
        let bad = "x".to_string();
        match field {
            "high" => d.high = bad,
            "low" => d.low = bad,
            "pitch" => d.pitch = bad,
            "overhang" => d.overhang = bad,
            "thickness" => d.thickness = bad,
            _ => d.fascia = bad,
        }
        let e = command(&d);
        assert!(
            e.as_ref().is_err_and(|e| e.starts_with(prefix)),
            "{field}: {e:?}"
        );
    }
    let mut d = ledgered();
    d.thickness = "0".to_string();
    assert!(command(&d).is_err_and(|e| e.starts_with("thickness: ")));
    d.thickness = "-1".to_string();
    assert!(command(&d).is_err());
}

#[test]
fn a_pitch_is_whole_rise_over_a_run_above_zero() {
    assert_eq!(parse_pitch(" 3 : 12 "), Ok(Pitch { rise: 3, run: 12 }));
    assert_eq!(parse_pitch("0:12"), Ok(Pitch { rise: 0, run: 12 }));
    for bad in [
        "", "3", "3/12", "3:", ":12", "a:b", "3:0", "-3:12", "3:12:1", "1.5:12",
    ] {
        assert!(parse_pitch(bad).is_err(), "{bad}");
    }
}

#[test]
fn only_existing_walls_offer_faces_and_each_names_its_coordinate() {
    let (_, doc) = crate::scene::tests::shop("roof-faces");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let faces = ledger_faces(&doc, &scene);
    let existing = doc
        .walls
        .values()
        .filter(|w| w.function == Function::Existing)
        .count();
    assert_eq!(faces.len(), 2 * existing);
    for ((wall, _), _) in &faces {
        assert_eq!(doc.walls[wall].function, Function::Existing);
    }
    let w5 = scene
        .walls
        .iter()
        .find(|w| w.label == "W-005")
        .unwrap_or_else(|| panic!("W-005"));
    let right = faces
        .iter()
        .find(|((id, side), _)| *id == w5.id && *side == WallSide::Right)
        .map(|(_, text)| text.as_str());
    assert_eq!(right, Some("W-005 right face (x = 18'-0\")"));
}
