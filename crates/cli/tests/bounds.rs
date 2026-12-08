//! Bounded input and messages (T-287, spec 3.1, 9.6, 9.8; REVIEW-2 M-3).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use archviz_cli::host::{HOST_FILE, Server, Shared, request, serve};
use archviz_cli::{Host, store};
use archviz_core::Uuid;
use interprocess::local_socket::{GenericNamespaced, Stream, prelude::*};

/// A fixed clock and counting ids, so nothing here depends on the time.
struct Fixed(u128);

impl Host for Fixed {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

fn fresh_project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-bounds-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = r#"{"name":"Shop","building":"Main","project_id":"11111111-1111-4111-8111-111111111111","building_id":"22222222-2222-4222-8222-222222222222"}"#;
    let args = ["new".to_string(), dir.display().to_string()];
    let (out, status) = archviz_cli::run(&args, new, &mut Fixed(0));
    assert_eq!(status, 0, "{out}");
    dir
}

fn start(dir: &Path) -> (Arc<Mutex<Shared>>, Server, String, String) {
    let project = store::open(dir).unwrap_or_else(|e| panic!("{e:?}"));
    let shared = Arc::new(Mutex::new(Shared {
        project,
        host: Box::new(Fixed(0)),
    }));
    let server = serve(&shared, dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let file = json(&std::fs::read_to_string(dir.join(HOST_FILE)).unwrap_or_default());
    let pipe = file["pipe"].as_str().unwrap_or_default().to_string();
    let token = file["token"].as_str().unwrap_or_default().to_string();
    (shared, server, pipe, token)
}

fn connect(pipe: &str) -> Stream {
    let name = pipe
        .to_ns_name::<GenericNamespaced>()
        .unwrap_or_else(|e| panic!("{e}"));
    Stream::connect(name).unwrap_or_else(|e| panic!("{e}"))
}

fn command(kind: &str, args: &str, n: u32) -> String {
    format!(
        r#"{{"id":"00000000-0000-4000-8000-{n:012}","idempotency_key":"00000000-0000-4000-9000-{n:012}","kind":"{kind}","args":{args}}}"#
    )
}

fn apply_body(kind: &str, args: &str) -> String {
    format!(
        r#"{{"action":{{"kind":"commands","commands":[{}]}},"actor":"user"}}"#,
        command(kind, args, 1)
    )
}

fn ask(dir: &Path, pipe: &str, token: &str, sub: &str, body: &str) -> (String, i32) {
    let args = vec![sub.to_string(), dir.display().to_string()];
    request(pipe, token, &args, body).unwrap_or_else(|e| panic!("{e}"))
}

fn version(shared: &Arc<Mutex<Shared>>) -> u64 {
    shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .project
        .history
        .version()
}

fn node_body() -> String {
    apply_body("create_node", r#"{"x":0,"y":0}"#)
}

/// A different node, so it cannot collide with `node_body`'s ids.
fn other_node_body() -> String {
    format!(
        r#"{{"action":{{"kind":"commands","commands":[{}]}},"actor":"user"}}"#,
        command("create_node", r#"{"x":25400000,"y":0}"#, 2)
    )
}

/// Done when: an oversized line is refused or dropped while another client
/// is served. The line is 16 MiB and one byte; the host stops reading at
/// 16 MiB, before parsing or checking the token.
#[test]
fn an_oversized_line_is_dropped_while_another_client_is_served() {
    let dir = fresh_project("big");
    let (shared, server, pipe, token) = start(&dir);
    // A request that would commit a node if it were read whole: right token,
    // valid command, padded with blanks past 16 MiB.
    let padded = {
        let stdin = format!("{}{}", other_node_body(), " ".repeat((16 << 20) + 1));
        format!(
            r#"{{"token":"{token}","args":["apply","{}"],"stdin":{}}}"#,
            dir.display().to_string().replace('\\', "\\\\"),
            serde_json::to_string(&stdin).unwrap_or_default()
        )
    };
    assert!(padded.len() > 16 << 20);
    let big = {
        let pipe = pipe.clone();
        std::thread::spawn(move || {
            let mut stream = connect(&pipe);
            for chunk in padded.as_bytes().chunks(1 << 20) {
                if stream.write_all(chunk).is_err() {
                    return;
                }
            }
            let _ = stream.write_all(b"\n");
            let _ = stream.flush();
            // Whatever the host answers, if anything, it is not a commit.
            let mut answer = String::new();
            let _ = BufReader::new(stream).read_line(&mut answer);
        })
    };
    let (out, status) = ask(&dir, &pipe, &token, "apply", &node_body());
    assert_eq!(status, 0, "another client is served: {out}");
    let _ = big.join();
    assert_eq!(version(&shared), 1, "only the second client's commit");
    drop(server);
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Done when: a silent client is dropped while another client is served.
/// It sends nothing; within 10 s the host closes its connection.
#[test]
fn a_silent_client_is_dropped_after_ten_seconds_and_others_are_served() {
    let dir = fresh_project("silent");
    let (shared, server, pipe, token) = start(&dir);
    let started = Instant::now();
    let silent = {
        let pipe = pipe.clone();
        std::thread::spawn(move || {
            let stream = connect(&pipe);
            let mut answer = String::new();
            let _ = BufReader::new(stream).read_line(&mut answer);
            (started.elapsed(), answer)
        })
    };
    let (out, status) = ask(&dir, &pipe, &token, "apply", &node_body());
    assert_eq!(status, 0, "another client is served at once: {out}");
    assert!(started.elapsed() < Duration::from_secs(5));
    let (waited, answer) = silent.join().unwrap_or_else(|_| panic!("silent client"));
    assert!(
        waited >= Duration::from_secs(9) && waited < Duration::from_secs(20),
        "dropped after {waited:?}"
    );
    assert!(
        answer.is_empty() || json(&answer)["ok"] == false,
        "no commit: {answer}"
    );
    assert_eq!(version(&shared), 1);
    drop(server);
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A request that arrives in pieces within the time is still served.
#[test]
fn a_slow_but_timely_request_is_served() {
    let dir = fresh_project("slow");
    let (shared, server, pipe, token) = start(&dir);
    let line = format!(
        r#"{{"token":"{token}","args":["apply","{}"],"stdin":{}}}"#,
        dir.display().to_string().replace('\\', "\\\\"),
        serde_json::to_string(&node_body()).unwrap_or_default()
    );
    let mut stream = connect(&pipe);
    let (first, rest) = line.as_bytes().split_at(line.len() / 2);
    stream.write_all(first).unwrap_or_else(|e| panic!("{e}"));
    stream.flush().unwrap_or_else(|e| panic!("{e}"));
    std::thread::sleep(Duration::from_millis(700));
    stream.write_all(rest).unwrap_or_else(|e| panic!("{e}"));
    stream.write_all(b"\n").unwrap_or_else(|e| panic!("{e}"));
    stream.flush().unwrap_or_else(|e| panic!("{e}"));
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(json(&answer)["status"], 0, "{answer}");
    assert_eq!(version(&shared), 1);
    drop(server);
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Done when: the 200,000-character cases of REVIEW-2 M-3 give responses
/// under 8 KB: a 200,000-character space name is refused, and an unknown
/// command kind of that length is not echoed back whole.
#[test]
fn the_200_000_character_cases_give_small_responses() {
    let dir = fresh_project("long");
    let (shared, server, pipe, token) = start(&dir);
    let long = "n".repeat(200_000);

    let storey = apply_body(
        "set_storey",
        &format!(
            r#"{{"storey":null,"name":"{long}","elevation":{{"value":0,"source":"user_stated"}},"floor_to_floor":{{"value":3048000000,"source":"user_stated"}},"default_ceiling_height":{{"value":2743200000,"source":"user_stated"}}}}"#
        ),
    );
    let (out, status) = ask(&dir, &pipe, &token, "apply", &storey);
    assert_ne!(status, 0, "{}", &out[..out.len().min(300)]);
    assert!(out.len() < 8 * 1024, "{} bytes", out.len());
    let message = json(&out)["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(message.contains("/args/name"), "{message}");
    assert!(message.contains("200"), "{message}");

    let unknown = apply_body(&long, "{}");
    let (out, status) = ask(&dir, &pipe, &token, "apply", &unknown);
    assert_ne!(status, 0);
    assert!(out.len() < 8 * 1024, "{} bytes", out.len());
    assert_eq!(json(&out)["ok"], false);

    // The same through a direct run, with the other ways text is echoed.
    let args = ["apply".to_string(), dir.display().to_string()];
    drop(server);
    drop(shared);
    let (out, _) = archviz_cli::run(&args, &unknown, &mut Fixed(0));
    assert!(out.len() < 8 * 1024, "{} bytes", out.len());
    let (out, _) = archviz_cli::run(&args, &format!("{{\"{long}\":1}}"), &mut Fixed(0));
    assert!(out.len() < 8 * 1024, "{} bytes", out.len());
    let hash = apply_body(
        "create_underlay",
        &format!(r#"{{"name":"U","image":"{long}"}}"#),
    );
    let (out, _) = archviz_cli::run(&args, &hash, &mut Fixed(0));
    assert!(out.len() < 8 * 1024, "{} bytes", out.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every error message is at most 8 KB, whatever the input.
#[test]
fn an_error_message_is_at_most_8_kb() {
    let dir = fresh_project("cap");
    let (out, status) = archviz_cli::run(
        &["apply".to_string(), dir.display().to_string()],
        &"[".repeat(100_000),
        &mut Fixed(0),
    );
    assert_ne!(status, 0);
    let message = json(&out)["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .len();
    assert!(message <= 8 * 1024, "{message}");
    let _ = std::fs::remove_dir_all(&dir);
}
