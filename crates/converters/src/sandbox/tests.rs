use super::*;
use std::net::TcpListener;
use std::path::Path;
use std::time::Instant;

fn system32(name: &str) -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(name)
}

/// A fresh directory under the target folder of this test run.
fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-sandbox-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn basic_env(dir: &Path) -> Vec<(String, String)> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let temp = dir.display().to_string();
    vec![
        ("SystemRoot".into(), root.clone()),
        ("PATH".into(), format!("{root}\\System32")),
        ("TEMP".into(), temp.clone()),
        ("TMP".into(), temp.clone()),
        ("USERPROFILE".into(), temp.clone()),
        ("LOCALAPPDATA".into(), temp.clone()),
        ("APPDATA".into(), temp),
    ]
}

fn spec(dir: &Path, program: PathBuf, args: &[&str], policy: IsolationPolicy) -> RunSpec {
    RunSpec {
        program,
        args: args.iter().map(|a| (*a).to_string()).collect(),
        work_dir: dir.to_path_buf(),
        env: basic_env(dir),
        limits: Limits {
            wall_time: Duration::from_secs(30),
            memory_bytes: 1024 * 1024 * 1024,
            max_processes: 8,
        },
        policy,
    }
}

fn cmd(dir: &Path, script: &str, policy: IsolationPolicy) -> RunSpec {
    spec(dir, system32("cmd.exe"), &["/d", "/c", script], policy)
}

const POLICIES: [IsolationPolicy; 2] =
    [IsolationPolicy::AppContainerOnly, IsolationPolicy::JobOnly];

#[test]
fn output_and_exit_code_are_reported() {
    for policy in POLICIES {
        let dir = work_dir("exit");
        let r = run_confined(&cmd(&dir, "echo hello&& exit 3", policy)).unwrap();
        assert_eq!(r.outcome, Outcome::Exited(3), "{policy:?}");
        assert!(r.stdout.contains("hello"), "{policy:?}: {:?}", r.stdout);
        let want = if policy == IsolationPolicy::JobOnly {
            Isolation::JobOnly
        } else {
            Isolation::AppContainer
        };
        assert_eq!(r.isolation, want);
    }
}

#[test]
fn the_child_runs_in_the_work_directory_and_may_write_there() {
    for policy in POLICIES {
        let dir = work_dir("write");
        let r = run_confined(&cmd(&dir, "echo data> made.txt", policy)).unwrap();
        assert_eq!(r.outcome, Outcome::Exited(0), "{policy:?}: {}", r.stderr);
        assert!(dir.join("made.txt").exists(), "{policy:?}");
    }
}

#[test]
fn a_hung_child_is_killed_at_the_wall_time() {
    for policy in POLICIES {
        let dir = work_dir("hang");
        let mut s = cmd(&dir, "for /l %i in (1,0,2) do @rem", policy);
        s.limits.wall_time = Duration::from_secs(2);
        let start = Instant::now();
        let r = run_confined(&s).unwrap();
        assert_eq!(r.outcome, Outcome::TimedOut, "{policy:?}");
        assert!(start.elapsed() < Duration::from_secs(15), "{policy:?}");
    }
}

#[test]
fn the_whole_process_tree_dies_with_the_run() {
    let dir = work_dir("tree");
    // The child starts a second cmd that would write a file after a delay.
    let script = "start /b cmd /d /c \"for /l %i in (1,1,30000) do @rem & echo late> late.txt\" & for /l %i in (1,0,2) do @rem";
    let mut s = cmd(&dir, script, IsolationPolicy::JobOnly);
    s.limits.wall_time = Duration::from_secs(1);
    let r = run_confined(&s).unwrap();
    assert_eq!(r.outcome, Outcome::TimedOut);
    std::thread::sleep(Duration::from_secs(3));
    assert!(!dir.join("late.txt").exists());
}

#[test]
fn a_missing_program_is_a_setup_error() {
    let dir = work_dir("missing");
    let s = spec(
        &dir,
        dir.join("no-such-tool.exe"),
        &[],
        IsolationPolicy::JobOnly,
    );
    assert!(matches!(run_confined(&s), Err(SandboxError::Setup(_))));
}

#[test]
fn the_environment_is_only_what_the_caller_lists() {
    // A listed variable reaches the child; this process's own do not.
    let dir = work_dir("env");
    let mut s = cmd(&dir, "set ARCHVIZ_PROBE", IsolationPolicy::JobOnly);
    s.env.push(("ARCHVIZ_PROBE".into(), "listed".into()));
    let r = run_confined(&s).unwrap();
    assert!(r.stdout.contains("ARCHVIZ_PROBE=listed"), "{:?}", r.stdout);
    let r = run_confined(&cmd(&dir, "set", IsolationPolicy::JobOnly)).unwrap();
    // Variables this process has (a real user's) are absent, and the profile is the work directory.
    assert!(!r.stdout.contains("USERNAME="), "{:?}", r.stdout);
    assert!(!r.stdout.contains("COMPUTERNAME="), "{:?}", r.stdout);
    assert!(!r.stdout.contains("OS=Windows_NT"), "{:?}", r.stdout);
    assert!(
        r.stdout.contains(&format!("USERPROFILE={}", dir.display())),
        "{:?}",
        r.stdout
    );
}

#[test]
fn writes_outside_the_work_directory_are_refused_in_an_app_container() {
    let dir = work_dir("jail");
    let other = work_dir("elsewhere");
    let target = other.join("f.txt");
    // The temp path has no spaces, and cmd does not read a backslash-escaped quote.
    let script = format!("echo x> {}", target.display());
    let r = run_confined(&cmd(&dir, &script, IsolationPolicy::AppContainerOnly)).unwrap();
    assert_ne!(r.outcome, Outcome::Exited(0));
    assert!(!target.exists());
    // The same write with the job object alone works, so the refusal is the container's.
    let r = run_confined(&cmd(&dir, &script, IsolationPolicy::JobOnly)).unwrap();
    assert_eq!(r.outcome, Outcome::Exited(0));
    assert!(target.exists());
}

#[test]
fn an_app_container_gets_a_temp_folder_that_exists_and_is_writable() {
    // Windows points TEMP of a container process under LOCALAPPDATA, which
    // is the work directory here. Programs such as FreeCAD fail when that
    // folder is missing.
    let dir = work_dir("ac-temp");
    let r = run_confined(&cmd(
        &dir,
        "echo x> %TEMP%\\probe.txt",
        IsolationPolicy::AppContainerOnly,
    ))
    .unwrap();
    assert_eq!(r.outcome, Outcome::Exited(0), "{}", r.stderr);
    assert!(r.stderr.is_empty(), "{}", r.stderr);
}

/// Connects to a local listener with curl and says whether it was accepted.
fn reaches_listener(policy: IsolationPolicy) -> bool {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let dir = work_dir("net");
    let url = format!("http://127.0.0.1:{port}/");
    let s = spec(
        &dir,
        system32("curl.exe"),
        &["--silent", "--max-time", "5", "--output", "NUL", &url],
        policy,
    );
    let _ = run_confined(&s).unwrap();
    listener.accept().is_ok()
}

#[test]
fn the_network_is_blocked_in_an_app_container_and_open_without_one() {
    assert!(
        reaches_listener(IsolationPolicy::JobOnly),
        "curl never connected without a container"
    );
    assert!(!reaches_listener(IsolationPolicy::AppContainerOnly));
}

#[test]
fn the_memory_limit_stops_a_runaway_child() {
    let dir = work_dir("memory");
    let mut s = spec(
        &dir,
        system32("WindowsPowerShell\\v1.0\\powershell.exe"),
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference = 'Stop'; $a = [byte[]]::new(900MB); $a[0] = 1", // no cmdlet lookup
        ],
        IsolationPolicy::JobOnly,
    );
    // With room for it the same script succeeds, so the refusal below is the limit's.
    s.limits.memory_bytes = 3 * 1024 * 1024 * 1024;
    let r = run_confined(&s).unwrap();
    assert_eq!(r.outcome, Outcome::Exited(0), "{}", r.stderr);
    s.limits.memory_bytes = 300 * 1024 * 1024;
    let r = run_confined(&s).unwrap();
    assert!(
        matches!(r.outcome, Outcome::Exited(c) if c != 0),
        "{:?}",
        r.outcome
    );
}
