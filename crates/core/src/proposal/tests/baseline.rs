//! Baseline values and flags on edits to existing conditions.

use super::*;

fn commit_commands(history: &mut History, c: Vec<Command>) -> Result<(), String> {
    let p = propose(history, &commands(c)).map_err(|e| e.to_string())?;
    commit(history, &p, 1_000, "user")
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn set_left_extent(n: u8, wall: Uuid, nm: i64) -> Command {
    let user = |nm: i64| Sourced {
        value: Length::from_nanometers(nm),
        source: Source::UserStated,
    };
    cmd(
        n,
        Action::SetWallLayers(crate::command::SetWallLayers {
            wall,
            layers: vec![Layer {
                material: uid(25),
                thickness: user(114_300_000),
                core: true,
            }],
            left_extent: user(nm),
        }),
    )
}

fn baseline_of(p: &Proposal, collection: &str, id: Uuid) -> Option<Vec<BaselineValue>> {
    p.flags.iter().find_map(|f| match f {
        Flag::ExistingConditionEdit {
            collection: c,
            id: i,
            baseline,
        } if c == collection && *i == id => Some(baseline.clone()),
        _ => None,
    })
}

fn baseline_at<'a>(baseline: &'a [BaselineValue], path: &str) -> Option<&'a BaselineValue> {
    baseline.iter().find(|b| b.path == path)
}

#[test]
fn a_second_edit_to_an_existing_wall_shows_the_baseline_value() -> Result<(), String> {
    let (mut doc, wall, _) = with_wall();
    if let Some(w) = doc.walls.get_mut(&wall) {
        w.function = Function::Existing;
    }
    let mut history = History::new(doc);
    // First edit: 2 1/4 in to 2 in.
    commit_commands(&mut history, vec![set_left_extent(1, wall, 50_800_000)])?;
    // Second edit: 2 in to 1 1/2 in.
    let p = propose(
        &history,
        &commands(vec![set_left_extent(2, wall, 38_100_000)]),
    )
    .map_err(|e| e.to_string())?;
    let entry = p
        .diff
        .iter()
        .find(|d| d.collection == "walls" && d.id == Some(wall))
        .ok_or("the wall is not in the diff")?;
    // The diff's before is the head, after the first edit.
    assert_eq!(
        entry
            .before
            .as_ref()
            .map(|v| v["left_extent"]["value"].clone()),
        Some(Value::from(50_800_000_i64))
    );
    let baseline = baseline_of(&p, "walls", wall).ok_or(format!("no flag: {:?}", p.flags))?;
    // One baseline value per changed path.
    let paths: Vec<&str> = baseline.iter().map(|b| b.path.as_str()).collect();
    assert_eq!(paths, entry.changed_paths);
    assert_eq!(
        baseline_at(&baseline, "/left_extent/value"),
        Some(&BaselineValue {
            path: "/left_extent/value".into(),
            value: Some(Value::from(57_150_000_i64)),
            display: Some(Value::String("0'-2 1/4\"".into())),
        })
    );
    Ok(())
}

/// 6.7: moving an existing wall changes the nodes that end it, so the
/// proposal flags each with its baseline position.
#[test]
fn moving_an_existing_wall_flags_its_nodes_with_baseline_positions() -> Result<(), String> {
    let (mut doc, [a, _, c], [c1, _, _], _) = chain();
    for w in doc.walls.values_mut() {
        w.function = Function::New;
    }
    let ends = |doc: &Document, w: Uuid| {
        doc.walls
            .get(&w)
            .map(|w| vec![w.node_a, w.node_b])
            .unwrap_or_default()
    };
    let (a_ends, c_ends) = (ends(&doc, a), ends(&doc, c));
    if let Some(w) = doc.walls.get_mut(&a) {
        w.function = Function::Existing;
    }
    let history = History::new(doc);
    let p = propose(&history, &move_b(Some(c1), vec![], a)).map_err(|e| e.to_string())?;
    let flagged: Vec<(String, Uuid)> = p
        .flags
        .iter()
        .filter_map(|f| match f {
            Flag::ExistingConditionEdit { collection, id, .. } => Some((collection.clone(), *id)),
            Flag::ProposedValue { .. } => None,
        })
        .collect();
    let mut expected: Vec<(String, Uuid)> =
        a_ends.iter().map(|n| ("nodes".to_string(), *n)).collect();
    expected.sort();
    assert_eq!(flagged, expected, "{:?}", p.diff);
    // The new walls that move with it are not flagged.
    assert!(c_ends.iter().all(|n| !flagged.iter().any(|f| f.1 == *n)));
    let baseline = baseline_of(&p, "nodes", a_ends[0]).ok_or("no flag")?;
    let x = baseline_at(&baseline, "/x").ok_or(format!("{baseline:?}"))?;
    assert_eq!(x.value, Some(Value::from(120 * 25_400_000_i64)));
    assert_eq!(x.display, Some(Value::from("10'-0\"")));
    Ok(())
}

/// DEC-15: demolishing an existing wall is an ExistingConditionEdit that
/// shows the baseline function; nothing but the function changes.
#[test]
fn demolishing_an_existing_wall_flags_it_with_its_baseline_function() -> Result<(), String> {
    let (mut doc, wall, _) = with_wall();
    if let Some(w) = doc.walls.get_mut(&wall) {
        w.function = Function::Existing;
    }
    let history = History::new(doc);
    let demolish = cmd(
        1,
        Action::SetWallFunction(crate::command::SetWallFunction {
            wall,
            function: Function::Demolished,
        }),
    );
    let p = propose(&history, &commands(vec![demolish])).map_err(|e| e.to_string())?;
    let entry = p
        .diff
        .iter()
        .find(|d| d.collection == "walls" && d.id == Some(wall))
        .ok_or("the wall is not in the diff")?;
    assert_eq!(entry.changed_paths, ["/function"]);
    assert_eq!(p.diff.len(), 1, "{:?}", p.diff);
    let baseline = baseline_of(&p, "walls", wall).ok_or(format!("no flag: {:?}", p.flags))?;
    assert_eq!(
        baseline,
        [BaselineValue {
            path: "/function".into(),
            value: Some(Value::from("existing")),
            display: Some(Value::from("existing")),
        }]
    );
    // An unknown wall is refused.
    let unknown = cmd(
        2,
        Action::SetWallFunction(crate::command::SetWallFunction {
            wall: uid(99),
            function: Function::New,
        }),
    );
    assert!(propose(&history, &commands(vec![unknown])).is_err());
    Ok(())
}

#[test]
fn an_existing_wall_added_later_uses_its_own_first_committed_state() -> Result<(), String> {
    let (doc, _, a) = with_wall();
    let mut history = History::new(doc);
    let node = cmd(1, create_node(0, 10 * 304_800_000));
    let c = Uuid::derive(node.idempotency_key, "command", "0");
    commit_commands(&mut history, vec![node])?;
    let create = cmd(
        2,
        Action::CreateWall(crate::create::CreateWall {
            storey: uid(23),
            node_a: a,
            node_b: c,
            direction: Direction::PosY,
            function: Function::Existing,
            layers: None,
            left_extent: None,
            base_offset: None,
            top: None,
            join_priority: None,
        }),
    );
    let wall = Uuid::derive(create.idempotency_key, "command", "0");
    commit_commands(&mut history, vec![create])?;
    let first = history
        .document()
        .walls
        .get(&wall)
        .map(|w| w.left_extent.value.nanometers())
        .ok_or("the wall was not created")?;
    assert_ne!(first, 50_800_000);
    commit_commands(&mut history, vec![set_left_extent(3, wall, 50_800_000)])?;
    let p = propose(
        &history,
        &commands(vec![set_left_extent(4, wall, 38_100_000)]),
    )
    .map_err(|e| e.to_string())?;
    let baseline = baseline_of(&p, "walls", wall).ok_or(format!("no flag: {:?}", p.flags))?;
    assert_eq!(
        baseline_at(&baseline, "/left_extent/value").map(|b| (&b.value, &b.display)),
        Some((
            &Some(Value::from(first)),
            &Some(Value::String(format_length(Length::from_nanometers(first))))
        ))
    );
    Ok(())
}

#[test]
fn a_proposal_touching_no_existing_element_has_no_such_flag() -> Result<(), String> {
    let is_existing_edit = |f: &Flag| matches!(f, Flag::ExistingConditionEdit { .. });
    // A door on a new wall.
    let (doc, wall, a) = with_wall();
    let p = propose(&History::new(doc), &commands(vec![door(1, wall, a, 4)]))
        .map_err(|e| e.to_string())?;
    assert!(!p.flags.is_empty(), "the door's defaults are flagged");
    assert!(!p.flags.iter().any(is_existing_edit), "{:?}", p.flags);
    // An existing wall in the document, but the proposal leaves it alone.
    let (mut doc, wall, _) = with_wall();
    if let Some(w) = doc.walls.get_mut(&wall) {
        w.function = Function::Existing;
    }
    let units = cmd(
        2,
        Action::SetProjectUnits(SetProjectUnits {
            default_unit: ProjectUnit::Feet,
        }),
    );
    let p = propose(&History::new(doc), &commands(vec![units])).map_err(|e| e.to_string())?;
    assert!(!p.diff.is_empty());
    assert!(!p.flags.iter().any(is_existing_edit), "{:?}", p.flags);
    Ok(())
}
