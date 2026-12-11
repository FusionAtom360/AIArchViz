//! `cargo xtask ue-spike` (T-402, S-2): runs the packaged build on the
//! synthetic packages and prints the result table. DEC-41 chose path C; the
//! other two are gone.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The longest one run may take.
const RUN_LIMIT: Duration = Duration::from_secs(300);

/// The ingest path that is run, by the letter the build takes.
pub const PATHS: [(&str, &str); 1] = [("C", "Buffer loader")];

/// How one run is made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Open a window and sample frame times (gate G-8).
    pub render: bool,
    pub megalights: bool,
    /// Stay open in this path so the scene can be walked.
    pub look: Option<&'static str>,
}

/// The arguments of one run of the packaged build.
pub fn run_args(path: &str, packages: &Path, report: &Path, options: Options) -> Vec<String> {
    let mut args = vec![
        format!("-ArchVizSpike={path}"),
        format!("-ArchVizPackage={}", packages.join("base").display()),
        format!("-ArchVizChanged={}", packages.join("changed").display()),
        format!("-ArchVizReport={}", report.display()),
        format!("-ArchVizMegaLights={}", u8::from(options.megalights)),
        "-nosound".to_string(),
    ];
    if options.look.is_some() {
        args.extend(
            [
                "-windowed",
                "-ResX=1920",
                "-ResY=1080",
                "-ArchVizStay",
                "-ExecCmds=stat fps,stat unit",
            ]
            .map(String::from),
        );
        return args;
    }
    args.push("-unattended".to_string());
    if options.render {
        args.extend(["-windowed", "-ResX=1920", "-ResY=1080", "-ArchVizFrames"].map(String::from));
    } else {
        args.push("-RenderOffscreen".to_string());
    }
    args
}

fn number(v: &Value, decimals: usize) -> Option<String> {
    v.as_f64().map(|n| format!("{n:.decimals$}"))
}

fn of(done: &Value, total: &Value) -> Option<String> {
    Some(format!("{} of {}", done.as_u64()?, total.as_u64()?))
}

/// One cell of a run that loaded; None when the report does not say.
fn cell(measure: usize, r: &Value) -> Option<String> {
    let collision = &r["collision"];
    match measure {
        0 => number(&r["elements"], 0),
        1 => number(&r["load_ms"], 0),
        2 => number(&r["reload_ms"], 0),
        3 => number(&r["moved_on_reload"], 0),
        4 => of(&collision["inside_hit"], &collision["inside_total"]),
        5 => of(&collision["openings_clear"], &collision["openings_total"]),
        6 => of(&r["lights"]["made"], &r["lights"]["total"]),
        7 => Some(format!(
            "{} in {} ms",
            of(&r["swap"]["done"], &r["swap"]["total"])?,
            number(&r["swap"]["ms"], 1)?
        )),
        _ => match (
            number(&r["frames"]["mean_ms"], 1),
            number(&r["frames"]["p99_ms"], 1),
        ) {
            (Some(mean), Some(p99)) => Some(format!("{mean} / {p99}")),
            _ => Some("not measured".to_string()),
        },
    }
}

const MEASURES: [&str; 9] = [
    "Elements loaded",
    "Load (ms)",
    "Reload changed data (ms)",
    "Elements moved by the reload",
    "Points inside solids hit",
    "Openings passable",
    "Lights",
    "Material swaps",
    "Frame time, mean / p99 (ms)",
];

/// The result table in Markdown: one column per path.
pub fn table(reports: &[(&str, Value)]) -> String {
    let row = |name: &str, cells: Vec<String>| format!("| {name} | {} |\n", cells.join(" | "));
    let mut out = row(
        "Measure",
        reports.iter().map(|(p, _)| (*p).to_string()).collect(),
    );
    out += &row("---", reports.iter().map(|_| "---".to_string()).collect());
    for (i, name) in MEASURES.iter().enumerate() {
        let cells = reports.iter().map(|(_, r)| {
            if r["error"].is_null() {
                cell(i, r).unwrap_or_else(|| "missing".to_string())
            } else {
                "not reached".to_string()
            }
        });
        out += &row(name, cells.collect());
    }
    let errors = reports.iter().map(|(_, r)| {
        r["error"]
            .as_str()
            .map_or_else(|| "none".to_string(), |e| e.replace('|', "/"))
    });
    out += &row("Error", errors.collect());
    out
}

/// Runs the packaged build once and returns its report; a build that exits
/// without one, or does not exit in time, is the report's error.
fn run_once(exe: &Path, args: &[String], report: &Path) -> Result<Value, String> {
    match std::fs::remove_file(report) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", report.display())),
    }
    let mut child = Command::new(exe)
        .args(args)
        .spawn()
        .map_err(|e| format!("could not run {}: {e}", exe.display()))?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status.to_string();
        }
        if start.elapsed() > RUN_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            break format!("killed after {} s", RUN_LIMIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let Ok(text) = std::fs::read_to_string(report) else {
        return Ok(json!({"error": format!("the build wrote no report ({status})")}));
    };
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", report.display()))
}

/// Writes the synthetic packages, runs the path on them and prints the
/// table. Reports are kept in `target/spike`.
pub fn run(root: &Path, options: Options) -> Result<(), String> {
    let exe = crate::ue_build::packaged_exe(root);
    if !exe.is_file() {
        return Err(format!(
            "{} not found; run `cargo xtask ue-build`",
            exe.display()
        ));
    }
    let out = root.join("target").join("spike");
    let packages = out.join("packages");
    crate::synth::write(&packages)?;
    if let Some(path) = options.look {
        let args = run_args(path, &packages, &out.join("report-look.json"), options);
        println!("path {path}: close the window to finish");
        let status = Command::new(&exe)
            .args(args)
            .status()
            .map_err(|e| format!("could not run {}: {e}", exe.display()))?;
        println!("the build exited ({status})");
        return Ok(());
    }
    let mut reports = Vec::new();
    for (path, name) in PATHS {
        println!("path {path}: {name}");
        let report = out.join(format!("report-{path}.json"));
        let args = run_args(path, &packages, &report, options);
        reports.push((path, run_once(&exe, &args, &report)?));
    }
    let megalights = if options.megalights { "on" } else { "off" };
    println!("\nMegaLights {megalights}\n\n{}", table(&reports));
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_headless_run_names_the_path_the_packages_and_the_report() {
        let args = run_args("C", Path::new("p"), Path::new("r.json"), Options::default());
        for expected in [
            "-ArchVizSpike=C".to_string(),
            format!("-ArchVizPackage={}", Path::new("p").join("base").display()),
            format!(
                "-ArchVizChanged={}",
                Path::new("p").join("changed").display()
            ),
            "-ArchVizReport=r.json".to_string(),
            "-ArchVizMegaLights=0".to_string(),
            // Rendered off screen, not -nullrhi, so lights and meshes are
            // made as in a real run.
            "-RenderOffscreen".to_string(),
            "-unattended".to_string(),
        ] {
            assert!(args.contains(&expected), "{expected} missing: {args:?}");
        }
        assert!(
            !args
                .iter()
                .any(|a| a == "-nullrhi" || a == "-ArchVizFrames"),
            "{args:?}"
        );
    }

    /// T-403: the paths not chosen are no longer run.
    #[test]
    fn only_the_chosen_path_is_run() {
        assert_eq!(PATHS.map(|(path, _)| path).as_slice(), ["C"]);
    }

    #[test]
    fn a_rendered_run_opens_a_window_of_a_fixed_size() {
        let options = Options {
            render: true,
            megalights: true,
            ..Options::default()
        };
        let args = run_args("C", Path::new("p"), Path::new("r.json"), options);
        assert!(!args.iter().any(|a| a == "-RenderOffscreen"), "{args:?}");
        for expected in [
            "-windowed",
            "-ArchVizFrames",
            "-ResX=1920",
            "-ResY=1080",
            "-ArchVizMegaLights=1",
        ] {
            assert!(args.iter().any(|a| a == expected), "{expected}: {args:?}");
        }
    }

    #[test]
    fn a_look_run_stays_open_with_the_performance_overlay() {
        let options = Options {
            look: Some("C"),
            ..Options::default()
        };
        let args = run_args("C", Path::new("p"), Path::new("r.json"), options);
        for expected in ["-windowed", "-ArchVizStay", "-ExecCmds=stat fps,stat unit"] {
            assert!(args.iter().any(|a| a == expected), "{expected}: {args:?}");
        }
        // Nothing is sampled, so nothing ends the run but the user.
        assert!(
            !args
                .iter()
                .any(|a| a == "-RenderOffscreen" || a == "-ArchVizFrames" || a == "-unattended"),
            "{args:?}"
        );
    }

    fn loaded() -> Value {
        json!({
            "error": null, "load_ms": 1234.4, "reload_ms": 987.6,
            "elements": 500, "moved_on_reload": 386,
            "collision": {"inside_hit": 540, "inside_total": 540,
                "openings_clear": 40, "openings_total": 40},
            "lights": {"made": 48, "total": 48},
            "swap": {"done": 26, "total": 26, "ms": 3.2},
            "frames": null, "megalights": false
        })
    }

    #[test]
    fn the_table_has_a_column_per_path_and_says_what_was_not_reached() {
        let refused = json!({"error": "assets/x.glb: glb file format is not supported"});
        let text = table(&[("A", refused), ("C", loaded())]);
        let row = |name: &str| -> String {
            text.lines()
                .find(|l| l.starts_with(&format!("| {name} |")))
                .unwrap_or_default()
                .to_string()
        };
        assert_eq!(row("Measure"), "| Measure | A | C |");
        assert_eq!(
            row("Elements loaded"),
            "| Elements loaded | not reached | 500 |"
        );
        assert_eq!(row("Load (ms)"), "| Load (ms) | not reached | 1234 |");
        assert_eq!(
            row("Reload changed data (ms)"),
            "| Reload changed data (ms) | not reached | 988 |"
        );
        assert_eq!(
            row("Elements moved by the reload"),
            "| Elements moved by the reload | not reached | 386 |"
        );
        assert_eq!(
            row("Points inside solids hit"),
            "| Points inside solids hit | not reached | 540 of 540 |"
        );
        assert_eq!(
            row("Openings passable"),
            "| Openings passable | not reached | 40 of 40 |"
        );
        assert_eq!(row("Lights"), "| Lights | not reached | 48 of 48 |");
        assert_eq!(
            row("Material swaps"),
            "| Material swaps | not reached | 26 of 26 in 3.2 ms |"
        );
        assert_eq!(
            row("Frame time, mean / p99 (ms)"),
            "| Frame time, mean / p99 (ms) | not reached | not measured |"
        );
        assert!(row("Error").contains("not supported"), "{text}");
        assert!(row("Error").ends_with("| none |"), "{text}");
    }

    #[test]
    fn frame_times_and_a_crash_are_shown() {
        let mut rendered = loaded();
        rendered["frames"] = json!({"mean_ms": 11.25, "p99_ms": 16.04});
        let text = table(&[
            ("B", json!({"error": "the build exited with code 3"})),
            ("C", rendered),
        ]);
        assert!(text.contains("| not reached | 11.2 / 16.0 |"), "{text}");
        assert!(text.contains("code 3"), "{text}");
    }
}
