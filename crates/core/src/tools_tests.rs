//! T-519: the pinned external tools, their installer settings and which copy
//! the app uses (Q-148).

use proptest::prelude::*;

use crate::tools::{
    ToolPin, ToolSetting, ToolSource, ToolsError, choose_tool, default_tool_path, describe_tool,
    parse_pins, parse_tool_settings,
};

/// The repository's own pin file.
const PINS: &str = include_str!("../../../tools.toml");

const PF: &str = r"C:\Program Files";

fn pins() -> Vec<ToolPin> {
    parse_pins(PINS).unwrap()
}

fn pin(id: &str) -> ToolPin {
    pins().into_iter().find(|p| p.id == id).unwrap()
}

#[test]
fn the_pin_file_names_both_tools_in_id_order() {
    let ids: Vec<String> = pins().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, vec!["blender", "freecad"]);
    let blender = pin("blender");
    assert_eq!(blender.version, "5.2.5");
    assert_eq!(blender.version_text, "Blender 5.2.5");
    assert_eq!(blender.env, "ARCHVIZ_BLENDER");
    let freecad = pin("freecad");
    assert_eq!(freecad.version_text, "FreeCAD 1.1");
    assert_eq!(freecad.env, "ARCHVIZ_FREECADCMD");
    assert_eq!(freecad.exe, r"bin\freecadcmd.exe");
}

#[test]
fn the_default_path_is_program_files_parent_folder_and_exe() {
    assert_eq!(
        default_tool_path(&pin("freecad"), PF),
        r"C:\Program Files\FreeCAD 1.1\bin\freecadcmd.exe"
    );
    assert_eq!(
        default_tool_path(&pin("blender"), PF),
        r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
    );
}

#[test]
fn a_bad_pin_file_is_an_error_not_a_panic() {
    assert_eq!(
        parse_pins("name = \"x\"\n"),
        Err(ToolsError::OutsideTable { line: 1 })
    );
    assert_eq!(
        parse_pins("[a]\nname x\n"),
        Err(ToolsError::Malformed { line: 2 })
    );
    assert_eq!(
        parse_pins("[a]\nname = x\n"),
        Err(ToolsError::Malformed { line: 2 })
    );
    let err = parse_pins("[a]\nname = \"A\"\n").unwrap_err();
    assert!(matches!(err, ToolsError::Missing { ref tool, .. } if tool == "a"));
    assert!(err.to_string().contains("a"));
}

#[test]
fn comments_blank_lines_and_escaped_backslashes_are_read() {
    let text = PINS.replace("[freecad]", "# a comment\n\n[freecad]  # trailing");
    let got = parse_pins(&text).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[1].exe, r"bin\freecadcmd.exe");
}

#[test]
fn the_installer_settings_are_read_with_windows_line_ends() {
    let text = "[freecad]\r\npath=C:\\Tools\\FreeCAD\\bin\\freecadcmd.exe\r\nsource=found\r\n\
                [blender]\r\npath=D:\\b\\blender.exe\r\nsource=bundled\r\n\
                [other]\r\npath=x\r\nsource=found\r\n[badsource]\r\npath=y\r\nsource=what\r\n";
    let got = parse_tool_settings(text);
    assert_eq!(
        got.get("freecad"),
        Some(&ToolSetting {
            path: r"C:\Tools\FreeCAD\bin\freecadcmd.exe".to_string(),
            source: ToolSource::Found
        })
    );
    assert_eq!(
        got.get("blender").map(|s| s.source),
        Some(ToolSource::Bundled)
    );
    // An unknown source is not trusted: the entry is dropped.
    assert!(!got.contains_key("badsource"));
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        ["blender", "freecad", "other"]
    );
}

#[test]
fn the_environment_wins_then_the_installer_then_the_default() {
    let p = pin("blender");
    let setting = ToolSetting {
        path: r"C:\Users\u\ArchViz\tools\blender\blender.exe".to_string(),
        source: ToolSource::Bundled,
    };
    let c = choose_tool(&p, PF, Some(r"D:\mine\blender.exe"), Some(&setting));
    assert_eq!(c.path, r"D:\mine\blender.exe");
    assert_eq!(c.source, ToolSource::Environment);
    let c = choose_tool(&p, PF, None, Some(&setting));
    assert_eq!(c.path, setting.path);
    assert_eq!(c.source, ToolSource::Bundled);
    // An empty variable is not a choice.
    let c = choose_tool(&p, PF, Some("  "), None);
    assert_eq!(c.source, ToolSource::Default);
    assert_eq!(c.path, default_tool_path(&p, PF));
}

#[test]
fn each_choice_says_which_copy_is_used() {
    let p = pin("freecad");
    let line = |source, exists| {
        describe_tool(
            &p,
            &crate::tools::ToolChoice {
                path: r"C:\x\freecadcmd.exe".to_string(),
                source,
            },
            exists,
        )
    };
    assert_eq!(
        line(ToolSource::Bundled, true),
        r"FreeCAD 1.1: C:\x\freecadcmd.exe (the copy ArchViz installed)"
    );
    assert_eq!(
        line(ToolSource::Found, true),
        r"FreeCAD 1.1: C:\x\freecadcmd.exe (an existing install the installer found)"
    );
    assert_eq!(
        line(ToolSource::Default, true),
        r"FreeCAD 1.1: C:\x\freecadcmd.exe (the default install folder)"
    );
    let env = line(ToolSource::Environment, true);
    assert!(env.contains("ARCHVIZ_FREECADCMD"), "{env}");
    assert!(
        env.contains("refuses it unless it is FreeCAD 1.1"),
        "a configured path of another version is warned about: {env}"
    );
    let missing = line(ToolSource::Default, false);
    assert!(missing.contains("not found"), "{missing}");
}

proptest! {
    /// Whatever the text, parsing returns and never panics.
    #[test]
    fn parsing_arbitrary_text_never_panics(text in "\\PC{0,300}") {
        let _ = parse_pins(&text);
        let _ = parse_tool_settings(&text);
    }

    /// The same settings text always gives the same entries, in id order.
    #[test]
    fn settings_come_back_sorted_and_stable(a in "[a-z]{1,6}", b in "[a-z]{1,6}") {
        let text = format!("[{b}]\npath=p\nsource=found\n[{a}]\npath=q\nsource=bundled\n");
        let first = parse_tool_settings(&text);
        let again = parse_tool_settings(&text);
        prop_assert_eq!(&first, &again);
        let keys: Vec<&String> = first.keys().collect();
        let mut sorted = keys.clone();
        sorted.sort();
        prop_assert_eq!(keys, sorted);
    }
}
