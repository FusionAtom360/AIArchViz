use super::{AutoCommit, Review, Settings};
use crate::session::Pending;
use serde_json::json;

fn review(result: serde_json::Value) -> Review {
    Review::new(
        &crate::draw::tests::empty_project("review").1,
        Pending {
            action: json!({"kind": "commands", "commands": []}),
            result,
        },
    )
}

#[test]
fn auto_commit_unambiguous_is_off_by_default() {
    assert_eq!(Settings::default().auto_commit, AutoCommit::Off);
    let plain = review(json!({"echo": ["Create node"]}));
    assert!(plain.unambiguous());
    assert!(plain.auto(&Settings::default()).is_none());
    let on = Settings {
        auto_commit: AutoCommit::Unambiguous,
    };
    assert!(plain.auto(&on).is_some());
}

/// T-322 Done when: at each level a table covers an unambiguous, a
/// Proposed, a consequence-move and a blocked proposal; no level lets a
/// blocked one commit.
#[test]
fn each_level_commits_what_it_allows_and_never_a_blocked_proposal() {
    let a = "00000000-0000-4000-8000-00000000000a";
    let unambiguous = json!({"echo": ["Create node"]});
    let proposed = json!({"flags": [
            {"proposed_value": {"collection": "walls", "id": a, "path": "/x"}}]});
    let consequence = json!({"consequences": [a]});
    let blocked = json!({"ambiguities": [
            {"kind": "referent", "default": null, "candidates": []}]});
    let table = [
        (unambiguous, [false, true, true]),
        (proposed, [false, false, true]),
        (consequence, [false, false, true]),
        (blocked, [false, false, false]),
    ];
    for (case, expected) in table {
        let r = review(case.clone());
        for (level, expect) in AutoCommit::ALL.into_iter().zip(expected) {
            let got = r.auto(&Settings { auto_commit: level }).is_some();
            assert_eq!(got, expect, "{case} at {level:?}");
        }
    }
}

/// Each thing that blocks does so at the top level too.
#[test]
fn nothing_blocked_commits_even_at_all_but_blocked() {
    let a = "00000000-0000-4000-8000-00000000000a";
    let top = Settings {
        auto_commit: AutoCommit::AllButBlocked,
    };
    let cases = [
        json!({"ambiguities": [{"kind": "referent", "default": null, "candidates": []}]}),
        json!({"ambiguities": [{"kind": "direction", "default": null, "candidates": []}]}),
        json!({"ambiguities": [{"kind": "reference_semantics", "default": null, "candidates": []}]}),
        json!({"violations": [{"key": {"kind": "wall_length", "entities": [a]},
                                   "detail": null, "acknowledged": false}]}),
    ];
    for case in cases {
        let r = review(case.clone());
        assert!(!r.blocked.is_empty(), "{case}");
        assert!(r.auto(&top).is_none(), "{case}");
    }
    // A policy choice and a Magnitude are not blocks (9.2).
    for kind in ["policy_choice", "magnitude"] {
        let r = review(json!({"ambiguities": [{"kind": kind, "default": null, "candidates": []}]}));
        assert!(r.auto(&top).is_some(), "{kind}");
    }
}

#[test]
fn every_section_is_shown() {
    let a = "00000000-0000-4000-8000-00000000000a";
    let b = "00000000-0000-4000-8000-00000000000b";
    let r = review(json!({
        "echo": ["Move W-001 left face 1'-0\" toward +X"],
        "diff": [
            {"collection": "walls", "id": a, "change": "changed",
             "before": {"label": "W-001"}, "after": {"label": "W-001"},
             "before_display": {"left_extent": {"value": "0'-3\""}},
             "after_display": {"left_extent": {"value": "0'-4\""}},
             "changed_paths": ["/left_extent/value"]},
            {"collection": "layer_sets", "id": b, "change": "added",
             "after": {"layers": []}, "changed_paths": []}
        ],
        "violations": [{"key": {"kind": "wall_overlap", "entities": [a]},
                        "detail": "overlap", "acknowledged": false}],
        "ambiguities": [
            {"kind": "reference_semantics", "default": null,
             "candidates": [{"choice": a, "edits": [
                 {"target": {"kind": "constraint", "constraint": b}, "value": 304_800_000}],
                 "moved": []}]},
            {"kind": "policy_choice", "default": a,
             "candidates": [{"choice": a, "edits": [], "moved": [a]}]}
        ],
        "flags": [
            {"proposed_value": {"collection": "walls", "id": a, "path": "/left_extent"}},
            {"existing_condition_edit": {"collection": "walls", "id": a, "baseline": [
                {"path": "/left_extent/value", "value": 50_800_000, "display": "0'-2\""}]}}
        ],
        "consequences": [a],
        "conflicts": [],
        "provisional": true
    }));
    assert_eq!(r.echo, ["Move W-001 left face 1'-0\" toward +X"]);
    assert_eq!(
        r.diff,
        [
            "Changed wall W-001",
            "  /left_extent/value: 0'-3\" -> 0'-4\"",
            "Added layer set 00000000",
        ]
    );
    assert_eq!(r.violations, ["Wall overlap: wall W-001 (overlap)"]);
    assert_eq!(
        r.ambiguities,
        [
            "Reference semantics: which one?",
            "  wall W-001: set 00000000 to 1'-0\""
        ]
    );
    assert_eq!(r.alternatives, ["wall W-001; moves wall W-001 (default)"]);
    assert_eq!(r.proposed, ["wall W-001 /left_extent"]);
    assert_eq!(
        r.existing,
        ["wall W-001", "  /left_extent/value: 0'-2\" -> 0'-4\""]
    );
    assert_eq!(r.consequences, ["wall W-001"]);
    assert!(r.provisional);
    assert_eq!(
        r.blocked,
        ["it leaves violations", "it has an ambiguity to resolve"]
    );
    assert!(!r.unambiguous());
    let on = Settings {
        auto_commit: AutoCommit::AllButBlocked,
    };
    assert!(r.auto(&on).is_none(), "blocked");
}

/// Each thing that rules out auto-commit does so on its own.
#[test]
fn auto_commit_needs_no_ambiguity_proposed_value_or_consequence() {
    let on = Settings {
        auto_commit: AutoCommit::Unambiguous,
    };
    let a = "00000000-0000-4000-8000-00000000000a";
    let cases = [
        json!({"ambiguities": [{"kind": "magnitude", "default": null, "candidates": []}]}),
        json!({"ambiguities": [{"kind": "policy_choice", "default": null, "candidates": []}]}),
        json!({"flags": [{"proposed_value": {"collection": "walls", "id": a, "path": "/x"}}]}),
        json!({"consequences": [a]}),
        json!({"violations": [{"key": {"kind": "wall_length", "entities": [a]},
                                   "detail": null, "acknowledged": false}]}),
    ];
    for case in cases {
        let r = review(case.clone());
        assert!(!r.unambiguous(), "{case}");
        assert!(r.auto(&on).is_none(), "{case}");
    }
    // An acknowledged violation and an existing-condition edit do not.
    let r = review(json!({
        "violations": [{"key": {"kind": "wall_length", "entities": [a]},
                        "detail": null, "acknowledged": true}],
        "flags": [{"existing_condition_edit": {"collection": "walls", "id": a, "baseline": []}}]
    }));
    assert!(r.unambiguous());
}

/// Done when: no commit path bypasses this panel except the explicit
/// auto_commit_unambiguous setting, off by default, and Undo and Redo,
/// which restore an exact earlier state without review (T-212, Q-86
/// (3)(a)) and are requested in `Session::step` only. `Session::commit`
/// takes a `Confirmed`, whose field is private to this module, so the
/// compiler rejects any other path; this test checks the app's sources
/// keep it that way.
#[test]
fn no_commit_path_bypasses_the_review_panel() {
    let sources = crate::source_files::shipped();
    assert!(sources.len() > 5, "read the app's sources");
    for (name, code) in &sources {
        // The command API's commit is requested in one place only.
        let requests = code.matches("request(\"commit\"").count();
        let expected = usize::from(name == "session.rs");
        assert_eq!(requests, expected, "{name} requests a commit");
        // Only this module makes a Confirmed.
        if name != "review.rs" && name != "auto.rs" {
            assert!(!code.contains("Confirmed("), "{name} makes a Confirmed");
        }
        // Nothing turns the setting on but the user's choice in the
        // selector (review_ui.rs), which stores it; nothing else
        // stores a level or names a level as a value to set.
        for level in ["Unambiguous", "AllButBlocked"] {
            for text in [
                format!("auto_commit = AutoCommit::{level}"),
                format!("auto_commit: AutoCommit::{level}"),
                format!("set_auto_commit(AutoCommit::{level})"),
            ] {
                assert!(!code.contains(&text), "{name} turns auto-commit on");
            }
        }
        let stores = code.matches(".set_auto_commit(").count();
        let may_store = usize::from(name == "session.rs" || name == "review_ui.rs");
        assert_eq!(stores, may_store, "{name} stores a level");
        // No other command API route that commits; undo and redo
        // only from `Session::step`.
        assert!(!code.contains("\"apply\""), "{name} sends apply");
        for sub in ["\"undo\"", "\"redo\""] {
            assert_eq!(code.matches(sub).count(), expected, "{name} names {sub}");
        }
    }
    let session = &sources
        .iter()
        .find(|(n, _)| n == "session.rs")
        .unwrap_or_else(|| panic!("session.rs"))
        .1;
    assert!(
        session.contains("pub fn commit(&self, confirmed: &Confirmed)"),
        "Session::commit takes a Confirmed"
    );
    let made = |file: &str| {
        sources
            .iter()
            .find(|(n, _)| n == file)
            .unwrap_or_else(|| panic!("{file}"))
            .1
            .matches("Confirmed(self.pending")
            .count()
    };
    assert_eq!(
        made("review.rs") + made("auto.rs"),
        2,
        "made by confirm and by auto only"
    );
}
