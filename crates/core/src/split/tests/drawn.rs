//! Drawn splits, the shop fixture and hosted elements.

use super::*;

/// The proposals list what they move and remove, and echo it.
#[test]
fn proposals_list_and_echo_the_consequences() -> Result<(), String> {
    let (doc, [_, _, w3], window) = chain();
    let mut history = History::new(doc);
    let p = propose(
        &history,
        &commands(1, split_action(w3, WallEnd::NodeA, 12 * 16)),
    )
    .map_err(|e| format!("{e:?}"))?;
    let mut moved = vec![window, SAW];
    moved.sort();
    assert_eq!(p.consequences, moved);
    assert_eq!(
            p.echo,
            vec![
                r#"Split W-003 at 1'-0" from node at (24'-0", 0'-0"); new wall W-004 from node at (24'-0", 1'-0") to node at (24'-0", 8'-0"); moves EQ-001, the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to W-004"#
                    .to_string()
            ]
        );
    commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    let p = propose(&history, &commands(2, merge_action(w3, new_id(1, 0))))
        .map_err(|e| format!("{e:?}"))?;
    let mut listed = vec![window, SAW, new_id(1, 1), new_id(1, 2)];
    listed.sort();
    assert_eq!(p.consequences, listed);
    assert_eq!(
            p.echo,
            vec![
                r#"Merge W-003 and W-004 into W-003: also removes node at (24'-0", 1'-0"), the distance from node at (24'-0", 0'-0") to node at (24'-0", 1'-0") along Y (1'-0"); moves EQ-001, the window in W-004 at 1'-0" from node at (24'-0", 1'-0") to W-003"#
                    .to_string()
            ]
        );
    Ok(())
}

/// `split_action` as a drawn run sends it (T-253).
fn drawn(wall: Uuid, from: WallEnd, sixteenths: i64) -> Action {
    Action::SplitWall(SplitWall {
        wall,
        from,
        offset: len(sixteenths * IN / 16),
        keep_length: false,
    })
}

/// T-253: an omitted or true `keep_length` is not written; false is.
#[test]
fn keep_length_defaults_to_true_and_only_false_is_written() -> Result<(), String> {
    let w = uid(2, 3);
    let omitted = serde_json::json!({ "wall": w, "from": "node_a", "offset": 12 });
    let parse = |v: &serde_json::Value| {
        serde_json::from_value::<SplitWall>(v.clone()).map_err(|e| e.to_string())
    };
    let write = |s: &SplitWall| serde_json::to_value(s).map_err(|e| e.to_string());
    let mut said = omitted.clone();
    said["keep_length"] = true.into();
    for v in [&omitted, &said] {
        let s = parse(v)?;
        assert!(s.keep_length);
        assert_eq!(write(&s)?, omitted);
    }
    said["keep_length"] = false.into();
    let s = parse(&said)?;
    assert!(!s.keep_length);
    assert_eq!(write(&s)?, said);
    Ok(())
}

/// `chain`, without the window or the saw as asked.
fn chain_with(window_stays: bool, saw_stays: bool) -> (Document, Uuid) {
    let (mut doc, [_, _, w3], window) = chain();
    if !window_stays {
        doc.openings.remove(&window);
    }
    if !saw_stays {
        doc.occurrences.remove(&SAW);
    }
    (solved(doc), w3)
}

/// T-253: with `keep_length` false the split is the same but for the
/// dimension, which is left out unless an element is re-pointed from the
/// split-off end to the new node.
#[test]
fn a_drawn_split_dimensions_the_cut_only_when_it_repoints() -> Result<(), CommandError> {
    // (window, saw, from, cut in inches, keeps the dimension)
    let cases = [
        (false, false, WallEnd::NodeA, 12, false),
        // Each alone, past a cut measured from its own reference node.
        (true, false, WallEnd::NodeA, 12, true),
        (false, true, WallEnd::NodeA, 12, true),
        // They stay on the near half.
        (true, true, WallEnd::NodeA, 80, false),
        // Re-hosted, but measured from the far node, which they keep.
        (true, true, WallEnd::NodeB, 12, false),
    ];
    for (window, saw, from, at, keeps) in cases {
        let (doc, w3) = chain_with(window, saw);
        let dim = new_id(1, 2);
        let mut expected = run(&doc, 1, split_action(w3, from, at * 16))?;
        if !keeps {
            expected.constraints.remove(&dim);
            expected = solved(expected);
        }
        let after = run(&doc, 1, drawn(w3, from, at * 16))?;
        assert_eq!(after, expected, "{window} {saw} {from:?} {at}");
        let added = after.constraints.len() - doc.constraints.len();
        assert_eq!(added, usize::from(keeps), "{window} {saw} {from:?} {at}");
        // Every element stays exactly where it was.
        for (id, o) in &doc.openings {
            assert_eq!(after.openings.get(id).map(|x| x.start), Some(o.start));
        }
        for (id, o) in &doc.occurrences {
            assert_eq!(after.occurrences.get(id).map(|x| x.center), Some(o.center));
        }
    }
    Ok(())
}

/// T-253: the echo of a drawn split says why it keeps a dimension, and
/// says nothing more when it keeps none; undo gives the document back
/// byte for byte.
#[test]
fn a_drawn_split_says_why_it_keeps_a_dimension_and_undoes() -> Result<(), String> {
    let bytes = |d: &Document| serde_json::to_string(d).map_err(|e| e.to_string());
    let split = r#"Split W-003 at 1'-0" from node at (24'-0", 0'-0"); new wall W-004 from node at (24'-0", 1'-0") to node at (24'-0", 8'-0")"#;
    let why = r#"; moves EQ-001, the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to W-004; keeps the 1'-0" dimension to the new node so that EQ-001, the window in W-003 at 2'-0" from node at (24'-0", 0'-0"), now measured from it, cannot move"#;
    for (elements, echo) in [(true, format!("{split}{why}")), (false, split.to_string())] {
        let (doc, w3) = chain_with(elements, elements);
        let before = bytes(&doc)?;
        let mut history = History::new(doc);
        let p = propose(&history, &commands(1, drawn(w3, WallEnd::NodeA, 12 * 16)))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(p.echo, vec![echo]);
        commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
        assert_ne!(bytes(history.document())?, before);
        history
            .apply_entry(&LogEntry {
                sequence: 2,
                timestamp_ms: 1,
                actor: "test".into(),
                event: Event::Undo,
            })
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(bytes(history.document())?, before);
    }
    Ok(())
}

/// The shop fixture (T-121), replayed from its script, read at compile time.
fn shop() -> History {
    let script = include_str!("../../../../../fixtures/shop/commands.txt");
    let mut history: Option<History> = None;
    for line in script.lines() {
        let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
        match (sub, history.as_mut()) {
            ("new", None) => {
                let id = |k: &str| {
                    serde_json::from_value::<Uuid>(v[k].clone()).unwrap_or_else(|e| panic!("{e}"))
                };
                let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                history = Some(History::new(Document::new(
                    crate::document::Project {
                        id: id("project_id"),
                        name: text("name"),
                        default_unit: crate::units::ProjectUnit::Inches,
                    },
                    crate::document::Building {
                        id: id("building_id"),
                        name: text("building"),
                    },
                )));
            }
            ("apply", Some(h)) => {
                let action: ProposedAction =
                    serde_json::from_value(v["action"].clone()).unwrap_or_else(|e| panic!("{e}"));
                let p = propose(h, &action).unwrap_or_else(|e| panic!("{e:?}"));
                commit(h, &p, 0, "fixture").unwrap_or_else(|e| panic!("{e:?}"));
            }
            _ => panic!("unexpected line {sub}"),
        }
    }
    history.unwrap_or_else(|| panic!("empty script"))
}

fn wall_labeled(doc: &Document, label: &str) -> Uuid {
    doc.walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no {label}"))
}

/// Done when: splitting a wall of the shop fixture and merging the
/// halves again gives a document equal to the original, apart from the
/// retired label and the removed split dimension. W-008 is the existing
/// west wall, running -Y from (2, 430) to (2, 118) in, with windows over
/// y = 234 to 294 and 354 to 390; the cut at y = 326 puts one on each half.
#[test]
fn splitting_and_merging_a_shop_wall_gives_back_the_shop() -> Result<(), String> {
    let mut history = shop();
    let original = history.document().clone();
    let w8 = wall_labeled(&original, "W-008");
    let p = propose(
        &history,
        &commands(1, split_action(w8, WallEnd::NodeA, 104 * 16)),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(!p.blocked(), "{:?}", p.violations);
    assert!(
            p.echo[0].starts_with(
                r#"Split W-008 at 8'-8" from node at (0'-2", 35'-10"); new wall W-016 from node at (0'-2", 27'-2") to node at (0'-2", 9'-10"); moves the window in W-008"#
            ),
            "{}",
            p.echo[0]
        );
    assert_eq!(p.consequences.len(), 1, "one window moves");
    commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    let w16 = wall_labeled(history.document(), "W-016");
    assert_eq!(history.document().walls.len(), original.walls.len() + 1);
    let p = propose(&history, &commands(2, merge_action(w16, w8))).map_err(|e| format!("{e:?}"))?;
    assert!(!p.blocked(), "{:?}", p.violations);
    assert!(p.echo[0].starts_with("Merge W-008 and W-016 into W-008: also removes "));
    commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    let merged = history.document().clone();
    assert_eq!(
        merged.labels.clone().allocate("W").map(|l| l.to_string()),
        Ok("W-017".into())
    );
    assert_eq!(with_labels(merged, &original), original);
    Ok(())
}

/// The world points of every opening's two edges and every occurrence's center.
fn positions(doc: &Document) -> Vec<(Uuid, Point, Point)> {
    let mut out = Vec::new();
    for (id, o) in &doc.openings {
        let Some(n) = doc
            .walls
            .get(&o.host)
            .and_then(|w| doc.nodes.get(&w.node_a))
        else {
            continue;
        };
        let (axis, dir) = doc
            .walls
            .get(&o.host)
            .map_or((Axis::X, 1), |w| along(w.direction));
        let at = |v: i128| {
            let v = Length::from_nanometers(i64::try_from(v).unwrap_or(i64::MAX));
            match axis {
                Axis::X => Point { x: v, y: n.y },
                Axis::Y => Point { x: n.x, y: v },
            }
        };
        let start = i128::from(o.start.nanometers());
        let end = start + dir * i128::from(o.width.value.nanometers());
        out.push((*id, at(start), at(end)));
    }
    for (id, o) in &doc.occurrences {
        out.push((*id, o.center, o.center));
    }
    out
}

/// The shop, solved, with a cabinet mounted on W-008 300 in from its
/// node_a and a 24 in window 5 in from that node (y = 401 to 425 in),
/// so the proptest also covers a wall-mounted occurrence and an opening
/// placed from a node.
fn mounted_shop() -> (Document, Uuid) {
    static SHOP: std::sync::OnceLock<(Document, Uuid)> = std::sync::OnceLock::new();
    SHOP.get_or_init(|| {
        let mut doc = shop().document().clone();
        let w8 = wall_labeled(&doc, "W-008");
        let node = doc.walls.get(&w8).map_or(w8, |w| w.node_a);
        let mut item = doc
            .occurrences
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| panic!("no occurrences"));
        item.placement = Placement::WallMounted {
            wall: w8,
            side: WallSide::Right,
            reference: Reference::Node { node },
            offset: user(300 * IN),
            elevation: user(36 * IN),
        };
        item.overlap_allowed = true;
        doc.occurrences.insert(uid(11, 77), item);
        let mut window = doc
            .openings
            .values()
            .find(|o| o.host == w8)
            .cloned()
            .unwrap_or_else(|| panic!("no window on W-008"));
        window.reference = Reference::Node { node };
        window.anchor = crate::document::OpeningEdge::Start;
        window.offset = user(5 * IN);
        window.width = user(24 * IN);
        doc.openings.insert(uid(10, 77), window);
        (solved(doc), w8)
    })
    .clone()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Done when: every hosted opening and occurrence keeps its exact
    /// world position through a split and a merge, for offsets on the
    /// 1/16 in grid; a cut through a window is refused, and only then.
    #[test]
    fn hosted_elements_keep_their_world_position(
        sixteenths in 1i64..312 * 16,
        from_b in any::<bool>(),
    ) {
        let (doc, w8) = mounted_shop();
        let from = if from_b { WallEnd::NodeB } else { WallEnd::NodeA };
        // W-008 runs -Y from y = 430 in to 118 in.
        let cut = if from_b { 118 * 16 + sixteenths } else { 430 * 16 - sixteenths };
        let through = [(234 * 16, 294 * 16), (354 * 16, 390 * 16), (401 * 16, 425 * 16)]
            .iter()
            .any(|(lo, hi)| *lo < cut && cut < *hi);
        match run(&doc, 1, split_action(w8, from, sixteenths)) {
            Err(CommandError::CannotSplit {
                reason: SplitRefusal::ThroughOpening { .. },
                ..
            }) => prop_assert!(through),
            Err(e) => prop_assert!(false, "{e:?}"),
            Ok(halves) => {
                prop_assert!(!through);
                prop_assert_eq!(along_y(&halves, new_id(1, 1)), cut * IN / 16);
                prop_assert_eq!(positions(&halves), positions(&doc));
                let back = run(&halves, 2, merge_action(w8, new_id(1, 0)))
                    .map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
                prop_assert_eq!(positions(&back), positions(&doc));
                prop_assert_eq!(with_labels(back, &doc), doc);
            }
        }
    }

    /// T-253: a drawn split also keeps every hosted element where it was,
    /// and adds a dimension exactly when it re-points one of them.
    #[test]
    fn a_drawn_split_dimensions_exactly_what_it_repoints(
        sixteenths in 1i64..312 * 16,
        from_b in any::<bool>(),
    ) {
        let (doc, w8) = mounted_shop();
        let from = if from_b { WallEnd::NodeB } else { WallEnd::NodeA };
        if let Ok(after) = run(&doc, 1, drawn(w8, from, sixteenths)) {
            prop_assert_eq!(positions(&after), positions(&doc));
            let node = new_id(1, 1);
            let measured_from_cut = Reference::Node { node };
            let repointed = after.openings.values().any(|o| o.reference == measured_from_cut)
                || after.occurrences.values().any(|o| matches!(
                    &o.placement,
                    Placement::WallMounted { reference, .. } if *reference == measured_from_cut
                ));
            prop_assert_eq!(after.constraints.contains_key(&new_id(1, 2)), repointed);
            prop_assert_eq!(
                after.constraints.len(),
                doc.constraints.len() + usize::from(repointed)
            );
        }
    }
}
