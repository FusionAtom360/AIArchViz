//! `cargo xtask package [--verify]` (T-407, Q-128): a per-user Windows
//! installer made with Inno Setup 6 that installs the egui app and the
//! packaged UE viewer side by side, in one folder named for the version.
//!
//! The installer is written to `target/package/ArchViz-Setup-<version>.exe`.
//! It needs the packaged viewer of `cargo xtask ue-build` and builds the
//! release app itself. Inno Setup is found at `ARCHVIZ_ISCC`, else in its
//! per-user install folder, else in Program Files.
//!
//! `--verify` installs it silently into a temporary folder, uninstalls it,
//! and fails on any file, Start Menu or Uninstall registry key left behind.
//! That is a stand-in for a clean machine, not one (Q-128 4).

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::package_pascal::iss_code;
use crate::package_scenarios::{inspect_default, inspect_install, prepare_scenario, scenarios};
use crate::package_tools::{StagedTool, iss_components, iss_files, iss_run, load_pins, stage};

/// The environment variable that names `ISCC.exe`.
pub const ISCC_ENV: &str = "ARCHVIZ_ISCC";

/// The one version of the app and the viewer: the workspace's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What `cargo xtask package` was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    pub verify: bool,
}

/// Reads the arguments after `package`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options { verify: false };
    for arg in args {
        match arg.as_str() {
            "--verify" => options.verify = true,
            other => return Err(format!("xtask package: unknown argument `{other}`")),
        }
    }
    Ok(options)
}

/// Where the installer's inputs and output are.
pub struct Layout {
    pub version: String,
    /// The folder holding `archviz-app.exe` and `archviz-mcp.exe`.
    pub app_dir: PathBuf,
    /// The packaged UE build (`cargo xtask ue-build`).
    pub viewer_dir: PathBuf,
    /// The folder the installer is written to.
    pub out_dir: PathBuf,
    /// The pinned external tools it carries (T-519).
    pub tools: Vec<StagedTool>,
}

impl Layout {
    pub fn of(root: &Path) -> Layout {
        Layout {
            version: VERSION.to_string(),
            app_dir: root.join("target").join("release"),
            viewer_dir: root.join("target").join("ue").join("Windows"),
            out_dir: root.join("target").join("package"),
            tools: Vec::new(),
        }
    }
}

/// The installer's file name, without its folder.
pub fn installer_name(version: &str) -> String {
    format!("ArchViz-Setup-{version}")
}

/// The Inno Setup script. One folder per version, `app` and `viewer` inside
/// it, per user (no elevation), and an uninstaller that removes the version's
/// whole folder, files the viewer wrote at run time included.
pub fn iss_script(layout: &Layout) -> String {
    let v = &layout.version;
    let app = layout.app_dir.display();
    let viewer = layout.viewer_dir.display();
    let out = layout.out_dir.display();
    let name = installer_name(v);
    let (components, tool_files) = (iss_components(&layout.tools), iss_files(&layout.tools));
    let (run_section, code) = (iss_run(&layout.tools), iss_code(&layout.tools));
    format!(
        "[Setup]\n\
AppId=ArchViz-{v}\n\
AppName=ArchViz {v}\n\
AppVersion={v}\n\
AppPublisher=ArchViz\n\
PrivilegesRequired=lowest\n\
DefaultDirName={{localappdata}}\\Programs\\ArchViz\\{v}\n\
DefaultGroupName=ArchViz {v}\n\
DisableProgramGroupPage=yes\n\
DisableDirPage=auto\n\
UninstallDisplayName=ArchViz {v}\n\
OutputDir={out}\n\
OutputBaseFilename={name}\n\
Compression=lzma2/fast\n\
SolidCompression=no\n\
ArchitecturesAllowed=x64compatible\n\
ArchitecturesInstallIn64BitMode=x64compatible\n\
\n\
{components}[Files]\n\
Source: \"{app}\\archviz-app.exe\"; DestDir: \"{{app}}\\app\"; Flags: ignoreversion\n\
Source: \"{app}\\archviz-mcp.exe\"; DestDir: \"{{app}}\\app\"; Flags: ignoreversion\n\
Source: \"{app}\\archviz-texture-worker.exe\"; DestDir: \"{{app}}\\app\"; Flags: ignoreversion\n\
Source: \"{viewer}\\*\"; DestDir: \"{{app}}\\viewer\"; Flags: ignoreversion recursesubdirs createallsubdirs\n\
{tool_files}\n\
{run_section}[Icons]\n\
Name: \"{{group}}\\ArchViz {v}\"; Filename: \"{{app}}\\app\\archviz-app.exe\"\n\
Name: \"{{group}}\\ArchViz {v} viewer\"; Filename: \"{{app}}\\viewer\\ArchVizHost.exe\"\n\
\n\
[UninstallDelete]\n\
Type: filesandordirs; Name: \"{{app}}\"\n\
{code}"
    )
}

/// The differences between two listings, `+ x` for what `after` has and
/// `before` lacks, `- x` for the reverse. Empty when they match.
pub fn residue(before: &BTreeSet<String>, after: &BTreeSet<String>) -> Vec<String> {
    let added = after.difference(before).map(|x| format!("+ {x}"));
    let removed = before.difference(after).map(|x| format!("- {x}"));
    added.chain(removed).collect()
}

/// `ISCC.exe`: `from_env` when set, else Inno Setup 6 in the per-user folder
/// under `local_appdata`, else in Program Files.
pub fn iscc_path(from_env: Option<OsString>, local_appdata: Option<OsString>) -> PathBuf {
    if let Some(p) = from_env {
        return PathBuf::from(p);
    }
    if let Some(base) = local_appdata {
        let p = Path::new(&base)
            .join("Programs")
            .join("Inno Setup 6")
            .join("ISCC.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe")
}

/// Runs `proofs` (the check with `--require-proofs`, T-660), builds the
/// release app, then the installer. Returns its path.
pub fn build(root: &Path, proofs: impl FnOnce() -> Result<(), String>) -> Result<PathBuf, String> {
    let mut layout = Layout::of(root);
    if !layout.viewer_dir.join("ArchVizHost.exe").is_file() {
        return Err(format!(
            "xtask package: no packaged viewer in {}; run `cargo xtask ue-build` first",
            layout.viewer_dir.display()
        ));
    }
    proofs()?;
    layout.tools = stage(&layout.out_dir)?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    run(
        Command::new(cargo)
            .args([
                "build",
                "--release",
                "--locked",
                "-p",
                "archviz-app",
                "-p",
                "archviz-mcp",
                "-p",
                "archviz-converters",
            ])
            .current_dir(root),
        "cargo build --release",
    )?;
    let iscc = iscc_path(std::env::var_os(ISCC_ENV), std::env::var_os("LOCALAPPDATA"));
    if !iscc.is_file() {
        return Err(format!(
            "xtask package: Inno Setup not found at {}; install it (`winget install JRSoftware.InnoSetup`) or set {ISCC_ENV}",
            iscc.display()
        ));
    }
    std::fs::create_dir_all(&layout.out_dir)
        .map_err(|e| format!("could not create {}: {e}", layout.out_dir.display()))?;
    let script = layout.out_dir.join("archviz.iss");
    std::fs::write(&script, iss_script(&layout))
        .map_err(|e| format!("could not write {}: {e}", script.display()))?;
    run(Command::new(&iscc).arg("/Q").arg(&script), "ISCC")?;
    let installer = layout
        .out_dir
        .join(format!("{}.exe", installer_name(&layout.version)));
    if installer.is_file() {
        Ok(installer)
    } else {
        Err(format!("ISCC wrote no {}", installer.display()))
    }
}

fn run(command: &mut Command, what: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("could not run {what}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} exited with {status}"))
    }
}

/// Every file and folder under `dir`, relative, `/`-separated, sorted.
fn tree(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if let Ok(rel) = p.strip_prefix(dir) {
                out.insert(rel.to_string_lossy().replace('\\', "/"));
            }
            if p.is_dir() {
                stack.push(p);
            }
        }
    }
    out
}

/// The subkey names of an HKCU key, from `reg query`.
fn reg_keys(key: &str) -> BTreeSet<String> {
    let Ok(out) = Command::new("reg").args(["query", key]).output() else {
        return BTreeSet::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| l.to_ascii_lowercase().starts_with("hkey_"))
        .map(str::to_string)
        .collect()
}

/// What an install may leave behind, listed in one set: the install folder's
/// parent, the user's Start Menu programs, and the HKCU Uninstall keys.
fn snapshot(install_parent: &Path) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    all.extend(
        tree(install_parent)
            .into_iter()
            .map(|x| format!("file {x}")),
    );
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let menu = Path::new(&appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        all.extend(tree(&menu).into_iter().map(|x| format!("menu {x}")));
    }
    all.extend(
        reg_keys(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall")
            .into_iter()
            .map(|x| format!("reg {x}")),
    );
    all
}

/// Installs `installer` silently into a temporary folder, checks the app and
/// the viewer are there, uninstalls, and fails on any difference from the
/// listing taken before. It does this once on the machine as it is, then once
/// for each tool case of Q-148 3 with stand-in tools (T-519).
pub fn verify(installer: &Path, version: &str) -> Result<(), String> {
    let id = std::process::id();
    let parent = std::env::temp_dir().join(format!("archviz-install-check-{id}"));
    let stubs = std::env::temp_dir().join(format!("archviz-install-stubs-{id}"));
    let empty_root = stubs.join("program-files");
    for dir in [&parent, &empty_root] {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    let result = verify_cases(installer, version, &parent, &stubs, &empty_root);
    let _ = std::fs::remove_dir_all(&parent);
    let _ = std::fs::remove_dir_all(&stubs);
    result
}

fn verify_cases(
    installer: &Path,
    version: &str,
    parent: &Path,
    stubs: &Path,
    empty_root: &Path,
) -> Result<(), String> {
    let dir = parent.join(version);
    let before = snapshot(parent);
    let pins = load_pins()?;
    println!("xtask package: install on this machine as it is");
    install_and_remove(installer, &dir, parent, &before, &[], &|d| {
        inspect_default(d, &pins)
    })?;
    for case in scenarios(&pins) {
        println!("xtask package: install case: {}", case.name);
        let (args, made) = prepare_scenario(&pins, &case, stubs, empty_root)?;
        install_and_remove(installer, &dir, parent, &before, &args, &|d| {
            inspect_install(d, &made)
        })?;
    }
    Ok(())
}

fn install_and_remove(
    installer: &Path,
    dir: &Path,
    parent: &Path,
    before: &BTreeSet<String>,
    extra_args: &[String],
    inspect: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    run(
        Command::new(installer)
            .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"])
            .arg(format!("/DIR={}", dir.display()))
            .args(extra_args),
        "the installer",
    )?;
    let uninstaller = dir.join("unins000.exe");
    let installed = check_installed(dir, &uninstaller).and_then(|()| inspect(dir));
    println!("xtask package: installed {} files", tree(dir).len());
    run(
        Command::new(&uninstaller).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]),
        "the uninstaller",
    )?;
    // The uninstaller finishes its own deletion in a copy of itself, so give
    // it a moment to go.
    for _ in 0..50 {
        if !dir.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    installed?;
    let left = residue(before, &snapshot(parent));
    if left.is_empty() {
        println!("xtask package: uninstall left no residue (files, Start Menu, Uninstall keys)");
        Ok(())
    } else {
        Err(format!("uninstall left residue:\n{}", left.join("\n")))
    }
}

/// The app, the viewer and the uninstaller are in the install folder.
fn check_installed(dir: &Path, uninstaller: &Path) -> Result<(), String> {
    for needed in [
        r"app\archviz-app.exe",
        r"app\archviz-mcp.exe",
        r"app\archviz-texture-worker.exe",
        r"viewer\ArchVizHost.exe",
    ] {
        if !dir.join(needed).is_file() {
            return Err(format!(
                "installed, but {} is missing",
                dir.join(needed).display()
            ));
        }
    }
    if uninstaller.is_file() {
        Ok(())
    } else {
        Err(format!(
            "installed, but {} is missing",
            uninstaller.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            version: "1.2.3".to_string(),
            app_dir: PathBuf::from(r"C:\w\target\release"),
            viewer_dir: PathBuf::from(r"C:\w\target\ue\Windows"),
            out_dir: PathBuf::from(r"C:\w\target\package"),
            tools: Vec::new(),
        }
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn the_version_is_the_workspace_version() {
        assert_eq!(VERSION, "0.4.0");
        assert_eq!(Layout::of(Path::new("w")).version, VERSION);
    }

    #[test]
    fn the_install_is_per_user_and_in_a_folder_named_for_the_version() {
        let s = iss_script(&layout());
        assert!(s.contains("PrivilegesRequired=lowest\n"), "{s}");
        assert!(s.contains("DefaultDirName={localappdata}\\Programs\\ArchViz\\1.2.3\n"));
        assert!(
            s.contains("AppId=ArchViz-1.2.3\n"),
            "one uninstall entry per version"
        );
        assert!(s.contains("OutputBaseFilename=ArchViz-Setup-1.2.3\n"));
    }

    #[test]
    fn the_app_and_the_viewer_sit_side_by_side() {
        let s = iss_script(&layout());
        assert!(s.contains(
            "Source: \"C:\\w\\target\\release\\archviz-app.exe\"; DestDir: \"{app}\\app\""
        ));
        assert!(s.contains(
            "Source: \"C:\\w\\target\\release\\archviz-mcp.exe\"; DestDir: \"{app}\\app\""
        ));
        // The app's texture import runs this worker from beside itself (T-513b).
        assert!(s.contains(
            "Source: \"C:\\w\\target\\release\\archviz-texture-worker.exe\"; DestDir: \"{app}\\app\""
        ));
        assert!(
            s.contains("Source: \"C:\\w\\target\\ue\\Windows\\*\"; DestDir: \"{app}\\viewer\"")
        );
        assert!(s.contains("recursesubdirs"));
    }

    #[test]
    fn each_version_has_a_start_menu_group_and_the_uninstall_removes_its_folder() {
        let s = iss_script(&layout());
        assert!(s.contains("DefaultGroupName=ArchViz 1.2.3\n"));
        assert!(s.contains(
            "Name: \"{group}\\ArchViz 1.2.3\"; Filename: \"{app}\\app\\archviz-app.exe\""
        ));
        assert!(s.contains("[UninstallDelete]\nType: filesandordirs; Name: \"{app}\"\n"));
    }

    #[test]
    fn residue_names_every_difference_and_is_empty_for_equal_listings() {
        let a = set(&["file x", "reg k"]);
        assert!(residue(&a, &a).is_empty());
        let b = set(&["file x", "menu m"]);
        assert_eq!(residue(&a, &b), vec!["+ menu m", "- reg k"]);
    }

    #[test]
    fn arguments_are_checked() {
        assert_eq!(parse_args(&[]), Ok(Options { verify: false }));
        assert_eq!(
            parse_args(&["--verify".to_string()]),
            Ok(Options { verify: true })
        );
        assert!(parse_args(&["--fast".to_string()]).is_err());
    }

    #[test]
    fn the_installer_tool_comes_from_the_environment_first() {
        let p = iscc_path(Some(OsString::from(r"D:\x\ISCC.exe")), None);
        assert_eq!(p, PathBuf::from(r"D:\x\ISCC.exe"));
        let d = iscc_path(None, None);
        assert!(d.ends_with("ISCC.exe"));
    }

    #[test]
    fn a_listing_of_a_folder_is_sorted_and_relative() {
        let dir = std::env::temp_dir().join(format!("archviz-tree-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("b").join("f.txt"), "x").unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let got: Vec<String> = tree(&dir).into_iter().collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, vec!["a.txt", "b", "b/f.txt"]);
    }
}
