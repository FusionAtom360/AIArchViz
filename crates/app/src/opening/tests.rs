use super::*;

#[test]
fn blank_sizes_are_left_out_and_all_blank_proposes_nothing() {
    let id = Uuid::from_bytes([1; 16]);
    let t = |a: &str, b: &str, c: &str| [a.to_string(), b.to_string(), c.to_string()];
    let unit = ProjectUnit::Inches;
    assert_eq!(resize_action(id, &t("", " ", ""), unit), Ok(None));
    let Ok(Some(Action::SetOpeningSize(s))) = resize_action(id, &t("", "80", ""), unit) else {
        panic!("a size");
    };
    assert_eq!(s.width, None);
    assert_eq!(s.height, Some(Length::from_nanometers(80 * 25_400_000)));
    assert_eq!(s.sill, None);
    let e = resize_action(id, &t("", "", "x"), unit);
    assert!(e.is_err_and(|e| e.starts_with("sill: ")));
}

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn site_at(dir: i64, at: i64) -> Site {
    Site {
        host: Uuid::from_bytes([1; 16]),
        along: Axis::X,
        dir,
        at,
        across: ((at, 0), (at, 1)),
    }
}

#[test]
fn the_offset_is_signed_toward_node_b() {
    let s = site_at(1, 10 * FT);
    assert_eq!(offset(&s, 4 * FT), Some(Length::from_nanometers(6 * FT)));
    assert_eq!(offset(&s, 12 * FT), Some(Length::from_nanometers(-2 * FT)));
    // A host running toward -X counts the other way.
    let s = site_at(-1, 10 * FT);
    assert_eq!(offset(&s, 4 * FT), Some(Length::from_nanometers(-6 * FT)));
    assert_eq!(offset(&s, 12 * FT), Some(Length::from_nanometers(2 * FT)));
}

#[test]
fn the_anchor_is_the_edge_nearer_the_reference() {
    let s = site_at(1, 10 * FT);
    assert_eq!(nearer_edge(&s, 4 * FT), OpeningEdge::Start);
    assert_eq!(nearer_edge(&s, 12 * FT), OpeningEdge::End);
    assert_eq!(nearer_edge(&s, 10 * FT), OpeningEdge::Start);
    let s = site_at(-1, 10 * FT);
    assert_eq!(nearer_edge(&s, 4 * FT), OpeningEdge::End);
    assert_eq!(nearer_edge(&s, 12 * FT), OpeningEdge::Start);
}

/// With the Center anchor, a middle off the 1/16 in grid is shown with ~
/// and refused, not rounded (T-252, Q-104, 5.3).
#[test]
fn a_center_off_the_grid_is_not_rounded() {
    let sixteenth = IN / 16;
    let mut draft = Draft {
        kind: OpeningKind::Door,
        site: site_at(1, 10 * FT),
        host_label: "W-001".to_string(),
        reference: Picked {
            reference: Reference::Node {
                node: Uuid::from_bytes([2; 16]),
            },
            axis: None,
            name: String::new(),
        },
        reference_at: 0,
        anchor: OpeningEdge::Start,
        anchor_chosen: false,
        offset: String::new(),
        width: format_length(Length::from_nanometers(FT + sixteenth)),
        height: String::new(),
        sill: String::new(),
        reference_chosen: false,
        second: Some(Second {
            at: 11 * FT + sixteenth,
            width: String::new(),
        }),
        offset_set: String::new(),
        unit: ProjectUnit::Inches,
    };
    draft.set_anchor(OpeningEdge::Center);
    assert!(draft.offset.starts_with('~'), "{}", draft.offset);
    assert!(
        draft
            .action(ProjectUnit::Inches)
            .is_err_and(|e| e.starts_with("offset: "))
    );
}

/// T-248: text left in the sill box is neither sent nor read for a door.
#[test]
fn a_doors_draft_sends_no_sill() {
    let mut draft = Draft {
        kind: OpeningKind::Door,
        site: site_at(1, 10 * FT),
        host_label: "W-001".to_string(),
        reference: Picked {
            reference: Reference::Node {
                node: Uuid::from_bytes([2; 16]),
            },
            axis: None,
            name: String::new(),
        },
        reference_at: 4 * FT,
        anchor: OpeningEdge::Start,
        anchor_chosen: false,
        offset: "6'".to_string(),
        width: String::new(),
        height: String::new(),
        sill: String::new(),
        reference_chosen: false,
        second: None,
        offset_set: String::new(),
        unit: ProjectUnit::Inches,
    };
    let sill = |d: &Draft| match d.action(ProjectUnit::Inches) {
        Ok(Action::CreateOpening(c)) => Ok(c.sill.map(|s| s.value.nanometers())),
        Ok(other) => panic!("{other:?}"),
        Err(e) => Err(e),
    };
    for typed in ["30", "x"] {
        draft.sill = typed.to_string();
        draft.kind = OpeningKind::Door;
        assert_eq!(sill(&draft), Ok(None), "{typed}");
    }
    draft.sill = "30".to_string();
    for kind in [OpeningKind::Window, OpeningKind::Opening] {
        draft.kind = kind;
        assert_eq!(sill(&draft), Ok(Some(30 * IN)), "{kind:?}");
    }
}
