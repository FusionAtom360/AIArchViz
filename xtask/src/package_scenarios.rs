//! The install cases `cargo xtask package --verify` runs for the pinned tools
//! (T-519, Q-148 3) and the checks on what each install left.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use archviz_core::{ToolPin, ToolSource, parse_tool_settings};

use crate::package_tools::load_pins;

/// What a stand-in for a tool says for one install case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stub {
    /// A stand-in that prints the pinned version: used, nothing copied.
    Pinned,
    /// A stand-in of another version: left untouched, ours is installed.
    Other,
    /// Nothing found: ours is installed.
    Absent,
}

/// Each tool's case and, for a stand-in, its file.
pub type MadeStubs = BTreeMap<String, (Stub, Option<PathBuf>)>;

/// One install run of `--verify`: what each tool looks like beforehand.
#[derive(Debug, Clone)]
pub struct Scenario {
    pub name: &'static str,
    pub tools: Vec<(String, Stub)>,
}

/// The three cases of Q-148 3, each tried for each tool across the runs.
pub fn scenarios(pins: &[ToolPin]) -> Vec<Scenario> {
    let all = |stub| {
        pins.iter()
            .map(|p| (p.id.clone(), stub))
            .collect::<Vec<_>>()
    };
    // The first tool pinned, the others absent.
    let mixed = pins
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                p.id.clone(),
                if i == 0 { Stub::Pinned } else { Stub::Absent },
            )
        })
        .collect();
    vec![
        Scenario {
            name: "pinned versions already installed",
            tools: all(Stub::Pinned),
        },
        Scenario {
            name: "only other versions installed",
            tools: all(Stub::Other),
        },
        Scenario {
            name: "one pinned, the rest not installed",
            tools: mixed,
        },
    ]
}

/// Checks `tools.ini` against each tool's case. `stub_path` is where a pinned
/// stand-in is; a tool installed by us is under `install_dir\tools\<id>`.
pub fn check_settings(
    ini: &str,
    expect: &[(&str, Stub, Option<&str>)],
    install_dir: &Path,
) -> Result<(), String> {
    let settings = parse_tool_settings(ini);
    let pins = load_pins()?;
    for (id, stub, stub_path) in expect {
        let s = settings
            .get(*id)
            .ok_or_else(|| format!("{id}: no entry in tools.ini"))?;
        let exe = pins
            .iter()
            .find(|p| p.id == *id)
            .map_or("", |p| p.exe.as_str());
        let (want_source, want_path) = match stub {
            Stub::Pinned => (ToolSource::Found, stub_path.unwrap_or_default().to_string()),
            Stub::Other | Stub::Absent => (
                ToolSource::Bundled,
                install_dir
                    .join("tools")
                    .join(id)
                    .join(exe)
                    .display()
                    .to_string(),
            ),
        };
        if s.source != want_source || !s.path.eq_ignore_ascii_case(&want_path) {
            return Err(format!(
                "{id}: tools.ini says {:?} {}, expected {want_source:?} {want_path}",
                s.source, s.path
            ));
        }
    }
    Ok(())
}

/// The stand-in scripts for one scenario, written under `dir`, and the
/// installer arguments that point at them. Returns the arguments and, for each
/// tool, the stand-in files that must survive the install unchanged.
pub fn prepare_scenario(
    pins: &[ToolPin],
    scenario: &Scenario,
    dir: &Path,
    empty_root: &Path,
) -> Result<(Vec<String>, MadeStubs), String> {
    let mut args = vec![format!("/TOOLROOT={}", empty_root.display())];
    let mut made = BTreeMap::new();
    for (id, stub) in &scenario.tools {
        let pin = pins
            .iter()
            .find(|p| p.id == *id)
            .ok_or_else(|| format!("no pin {id}"))?;
        let says = match stub {
            Stub::Absent => {
                made.insert(id.clone(), (*stub, None));
                continue;
            }
            Stub::Pinned => pin.version_text.clone(),
            Stub::Other => format!("{} 0.0.1", pin.name),
        };
        let path = dir.join(format!(
            "{id}-{}.cmd",
            if *stub == Stub::Pinned {
                "pinned"
            } else {
                "other"
            }
        ));
        std::fs::write(&path, format!("@echo off\r\necho {says}\r\n"))
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        args.push(format!("/{}={}", pin.env, path.display()));
        made.insert(id.clone(), (*stub, Some(path)));
    }
    Ok((args, made))
}

/// After an install: `tools.ini` matches the case, our copies are there
/// exactly when they should be, with their licence and source offer, and
/// the stand-ins are untouched.
pub fn inspect_install(dir: &Path, made: &MadeStubs) -> Result<(), String> {
    let pins = load_pins()?;
    let ini = std::fs::read_to_string(dir.join("tools.ini"))
        .map_err(|e| format!("no tools.ini in the install: {e}"))?;
    let shown: Vec<String> = made
        .values()
        .map(|(_, p)| {
            p.as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        })
        .collect();
    let expect: Vec<(&str, Stub, Option<&str>)> = made
        .iter()
        .zip(&shown)
        .map(|((id, (stub, path)), text)| {
            (id.as_str(), *stub, path.as_ref().map(|_| text.as_str()))
        })
        .collect();
    check_settings(&ini, &expect, dir)?;
    for (id, (stub, path)) in made {
        let pin = pins
            .iter()
            .find(|p| p.id == *id)
            .ok_or_else(|| format!("no pin {id}"))?;
        let ours = dir.join("tools").join(id);
        match stub {
            Stub::Pinned => {
                if ours.exists() {
                    return Err(format!(
                        "{id}: a pinned copy was found, but a copy was installed"
                    ));
                }
            }
            Stub::Other | Stub::Absent => {
                for needed in [
                    pin.exe.as_str(),
                    pin.license_file.as_str(),
                    "SOURCE-OFFER.txt",
                ] {
                    if !ours.join(needed).is_file() {
                        return Err(format!("{id}: our copy lacks {needed}"));
                    }
                }
            }
        }
        if let Some(p) = path.as_ref().filter(|p| !p.is_file()) {
            return Err(format!(
                "{id}: the existing install {} was removed",
                p.display()
            ));
        }
    }
    Ok(())
}

/// After an install on the machine as it is: `tools.ini` has an entry for
/// every pinned tool, each pointing at a file.
pub fn inspect_default(dir: &Path, pins: &[ToolPin]) -> Result<(), String> {
    let ini = std::fs::read_to_string(dir.join("tools.ini"))
        .map_err(|e| format!("no tools.ini in the install: {e}"))?;
    let settings = parse_tool_settings(&ini);
    for pin in pins {
        let s = settings
            .get(&pin.id)
            .ok_or_else(|| format!("{}: no entry in tools.ini", pin.id))?;
        if !Path::new(&s.path).is_file() {
            return Err(format!(
                "{}: tools.ini names {}, which is not a file",
                pin.id, s.path
            ));
        }
        println!("xtask package: {} uses {:?} {}", pin.id, s.source, s.path);
    }
    Ok(())
}
