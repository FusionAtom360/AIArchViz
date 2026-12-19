use super::*;

#[test]
fn every_fixture_has_a_replay_test() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let found: BTreeSet<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("{}: {e}", root.display()))
        .filter_map(Result::ok)
        .filter(|e| e.path().join("commands.txt").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let covered: BTreeSet<String> = REPLAYED.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(found, covered);
}

/// T-190 (spec 5.3, REVIEW-1 C-1): a user-stated constraint 1 nm off the
/// 1/16 in grid is rejected with the nearest grid value, and nothing commits.
#[test]
fn an_off_grid_user_stated_constraint_is_rejected() {
    let on = "\"value\":6096000000";
    let text = script("l-room");
    let at = text
        .lines()
        .position(|l| l.contains("\"kind\":\"add_constraint\"") && l.contains(on))
        .unwrap_or_else(|| panic!("no add_constraint with {on}"));
    let dir = std::env::temp_dir().join(format!("archviz-fixture-offgrid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (i, line) in text.lines().enumerate() {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        if i < at {
            let (out, status) = archviz(sub, &dir, request);
            assert_eq!(status, 0, "line {}: {out}", i + 1);
            continue;
        }
        assert!(request.contains("\"source\":\"user_stated\""), "{request}");
        let log = std::fs::read(dir.join("log.jsonl")).unwrap_or_default();
        let (out, status) = archviz(sub, &dir, &request.replacen(on, "\"value\":6096000001", 1));
        assert_ne!(status, 0, "{out}");
        assert_eq!(out["ok"], json!(false), "{out}");
        let message = out["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("/args/kind/value"), "{message}");
        assert!(
            message.contains("nearest grid value is 20'-0\""),
            "{message}"
        );
        assert_eq!(
            std::fs::read(dir.join("log.jsonl")).unwrap_or_default(),
            log
        );
        // The same line on the grid still commits.
        let (out, status) = archviz(sub, &dir, request);
        assert_eq!(status, 0, "{out}");
        break;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy of `from` (genesis.json only) in a fresh folder, with `log` as its
/// log.jsonl.
fn with_log(from: &Path, tag: &str, log: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-torn-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    std::fs::copy(from.join("genesis.json"), dir.join("genesis.json"))
        .unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("log.jsonl"), log).unwrap_or_else(|e| panic!("{e}"));
    dir
}

fn log_of(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("log.jsonl")).unwrap_or_else(|e| panic!("{e}"))
}

/// T-193 (spec 8.4, Q-73, REVIEW-1 H-3): a crash during an append leaves a
/// final segment with no newline. It was never committed, so the project
/// opens with every complete entry, read-only subcommands leave the file
/// alone, and the next commit replaces the torn tail.
#[test]
fn a_torn_last_line_is_dropped_and_replaced_by_the_next_commit() {
    let full = replay("l-room", "torn");
    let log = log_of(&full);
    let text = script("l-room");
    let last = text.lines().last().unwrap_or_default();
    let (sub, request) = last.split_once(' ').unwrap_or((last, ""));
    assert_eq!(sub, "apply");
    // Every complete entry but the last one.
    let body = log.strip_suffix(b"\n").unwrap_or(&log);
    let cut = body.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let complete = &log[..cut];
    assert!(complete.ends_with(b"\n") && complete.len() < log.len());
    let reference = with_log(&full, "reference", complete);
    let expected = query(&reference);

    let tails: [(&str, Vec<u8>); 3] = [
        ("partial", br#"{"kind":"commit","seq":"#.to_vec()),
        ("half-entry", log[cut..cut + (log.len() - cut) / 2].to_vec()),
        // A cut inside a two-byte UTF-8 character.
        ("utf8", b"{\"actor\":\"\xC3".to_vec()),
    ];
    for (tag, tail) in tails {
        let torn = [complete, tail.as_slice()].concat();
        let dir = with_log(&full, tag, &torn);
        assert_eq!(query(&dir), expected, "{tag}");
        solve(&dir);
        no_violations(&dir);
        assert_eq!(
            log_of(&dir),
            torn,
            "{tag}: read-only subcommands wrote the log"
        );

        let (out, status) = archviz(sub, &dir, request);
        assert_eq!(status, 0, "{tag}: {out}");
        assert_eq!(log_of(&dir), log, "{tag}: the torn tail was not replaced");
        assert_eq!(query(&dir), query(&full), "{tag}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&reference);
    let _ = std::fs::remove_dir_all(&full);
}

/// T-193: a bad line that ends in a newline was flushed as committed, so it
/// is corruption, not a torn append.
#[test]
fn a_bad_complete_line_is_still_a_corrupt_project() {
    let full = replay("l-room", "corrupt");
    let log = log_of(&full);
    for (tag, bad) in [
        (
            "last",
            [log.as_slice(), b"{\"kind\":\"commit\",\"seq\":\n"].concat(),
        ),
        (
            "middle",
            [b"not json\n".as_slice(), log.as_slice()].concat(),
        ),
    ] {
        let dir = with_log(&full, tag, &bad);
        let (out, status) = archviz("query", &dir, "");
        assert_eq!(status, 6, "{tag}: {out}");
        assert_eq!(
            out["error"]["code"],
            json!("CORRUPT_PROJECT"),
            "{tag}: {out}"
        );
        assert_eq!(log_of(&dir), bad, "{tag}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&full);
}

/// T-194 (REVIEW-1 H-4): `new` against a folder whose genesis.json is gone
/// but whose log still has entries must not wipe the log.
#[test]
fn new_never_overwrites_an_existing_log() {
    let dir = replay("l-room", "new-over-log");
    let log = log_of(&dir);
    assert!(!log.is_empty());
    let request = r#"{"name":"Other","building":"Other"}"#;

    let (out, status) = archviz("new", &dir, request);
    assert_eq!(status, 4, "existing project: {out}");
    assert_eq!(out["error"]["code"], json!("PROJECT_EXISTS"), "{out}");
    assert_eq!(log_of(&dir), log);

    std::fs::remove_file(dir.join("genesis.json")).unwrap_or_else(|e| panic!("{e}"));
    let (out, status) = archviz("new", &dir, request);
    assert_eq!(status, 4, "log without genesis: {out}");
    assert_eq!(out["error"]["code"], json!("PROJECT_EXISTS"), "{out}");
    assert_eq!(log_of(&dir), log, "new truncated the log");
    assert!(!dir.join("genesis.json").exists(), "new wrote a genesis");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T-194: concurrent `new` calls on one empty folder leave exactly one
/// project, the winner's, with an empty log.
#[test]
fn racing_new_calls_leave_exactly_one_project() {
    for round in 0..5 {
        let dir =
            std::env::temp_dir().join(format!("archviz-new-race-{round}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let racers: Vec<_> = (0..8)
            .map(|i| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let request = format!(
                        r#"{{"name":"P{i}","building":"B{i}","project_id":"00000000-0000-4000-8000-{i:012}","building_id":"00000000-0000-4000-9000-{i:012}"}}"#
                    );
                    (i, archviz("new", &dir, &request))
                })
            })
            .collect();
        let mut winners = Vec::new();
        for racer in racers {
            let (i, (out, status)) = racer.join().unwrap_or_else(|_| panic!("racer panicked"));
            match status {
                0 => winners.push(i),
                4 | 5 => {
                    let code = &out["error"]["code"];
                    assert!(
                        *code == json!("PROJECT_EXISTS") || *code == json!("LOCKED"),
                        "{out}"
                    );
                }
                _ => panic!("round {round} racer {i}: {out}"),
            }
        }
        assert_eq!(winners.len(), 1, "round {round}: winners {winners:?}");
        let winner = winners[0];
        let doc = query(&dir);
        assert_eq!(doc["project"]["name"], json!(format!("P{winner}")), "{doc}");
        assert!(log_of(&dir).is_empty(), "round {round}: log not empty");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
