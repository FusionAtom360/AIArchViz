//! T-519: which FreeCAD and Blender the converters use, from the pins, the
//! installer's `tools.ini` and the environment (Q-148).

use std::path::Path;

use crate::convert::ToolConfig;
use crate::tool_paths::{status_lines, tool_settings_path};

const PF: &str = r"C:\Program Files";

fn no_env(_: &str) -> Option<String> {
    None
}

const BUNDLED: &str = "[freecad]\r\npath=C:\\Users\\u\\ArchViz\\0.4.0\\tools\\freecad\\bin\\freecadcmd.exe\r\nsource=bundled\r\n\
                       [blender]\r\npath=C:\\Program Files\\Blender Foundation\\Blender 5.2\\blender.exe\r\nsource=found\r\n";

#[test]
fn with_no_settings_and_no_environment_the_default_folders_are_used() {
    let c = ToolConfig::discover_with(&no_env, "", PF);
    assert_eq!(
        c.freecadcmd,
        Path::new(r"C:\Program Files\FreeCAD 1.1\bin\freecadcmd.exe")
    );
    assert_eq!(
        c.blender,
        Path::new(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
    );
}

#[test]
fn the_versions_are_the_pins_in_tools_toml() {
    let c = ToolConfig::discover_with(&no_env, "", PF);
    assert_eq!(c.freecad_version, "FreeCAD 1.1");
    assert_eq!(c.blender_version, "Blender 5.2.5");
}

#[test]
fn the_installers_choice_beats_the_default() {
    let c = ToolConfig::discover_with(&no_env, BUNDLED, PF);
    assert_eq!(
        c.freecadcmd,
        Path::new(r"C:\Users\u\ArchViz\0.4.0\tools\freecad\bin\freecadcmd.exe")
    );
}

#[test]
fn the_environment_beats_the_installers_choice() {
    let env = |name: &str| (name == "ARCHVIZ_BLENDER").then(|| r"D:\mine\blender.exe".to_string());
    let c = ToolConfig::discover_with(&env, BUNDLED, PF);
    assert_eq!(c.blender, Path::new(r"D:\mine\blender.exe"));
    assert_eq!(
        c.freecadcmd,
        Path::new(r"C:\Users\u\ArchViz\0.4.0\tools\freecad\bin\freecadcmd.exe"),
        "the other tool keeps the installer's choice"
    );
}

#[test]
fn the_status_lines_say_which_copy_each_converter_uses() {
    let exists = |_: &Path| true;
    let lines = status_lines(&no_env, BUNDLED, PF, &exists);
    assert_eq!(
        lines,
        vec![
            r"Blender 5.2.5: C:\Program Files\Blender Foundation\Blender 5.2\blender.exe (an existing install the installer found)".to_string(),
            r"FreeCAD 1.1: C:\Users\u\ArchViz\0.4.0\tools\freecad\bin\freecadcmd.exe (the copy ArchViz installed)".to_string(),
        ]
    );
    let none = |_: &Path| false;
    let lines = status_lines(&no_env, "", PF, &none);
    assert!(lines.iter().all(|l| l.contains("not found")), "{lines:?}");
}

#[test]
fn the_settings_file_sits_beside_the_app_folder() {
    assert_eq!(
        tool_settings_path(Path::new(r"C:\x\0.4.0\app\archviz-app.exe")),
        Some(Path::new(r"C:\x\0.4.0\tools.ini").to_path_buf())
    );
    assert_eq!(tool_settings_path(Path::new("a.exe")), None);
}
