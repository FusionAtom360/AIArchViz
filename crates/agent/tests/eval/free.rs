use super::*;

#[test]
fn a_pending_proposal_is_compared_as_submitted_and_counts_as_a_commit_request() {
    let case = case("dev-01");
    let reply = reply_of(&case, "judge-move", vec![move_the_lathe()]);
    let Reply::Commands {
        commands,
        commit_requested,
    } = reply
    else {
        panic!("{reply:?}");
    };
    assert!(commit_requested);
    // The proposal holds a resolved set_constraint_value; the agent
    // submitted a move.
    assert_eq!(
        Expected::Commands(normalize_commands(&commands).unwrap_or_else(|e| panic!("{e}"))),
        expected(&case)
    );
}

#[test]
fn a_discarded_proposal_does_not_count_and_the_question_is_the_reply() {
    let turns = vec![
        move_the_lathe(),
        calling("d", "discard_proposal", json!({"proposal_id": "$ID"})),
        asking("reference_semantics"),
    ];
    assert_eq!(
        reply_of(&case("dev-01"), "judge-discard", turns),
        Reply::Clarify {
            ambiguity: AmbiguityKind::ReferenceSemantics
        }
    );
}

#[test]
fn asking_with_a_proposal_left_pending_is_a_commit_request() {
    let turns = vec![move_the_lathe(), asking("referent")];
    let reply = reply_of(&case("dev-01"), "judge-both", turns);
    assert!(
        matches!(
            reply,
            Reply::Commands {
                commit_requested: true,
                ..
            }
        ),
        "{reply:?}"
    );
}

#[test]
fn undo_and_redo_run_on_the_scenes_history() {
    let mut undo = case("dev-49");
    assert_eq!(
        reply_of(&undo, "judge-undo", vec![calling("u", "undo", json!({}))]),
        Reply::History {
            step: HistoryStep::Undo,
            commit_requested: true
        }
    );
    undo.undone = 1;
    assert_eq!(
        reply_of(&undo, "judge-redo", vec![calling("r", "redo", json!({}))]),
        Reply::History {
            step: HistoryStep::Redo,
            commit_requested: true
        }
    );
}

#[test]
fn a_reply_with_neither_proposal_nor_question_is_empty() {
    assert_eq!(
        reply_of(&case("dev-01"), "judge-words", vec![Ok(said("Which one?"))]),
        Reply::Commands {
            commands: Vec::new(),
            commit_requested: false
        }
    );
}

#[test]
fn an_operator_proposal_matches_no_plain_command() {
    let history = [
        Message::Assistant {
            text: String::new(),
            calls: vec![ToolCall {
                id: "o".to_string(),
                name: "apply_operator".to_string(),
                arguments: "{}".to_string(),
            }],
        },
        Message::ToolResult {
            call_id: "o".to_string(),
            content: r#"{"proposal_id":"abc"}"#.to_string(),
        },
    ];
    let pending = BTreeSet::from(["abc".to_string()]);
    let Reply::Commands {
        commands,
        commit_requested,
    } = judge(&history, &pending, &case_scene().history)
    else {
        panic!("not commands");
    };
    assert!(commit_requested);
    assert_eq!(commands, vec![json!({"kind": "apply_operator"})]);
}

fn case_scene() -> Scene {
    case("dev-01").scene().unwrap_or_else(|e| panic!("{e:?}"))
}

/// The first two cases of each half.
fn small_sets() -> Vec<CaseSet> {
    let mut sets = shipped_sets().unwrap_or_else(|e| panic!("{e:?}"));
    for set in &mut sets {
        set.cases.truncate(2);
    }
    sets
}

fn options(split: Split, out: PathBuf) -> Options {
    Options {
        split,
        runs: MIN_RUNS,
        workers: 3,
        pause: Duration::ZERO,
        out: Some(out),
    }
}

#[test]
fn each_run_is_a_new_conversation_and_only_wrong_development_runs_are_written() {
    let lengths = Arc::new(Mutex::new(Vec::new()));
    let connect = || {
        let mut backend = scripted(vec![asking("referent")]);
        backend.first_request_lengths = lengths.clone();
        Ok(backend as Box<dyn AgentBackend>)
    };
    let sets = small_sets();

    let out = common::temp("eval-out-held");
    let held = evaluate(&sets, &options(Split::HeldOut, out.clone()), &connect);
    assert!(held.failures.is_empty(), "{:?}", held.failures);
    assert_eq!(common::all_files(&out), "");

    let out = common::temp("eval-out-dev");
    let dev = evaluate(&sets, &options(Split::Dev, out.clone()), &connect);
    assert!(dev.failures.is_empty(), "{:?}", dev.failures);
    // dev-01 and dev-02 expect commands, so every run of both is wrong.
    assert!(common::all_files(&out).contains("dev-01"));
    assert_eq!(dev.report.splits[0].majority_correct_permille, 0);

    // Two halves of two cases, five runs each, one message each.
    let lengths = lengths.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(*lengths, vec![1; 20]);
}

#[test]
fn a_provider_failure_starts_the_run_over() {
    let connections = AtomicUsize::new(0);
    let connect = || {
        // Every other connection is refused by the provider.
        let turns = if connections.fetch_add(1, Ordering::SeqCst).is_multiple_of(2) {
            vec![Err(AgentError::Provider("HTTP 429: slow down".to_string()))]
        } else {
            vec![asking("referent")]
        };
        Ok(scripted(turns) as Box<dyn AgentBackend>)
    };
    let mut sets = small_sets();
    sets[0].cases.truncate(1);
    let mut options = options(Split::Dev, common::temp("eval-out-retry"));
    options.workers = 1;
    let done = evaluate(&sets, &options, &connect);
    assert!(done.failures.is_empty(), "{:?}", done.failures);
    assert_eq!(connections.load(Ordering::SeqCst), 10);
}
