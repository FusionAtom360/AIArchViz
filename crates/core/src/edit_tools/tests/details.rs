use super::*;

fn as_json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    ok(serde_json::to_value(v))
}

/// Every detail of a proposal, first result and pages, each within 9.8.
fn details(s: &EditSession, r: &ProposalResult) -> Vec<serde_json::Value> {
    assert!(ok(to_canonical_json(r)).len() <= MAX_RESULT_BYTES);
    let first = as_json(r);
    let mut out = first["details"].as_array().cloned().unwrap_or_default();
    let mut next = r.next;
    while let Some(cursor) = next {
        let page = ok(s.get_proposal(r.proposal_id, Some(cursor)));
        assert!(ok(to_canonical_json(&page)).len() <= MAX_RESULT_BYTES);
        assert!(!page.details.is_empty(), "a page makes progress");
        assert!(page.next.is_none_or(|n| n > cursor));
        out.extend(
            as_json(&page)["details"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        );
        next = page.next;
    }
    assert_eq!(out.len(), r.detail_total as usize);
    out
}

fn of_type<'a>(items: &'a [serde_json::Value], kind: &str) -> Vec<&'a serde_json::Value> {
    items.iter().filter(|i| i["type"] == kind).collect()
}

pub(super) fn move_of(n: u8, wall: Uuid, edit: Option<Uuid>, absorb: Vec<Uuid>) -> Command {
    cmd(
        n,
        Action::MoveWall(MoveWall {
            wall,
            reference: center(wall),
            motion: Motion::Delta {
                delta: Length::from_nanometers(12 * IN),
                source: None,
            },
            edit,
            absorb,
        }),
    )
}

fn id_of(v: &serde_json::Value) -> Uuid {
    ok(serde_json::from_value(v["id"].clone()))
}

/// T-380 Done when: a ReferenceSemantics move returns both candidates, and a
/// second call with one of them as `edit` commits after Confirm.
#[test]
fn a_reference_semantics_move_returns_both_candidates() {
    let mut doc = edit::base();
    let a = wall_at(&mut doc, 1, 120);
    let c1 = dist(&mut doc, 1, datum(WEST), center(a), 120);
    let c4 = dist(&mut doc, 4, center(a), datum(EAST), 120);
    let mut h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![move_of(1, a, None, vec![])]));
    assert!(r.blocked);
    let items = details(&s, &r);
    let candidates = of_type(&items, "candidate");
    let ids: Vec<Uuid> = candidates.iter().map(|c| id_of(c)).collect();
    assert_eq!(ids, vec![c1, c4], "{items:?}");
    for c in &candidates {
        assert_eq!(c["ambiguity"], "reference_semantics");
        let name = c["name"]["untrusted"].as_str().unwrap_or_default();
        assert!(name.starts_with("the distance from "), "{name}");
    }

    let second = ok(s.propose_edit(&h, vec![move_of(2, a, Some(ids[1]), vec![])]));
    assert!(!second.blocked, "{second:?}");
    pending(ok(s.commit_proposal(
        &mut h,
        second.proposal_id,
        1,
        "agent",
    )));
    ok(s.confirm(second.proposal_id));
    assert_eq!(
        ok(s.commit_proposal(&mut h, second.proposal_id, 1, "agent")),
        CommitResult::Committed {
            sequence: 1,
            auto: None
        }
    );
}

/// T-381: `confirm` itself refuses a blocked proposal.
#[test]
fn a_blocked_proposal_cannot_be_confirmed() {
    let mut doc = edit::base();
    let a = wall_at(&mut doc, 1, 120);
    dist(&mut doc, 1, datum(WEST), center(a), 120);
    dist(&mut doc, 4, center(a), datum(EAST), 120);
    let h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![move_of(1, a, None, vec![])]));
    assert!(r.blocked);
    assert_eq!(
        s.confirm(r.proposal_id),
        Err(EditToolError::Commit(CommitError::Blocked))
    );
    assert!(s.pending().iter().all(|(_, _, confirmed)| !confirmed));
}

/// T-380 Done when: a PolicyChoice move returns each alternative with its
/// dimensions.
#[test]
fn a_policy_choice_move_returns_each_alternative_with_its_dimensions() {
    let (doc, [_, b, c], [_, _, c3], window) = chain();
    let h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![move_of(1, b, None, vec![])]));
    let items = details(&s, &r);
    let candidates = of_type(&items, "candidate");
    assert_eq!(candidates.len(), 1, "{items:?}");
    assert_eq!(candidates[0]["ambiguity"], "policy_choice");
    assert_eq!(id_of(candidates[0]), c3);
    let dimensions: Vec<(&str, &str)> = candidates[0]["dimensions"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| {
                    (
                        d["from"].as_str().unwrap_or_default(),
                        d["to"].as_str().unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(dimensions, vec![("8'-0\"", "9'-0\""), ("6'-0\"", "5'-0\"")]);
    // What moves with the move as proposed, by label (every wall of this
    // fixture is labelled W-001).
    let moved: Vec<Uuid> = of_type(&items, "consequence")
        .iter()
        .map(|c| id_of(&c["entity"]))
        .collect();
    assert!(moved.contains(&c) && moved.contains(&window), "{items:?}");
    assert!(
        of_type(&items, "consequence")
            .iter()
            .any(|x| x["entity"]["label"] == "W-001"),
        "{items:?}"
    );
    // The returned id works in `absorb`.
    let taken = ok(s.propose_edit(&h, vec![move_of(2, b, None, vec![c3])]));
    assert!(of_type(&details(&s, &taken), "candidate").is_empty());
}

/// T-380 Done when: a proposal with 500 violations stays within the bound on
/// every page, and the pages hold each one once.
#[test]
fn five_hundred_violations_are_paged_within_the_bound() {
    let mut doc = base();
    let mut expected = std::collections::BTreeSet::new();
    for pair in 0u16..500 {
        let x = i64::from(pair % 25) * 100;
        let y = 100 + i64::from(pair / 25) * 60;
        let mut both = Vec::new();
        for side in 0u8..2 {
            let id = put(&mut doc, 0, floor(x + i64::from(side) * 10, y, 0), (x, y));
            let mut o = doc.occurrences.remove(&id).unwrap_or_else(|| panic!("put"));
            let mut bytes = [14u8; 16];
            bytes[13] = side;
            bytes[14..].copy_from_slice(&pair.to_be_bytes());
            let id = Uuid::from_bytes(bytes);
            o.label = ok(serde_json::from_value(serde_json::json!(format!(
                "EQ-{:03}",
                1 + u32::from(pair) * 2 + u32::from(side)
            ))));
            doc.occurrences.insert(id, o);
            both.push(id);
        }
        both.sort();
        expected.insert(both);
    }
    let h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    assert_eq!(r.violations, 500);
    let items = details(&s, &r);
    let seen: Vec<Vec<Uuid>> = of_type(&items, "violation")
        .iter()
        .map(|v| {
            let mut ids: Vec<Uuid> = v["entities"]
                .as_array()
                .map(|a| a.iter().map(id_of).collect())
                .unwrap_or_default();
            ids.sort();
            ids
        })
        .collect();
    assert_eq!(seen.len(), 500);
    let unique: std::collections::BTreeSet<Vec<Uuid>> = seen.into_iter().collect();
    assert_eq!(unique, expected);
}

/// T-321: the state the app reads carries the proposal's diff, from the
/// proposal itself, and forgets it with the proposal.
#[test]
fn the_state_of_a_pending_proposal_carries_its_diff() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    let state = s.state(r.proposal_id).unwrap_or_else(|| panic!("state"));
    assert_eq!(state.diff.len(), 1);
    assert_eq!(state.diff[0].collection, "nodes");
    assert_eq!(state.diff[0].change, crate::Change::Added);
    ok(s.discard_proposal(r.proposal_id));
    assert!(s.state(r.proposal_id).is_none());
    let r = ok(s.propose_edit(&h, vec![node(2, 12)]));
    ok(s.confirm(r.proposal_id));
    let _ = ok(s.commit_proposal(&mut h, r.proposal_id, 1, "agent"));
    assert!(s.state(r.proposal_id).is_none());
}
