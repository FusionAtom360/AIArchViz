use super::*;
use crate::command::tests::{cmd, create_node, genesis, set_storey};
use crate::command::{Action, SetProjectUnits};
use crate::operator::RemoveOperator;

fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}
use crate::units::ProjectUnit;
use proptest::prelude::*;

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
}

fn entry(sequence: u64, event: Event) -> LogEntry {
    LogEntry {
        sequence,
        timestamp_ms: 1_764_000_000_000 + i64::try_from(sequence).unwrap_or(0) * 1000,
        actor: "user".into(),
        event,
    }
}

fn commit(commands: Vec<Command>) -> Event {
    Event::Commit {
        commands,
        demoted: Vec::new(),
        group: None,
    }
}

fn grouped(group: u8, commands: Vec<Command>) -> Event {
    Event::Commit {
        commands,
        demoted: Vec::new(),
        group: Some(Uuid::from_bytes([group; 16])),
    }
}

fn node_at(n: u8) -> Command {
    cmd(n, create_node(i64::from(n) * 1_000_000_000, 0))
}

/// T-323 Done when: three dependent commits of one group undo in one
/// step and redo in one step, and each step reaches the exact stored state.
#[test]
fn a_group_undoes_in_one_step_and_redoes_in_one_step() -> Result<(), String> {
    let mut h = History::new(genesis());
    let mut states = vec![bytes(h.document())];
    for n in 1..=3u8 {
        h.apply_entry(&entry(u64::from(n), grouped(7, vec![node_at(n)])))
            .map_err(|e| e.to_string())?;
        states.push(bytes(h.document()));
    }
    assert_eq!(h.peek_undo_count(), 3);
    assert_eq!(h.peek_redo_count(), 0);
    assert_eq!(bytes(h.peek_undo().ok_or("none")?), states[0]);
    h.apply_entry(&entry(4, Event::Undo))
        .map_err(|e| e.to_string())?;
    assert_eq!(
        bytes(h.document()),
        states[0],
        "one undo reverses all three"
    );
    assert_eq!(h.peek_undo_count(), 0);
    assert_eq!(h.peek_redo_count(), 3);
    assert_eq!(bytes(h.peek_redo().ok_or("none")?), states[3]);
    h.apply_entry(&entry(5, Event::Redo))
        .map_err(|e| e.to_string())?;
    assert_eq!(
        bytes(h.document()),
        states[3],
        "one redo restores all three"
    );
    assert_eq!(h.peek_undo_count(), 3);
    assert_eq!(h.version(), 5);
    Ok(())
}

/// Done when: a commit of a later exchange (another group) is a separate
/// step, and a user's commit between two commits of a group splits it.
#[test]
fn another_group_or_a_user_commit_splits_the_step() -> Result<(), String> {
    let log = vec![
        entry(1, grouped(1, vec![node_at(1)])),
        entry(2, grouped(1, vec![node_at(2)])),
        entry(3, grouped(2, vec![node_at(3)])),
        entry(4, grouped(2, vec![node_at(4)])),
        entry(5, commit(vec![node_at(5)])),
        entry(6, grouped(2, vec![node_at(6)])),
    ];
    let mut h = run(&log).map_err(|e| e.to_string())?;
    let mut counts = Vec::new();
    let mut next = 7;
    while h.peek_undo().is_some() {
        counts.push(h.peek_undo_count());
        h.apply_entry(&entry(next, Event::Undo))
            .map_err(|e| e.to_string())?;
        next += 1;
    }
    // The last group-2 commit alone, the user's, then the earlier
    // group 2 pair, then group 1.
    assert_eq!(counts, vec![1, 1, 2, 2]);
    assert_eq!(bytes(h.document()), bytes(&genesis()));
    // Redo walks the same steps forward.
    let mut redone = Vec::new();
    while h.peek_redo().is_some() {
        redone.push(h.peek_redo_count());
        h.apply_entry(&entry(next, Event::Redo))
            .map_err(|e| e.to_string())?;
        next += 1;
    }
    assert_eq!(redone, vec![2, 2, 1, 1]);
    Ok(())
}

proptest! {
    /// Whatever the groups, undoing step by step reaches the genesis
    /// document having taken every commit exactly once, and redoing
    /// step by step reaches the final document again.
    #[test]
    fn steps_cover_every_commit_once(groups in proptest::collection::vec(0u8..4, 1..9)) {
        let mut h = History::new(genesis());
        for (i, g) in groups.iter().enumerate() {
            let n = u8::try_from(i + 1).unwrap_or(1);
            let event = if *g == 0 { commit(vec![node_at(n)]) } else { grouped(*g, vec![node_at(n)]) };
            h.apply_entry(&entry(u64::from(n), event))
                .map_err(|e| TestCaseError::fail(e.to_string()))?;
        }
        let last = bytes(h.document());
        let mut seq = groups.len() as u64;
        let (mut undone, mut redone) = (0, 0);
        while h.peek_undo().is_some() {
            undone += h.peek_undo_count();
            seq += 1;
            h.apply_entry(&entry(seq, Event::Undo)).map_err(|e| TestCaseError::fail(e.to_string()))?;
        }
        prop_assert_eq!(undone, groups.len());
        prop_assert_eq!(bytes(h.document()), bytes(&genesis()));
        while h.peek_redo().is_some() {
            redone += h.peek_redo_count();
            seq += 1;
            h.apply_entry(&entry(seq, Event::Redo)).map_err(|e| TestCaseError::fail(e.to_string()))?;
        }
        prop_assert_eq!(redone, groups.len());
        prop_assert_eq!(bytes(h.document()), last);
    }
}

/// A group is part of the log: it round-trips, and a commit with none
/// writes the same line as before.
#[test]
fn the_group_is_logged_and_absent_when_there_is_none() -> Result<(), String> {
    let with = vec![entry(1, grouped(3, vec![node_at(1)]))];
    let text = log_to_jsonl(&with).map_err(|e| e.to_string())?;
    assert!(text.contains("\"group\":\"03030303-0303-0303-0303-030303030303\""));
    assert_eq!(log_from_jsonl(&text).map_err(|e| e.to_string())?, with);
    let without = log_to_jsonl(&[entry(1, commit(vec![node_at(1)]))]).map_err(|e| e.to_string())?;
    assert!(!without.contains("group"));
    Ok(())
}

fn units(n: u8, unit: ProjectUnit) -> Command {
    cmd(
        n,
        Action::SetProjectUnits(SetProjectUnits { default_unit: unit }),
    )
}

/// A short session: two commits, an undo, a redo, an undo, a new commit.
fn session() -> Vec<LogEntry> {
    vec![
        entry(
            1,
            commit(vec![
                cmd(1, set_storey(None, "Ground")),
                cmd(2, create_node(0, 0)),
            ]),
        ),
        entry(2, commit(vec![units(3, ProjectUnit::Feet)])),
        entry(3, Event::Undo),
        entry(4, Event::Redo),
        entry(5, Event::Undo),
        entry(6, commit(vec![cmd(4, create_node(3_048_000_000, 0))])),
    ]
}

fn run(entries: &[LogEntry]) -> Result<History, LogError> {
    let mut h = History::new(genesis());
    h.replay(entries)?;
    Ok(h)
}

#[test]
fn replaying_a_log_is_byte_identical() -> Result<(), String> {
    // Live: apply entries one by one, as a running app would.
    let mut live = History::new(genesis());
    for e in session() {
        live.apply_entry(&e).map_err(|e| e.to_string())?;
    }
    // Replayed from the serialized log text.
    let text = log_to_jsonl(&session()).map_err(|e| e.to_string())?;
    let parsed = log_from_jsonl(&text).map_err(|e| e.to_string())?;
    assert_eq!(parsed, session());
    let replayed = run(&parsed).map_err(|e| e.to_string())?;
    assert_eq!(bytes(replayed.document()), bytes(live.document()));
    assert_eq!(replayed.version(), 6);
    Ok(())
}

#[test]
fn log_text_golden() -> Result<(), String> {
    let text = log_to_jsonl(&session()).map_err(|e| e.to_string())?;
    insta::assert_binary_snapshot!("session_log.jsonl", text.into_bytes());
    Ok(())
}

#[test]
fn undo_restores_the_exact_prior_state() -> Result<(), String> {
    let before = run(&session()[..1]).map_err(|e| e.to_string())?;
    let after_undo = run(&session()[..3]).map_err(|e| e.to_string())?;
    assert_eq!(bytes(after_undo.document()), bytes(before.document()));
    let committed = run(&session()[..2]).map_err(|e| e.to_string())?;
    let redone = run(&session()[..4]).map_err(|e| e.to_string())?;
    assert_eq!(bytes(redone.document()), bytes(committed.document()));
    // Undo all the way back reaches the genesis document.
    let mut h = run(&session()[..1]).map_err(|e| e.to_string())?;
    h.apply_entry(&entry(2, Event::Undo))
        .map_err(|e| e.to_string())?;
    assert_eq!(bytes(h.document()), bytes(&genesis()));
    assert_eq!(
        h.apply_entry(&entry(3, Event::Undo)),
        Err(LogError::NothingToUndo)
    );
    Ok(())
}

#[test]
fn a_new_commit_clears_redo() -> Result<(), String> {
    let mut h = run(&session()).map_err(|e| e.to_string())?;
    assert_eq!(
        h.apply_entry(&entry(7, Event::Redo)),
        Err(LogError::NothingToRedo)
    );
    assert_eq!(
        h.version(),
        6,
        "a failed event does not advance the version"
    );
    Ok(())
}

#[test]
fn commits_are_atomic() -> Result<(), String> {
    let mut h = History::new(genesis());
    let failing = commit(vec![
        cmd(1, create_node(0, 0)),
        cmd(
            2,
            Action::RemoveOperator(RemoveOperator { feature: uid(99) }),
        ),
    ]);
    assert_eq!(
        h.apply_entry(&entry(1, failing)),
        Err(LogError::Command {
            index: 1,
            error: CommandError::UnknownEntity(uid(99))
        })
    );
    assert_eq!(bytes(h.document()), bytes(&genesis()));
    assert_eq!(h.version(), 0);
    // The failed commit consumed nothing: its keys can be used again.
    h.apply_entry(&entry(1, commit(vec![cmd(1, create_node(0, 0))])))
        .map_err(|e| e.to_string())?;
    assert_eq!(h.document().nodes.len(), 1);
    Ok(())
}

#[test]
fn duplicate_idempotency_keys_are_rejected() -> Result<(), String> {
    let mut h = run(&session()[..2]).map_err(|e| e.to_string())?;
    let repeat = commit(vec![units(3, ProjectUnit::Inches)]);
    assert_eq!(
        h.apply_entry(&entry(3, repeat)),
        Err(LogError::DuplicateCommand {
            key: units(3, ProjectUnit::Inches).idempotency_key,
            first_sequence: 2
        })
    );
    // Undo does not free a key: the log is append-only.
    h.apply_entry(&entry(3, Event::Undo))
        .map_err(|e| e.to_string())?;
    assert!(matches!(
        h.apply_entry(&entry(4, commit(vec![units(3, ProjectUnit::Feet)]))),
        Err(LogError::DuplicateCommand {
            first_sequence: 2,
            ..
        })
    ));
    // A key repeated inside one commit.
    let twice = commit(vec![
        units(9, ProjectUnit::Feet),
        units(9, ProjectUnit::Inches),
    ]);
    assert!(matches!(
        h.apply_entry(&entry(4, twice)),
        Err(LogError::DuplicateCommand {
            first_sequence: 4,
            ..
        })
    ));
    Ok(())
}

#[test]
fn sequences_must_be_consecutive() {
    let mut h = History::new(genesis());
    assert_eq!(
        h.apply_entry(&entry(2, Event::Undo)),
        Err(LogError::OutOfSequence {
            expected: 1,
            found: 2
        })
    );
}

#[test]
fn the_baseline_holds_first_committed_states_and_follows_undo() -> Result<(), String> {
    let node = |n: u8| Uuid::derive(cmd(n, create_node(0, 0)).idempotency_key, "command", "0");
    let x = |h: &History, n: u8| h.baseline().nodes.get(&node(n)).map(|v| v.x.nanometers());
    let mut h = History::new(genesis());
    h.replay(&[entry(1, commit(vec![cmd(1, create_node(5, 0))]))])
        .map_err(|e| e.to_string())?;
    assert_eq!(x(&h, 1), Some(5));
    // An undone commit leaves nothing in the baseline; redo brings it back.
    h.replay(&[entry(2, Event::Undo)])
        .map_err(|e| e.to_string())?;
    assert_eq!(x(&h, 1), None);
    h.replay(&[entry(3, Event::Redo)])
        .map_err(|e| e.to_string())?;
    assert_eq!(x(&h, 1), Some(5));
    // A history started from a snapshot takes the snapshot as its baseline (Q-10).
    let from = History::from_snapshot(h.snapshot());
    assert_eq!(from.baseline(), h.document());
    assert_eq!(x(&from, 1), Some(5));
    Ok(())
}

#[test]
fn replay_from_a_snapshot() -> Result<(), String> {
    let all = run(&session()).map_err(|e| e.to_string())?;
    let mut from_snap =
        History::from_snapshot(run(&session()[..5]).map_err(|e| e.to_string())?.snapshot());
    from_snap
        .replay(&session()[5..])
        .map_err(|e| e.to_string())?;
    assert_eq!(bytes(from_snap.document()), bytes(all.document()));
    // Undo past the snapshot is refused.
    let mut h = History::from_snapshot(all.snapshot());
    assert_eq!(
        h.apply_entry(&entry(7, Event::Undo)),
        Err(LogError::UndoBeyondSnapshot {
            snapshot_version: 6
        })
    );
    // Snapshots serialize canonically and read back.
    let text = to_canonical_json(&all.snapshot()).map_err(|e| e.to_string())?;
    let back: Snapshot = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(back, all.snapshot());
    Ok(())
}

#[test]
fn log_parsing_is_strict() {
    let good = log_to_jsonl(&session()[..1]).unwrap_or_default();
    assert!(log_from_jsonl(&good).is_ok());
    assert!(log_from_jsonl(&good.replace("\"actor\"", "\"who\"")).is_err());
    assert!(log_from_jsonl(&good.replace("\"commit\"", "\"rollback\"")).is_err());
    assert_eq!(log_from_jsonl(""), Ok(vec![]));
}

#[derive(Debug, Clone)]
enum Op {
    Node(i64),
    Units(bool),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (-1000i64..1000).prop_map(Op::Node),
        any::<bool>().prop_map(Op::Units),
        Just(Op::Undo),
        Just(Op::Redo),
    ]
}

/// T-280: an entry staged before the history moved on is refused.
#[test]
fn a_stale_staged_entry_is_refused_and_changes_nothing() -> Result<(), String> {
    let mut h = History::new(genesis());
    let e = entry(1, commit(vec![cmd(1, create_node(0, 0))]));
    let staged = h.stage(&e).map_err(|e| e.to_string())?;
    h.apply_entry(&e).map_err(|e| e.to_string())?;
    let before = h.clone();
    assert_eq!(
        h.accept(staged),
        Err(LogError::OutOfSequence {
            expected: 2,
            found: 1
        })
    );
    assert!(h == before);
    Ok(())
}

proptest! {
    /// For any session: replay equals the live history byte for byte,
    /// and every undo lands exactly on the state before its commit.
    #[test]
    fn replay_and_undo_are_exact(ops in proptest::collection::vec(op(), 0..40)) {
        let mut live = History::new(genesis());
        let mut log = Vec::new();
        let mut model: Vec<String> = vec![bytes(&genesis())];
        let mut cursor = 0usize;
        for (i, op) in ops.into_iter().enumerate() {
            let n = u8::try_from(i).unwrap_or(u8::MAX);
            let event = match op {
                Op::Node(x) => commit(vec![cmd(n, create_node(x, 0))]),
                Op::Units(feet) => commit(vec![units(n, if feet { ProjectUnit::Feet } else { ProjectUnit::Inches })]),
                Op::Undo => Event::Undo,
                Op::Redo => Event::Redo,
            };
            let e = entry(live.version() + 1, event.clone());
            // T-280: staging changes nothing, and accepting what was
            // staged is applying the entry.
            let before = live.clone();
            let staged = live.stage(&e);
            prop_assert!(live == before);
            let mut accepted = live.clone();
            let accepted_ok = staged.and_then(|s| accepted.accept(s));
            let applied = live.apply_entry(&e);
            prop_assert_eq!(&accepted_ok, &applied);
            prop_assert!(accepted == live);
            if applied.is_ok() {
                match event {
                    Event::Commit { .. } => {
                        model.truncate(cursor + 1);
                        model.push(bytes(live.document()));
                        cursor += 1;
                    }
                    Event::Undo => cursor -= 1,
                    Event::Redo => cursor += 1,
                }
                log.push(e);
            }
            prop_assert_eq!(&bytes(live.document()), &model[cursor]);
        }
        let replayed = run(&log).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(bytes(replayed.document()), bytes(live.document()));
    }
}
