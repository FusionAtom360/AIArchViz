//! T-519: the installer carries FreeCAD and Blender, finds a pinned copy
//! before it installs its own, and leaves other installs alone (Q-148).

use std::path::{Path, PathBuf};

use archviz_core::ToolPin;

use crate::package::{Layout, iss_script};
use crate::package_pascal::{iss_code, pascal_quote};
use crate::package_scenarios::{Scenario, Stub, check_settings, scenarios};
use crate::package_tools::{
    StagedTool, glob_matches, iss_components, iss_files, iss_run, load_pins, root_of, source_offer,
};

fn pin(id: &str) -> ToolPin {
    load_pins()
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
}

fn staged() -> Vec<StagedTool> {
    load_pins()
        .unwrap()
        .into_iter()
        .map(|pin| StagedTool {
            root: PathBuf::from(format!(r"C:\Tools\{}", pin.id)),
            notices: PathBuf::from(format!(r"C:\w\target\package\notices\{}", pin.id)),
            pin,
        })
        .collect()
}

fn layout_with_tools() -> Layout {
    Layout {
        version: "1.2.3".to_string(),
        app_dir: PathBuf::from(r"C:\w\target\release"),
        viewer_dir: PathBuf::from(r"C:\w\target\ue\Windows"),
        out_dir: PathBuf::from(r"C:\w\target\package"),
        tools: staged(),
    }
}

#[test]
fn the_pins_are_read_from_tools_toml_in_the_one_place() {
    let ids: Vec<String> = load_pins().unwrap().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, vec!["blender", "freecad"]);
}

#[test]
fn docs_dependencies_names_the_same_pins() {
    // The file holds a few non-UTF-8 bytes, so it is read lossily.
    let docs = String::from_utf8_lossy(include_bytes!("../../docs/DEPENDENCIES.md")).into_owned();
    for p in load_pins().unwrap() {
        let row = docs
            .lines()
            .find(|l| l.starts_with(&format!("| {} |", p.name)))
            .unwrap_or_else(|| panic!("no DEPENDENCIES.md row for {}", p.name));
        assert!(row.contains(&format!("\"{}\"", p.version_text)), "{row}");
        assert!(row.contains(&p.license), "{row}");
        assert!(row.contains("tools.toml"), "{row}");
    }
}

#[test]
fn an_install_folder_is_the_executable_minus_its_relative_path() {
    assert_eq!(
        root_of(
            Path::new(r"C:\Program Files\FreeCAD 1.1\bin\freecadcmd.exe"),
            &pin("freecad")
        ),
        Some(PathBuf::from(r"C:\Program Files\FreeCAD 1.1"))
    );
    assert_eq!(
        root_of(
            Path::new(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"),
            &pin("blender")
        ),
        Some(PathBuf::from(
            r"C:\Program Files\Blender Foundation\Blender 5.2"
        ))
    );
    assert_eq!(root_of(Path::new("x.exe"), &pin("freecad")), None);
}

#[test]
fn a_folder_pattern_with_a_star_matches_its_prefix() {
    assert!(glob_matches("Blender *", "Blender 5.2"));
    assert!(glob_matches("FreeCAD*", "FreeCAD 1.1"));
    assert!(glob_matches("FreeCAD*", "FreeCAD"));
    assert!(!glob_matches("Blender *", "Blender"));
    assert!(!glob_matches("Blender *", "Other 5.2"));
    assert!(glob_matches("exact", "exact"));
    assert!(!glob_matches("exact", "exactly"));
}

#[test]
fn pascal_text_doubles_its_quotes() {
    assert_eq!(pascal_quote("it's"), "'it''s'");
    assert_eq!(pascal_quote(r"C:\a b"), r"'C:\a b'");
}

#[test]
fn each_tool_is_an_optional_component_ticked_by_default() {
    let c = iss_components(&staged());
    assert!(c.contains("[Types]\n"), "{c}");
    assert!(c.contains("Name: \"full\""), "{c}");
    assert!(c.contains("Flags: iscustom"), "{c}");
    assert!(
        c.contains("Name: \"freecad\"; Description: \"FreeCAD 1.1 (STEP import)\"; Types: full\n"),
        "{c}"
    );
    assert!(
        c.contains(
            "Name: \"blender\"; Description: \"Blender 5.2.5 (mesh cleanup)\"; Types: full\n"
        ),
        "{c}"
    );
    assert!(iss_components(&[]).is_empty());
}

#[test]
fn a_bundled_copy_goes_inside_the_version_folder_only_when_none_is_found() {
    let f = iss_files(&staged());
    assert!(
        f.contains(
            "Source: \"C:\\Tools\\freecad\\*\"; DestDir: \"{app}\\tools\\freecad\"; \
             Components: freecad; Check: UseBundled('freecad'); "
        ),
        "{f}"
    );
    assert!(f.contains("recursesubdirs createallsubdirs"), "{f}");
    // Debug symbols and the tool's own uninstaller are not carried.
    assert!(
        f.contains("Excludes: \"*.pdb,Uninstall-FreeCAD.exe,install.log\""),
        "{f}"
    );
    // Its licence is inside the copy; the source offer goes beside it.
    assert!(
        f.contains(
            "Source: \"C:\\w\\target\\package\\notices\\freecad\\*\"; DestDir: \"{app}\\tools\\freecad\""
        ),
        "{f}"
    );
    assert!(
        !f.contains("{commonpf"),
        "nothing is written to Program Files"
    );
    assert!(!f.contains("{pf"), "nothing is written to Program Files");
}

#[test]
fn the_container_may_read_and_run_our_copy_only() {
    let d = iss_run(&staged());
    assert!(
        d.contains(
            "Parameters: \"\"\"{app}\\tools\\freecad\"\" /grant *S-1-15-2-1:(OI)(CI)(RX) /T /Q\"; \
             Components: freecad; Check: UseBundled('freecad'); Flags: runhidden"
        ),
        "{d}"
    );
    assert!(!d.contains("Program Files"), "{d}");
}
#[test]
fn the_installer_code_looks_in_the_order_the_task_says_and_writes_tools_ini() {
    let code = iss_code(&staged());
    let at = |needle: &str| {
        code.find(needle)
            .unwrap_or_else(|| panic!("no `{needle}`:\n{code}"))
    };
    // The configured path first, then the default folder, then other versions.
    assert!(at("ParamValue(ToolEnv(Id))") < at("GetEnv(ToolEnv(Id))"));
    assert!(at("GetEnv(ToolEnv(Id))") < at("ToolFolder(Id)"));
    assert!(at("ToolFolder(Id)") < at("FindFirst("));
    // The pin is checked on the tool itself.
    assert!(code.contains("--version"));
    assert!(code.contains("Pos(ToolVersionText(Id), VersionOf(Exe)) > 0"));
    // The choice is written to the settings the app reads.
    assert!(code.contains("SetIniString(Id, 'path'"));
    assert!(code.contains("SetIniString(Id, 'source'"));
    assert!(code.contains("{app}\\tools.ini"));
    // Pins are injected from tools.toml.
    assert!(code.contains("'ARCHVIZ_FREECADCMD'"));
    assert!(code.contains("'Blender 5.2.5'"));
    assert!(code.contains("'bin\\freecadcmd.exe'"));
    // Nothing is ever deleted or changed in an existing install.
    for forbidden in [
        "DeleteFile(",
        "DelTree(",
        "RenameFile(",
        "SaveStringToFile(",
    ] {
        assert!(!code.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn the_script_without_tools_is_the_old_script() {
    let mut l = layout_with_tools();
    l.tools.clear();
    let s = iss_script(&l);
    assert!(!s.contains("[Components]"));
    assert!(!s.contains("[Code]"));
}

#[test]
fn the_script_with_tools_has_every_section_once() {
    let s = iss_script(&layout_with_tools());
    for section in [
        "[Setup]",
        "[Types]",
        "[Components]",
        "[Files]",
        "[Run]",
        "[Code]",
    ] {
        assert_eq!(
            s.matches(&format!("\n{section}\n")).count() + usize::from(s.starts_with(section)),
            1,
            "{section}"
        );
    }
    assert!(s.contains("[UninstallDelete]\nType: filesandordirs; Name: \"{app}\"\n"));
}

#[test]
fn the_source_offer_names_the_version_the_licence_and_where_the_source_is() {
    let t = source_offer(&pin("blender"));
    assert!(t.contains("Blender 5.2.5"), "{t}");
    assert!(t.contains("GPL-3.0-or-later"), "{t}");
    assert!(t.contains("https://download.blender.org/source/"), "{t}");
    assert!(t.contains("unmodified"), "{t}");
    assert!(t.contains("separate program"), "{t}");
}

#[test]
fn the_three_install_cases_are_each_tried_for_each_tool() {
    let all = scenarios(&load_pins().unwrap());
    assert_eq!(all.len(), 3);
    for id in ["blender", "freecad"] {
        let kinds: Vec<Stub> = all
            .iter()
            .map(|s| s.tools.iter().find(|(t, _)| t == id).unwrap().1)
            .collect();
        assert!(kinds.contains(&Stub::Pinned), "{id}");
        assert!(kinds.contains(&Stub::Other), "{id}");
    }
    let absent = all
        .iter()
        .flat_map(|s: &Scenario| s.tools.iter())
        .filter(|(_, k)| *k == Stub::Absent)
        .count();
    assert!(absent >= 1, "a tool with nothing found is tried");
}

#[test]
fn the_settings_the_installer_wrote_are_checked_against_the_case() {
    let ini = "[freecad]\r\npath=C:\\stub\\f.cmd\r\nsource=found\r\n\
               [blender]\r\npath=C:\\i\\tools\\blender\\blender.exe\r\nsource=bundled\r\n";
    let ok = [
        ("freecad", Stub::Pinned, Some(r"C:\stub\f.cmd")),
        ("blender", Stub::Other, None),
    ];
    assert_eq!(check_settings(ini, &ok, Path::new(r"C:\i")), Ok(()));
    // A pinned tool must not be copied, and a missing one must be.
    let wrong = [
        ("freecad", Stub::Other, None),
        ("blender", Stub::Other, None),
    ];
    let err = check_settings(ini, &wrong, Path::new(r"C:\i")).unwrap_err();
    assert!(err.contains("freecad"), "{err}");
    let no_entry = check_settings("", &ok, Path::new(r"C:\i")).unwrap_err();
    assert!(no_entry.contains("no entry"), "{no_entry}");
}
