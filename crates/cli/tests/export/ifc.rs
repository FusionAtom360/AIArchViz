//! T-655: IFC export (spec 11.2; DEC-49).

use super::*;
use archviz_export::{sha256_hex, write_ifc};

/// The L-room fixture, replayed with its lines in the order `order` gives.
fn l_room(tag: &str, order: impl Fn(&mut [&str])) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/l-room/commands.txt");
    let script = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
    let mut lines: Vec<&str> = script.lines().collect();
    order(&mut lines);
    let dir = temp(tag).join("project");
    for line in lines {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        let (out, status) = archviz(sub, &dir, request);
        assert_eq!(status, 0, "{out}");
    }
    dir
}

/// Reverses each run of neighboring lines that hold the same command.
fn reversed_runs(lines: &mut [&str]) {
    let mut runs = 0;
    for kind in ["datum", "node", "opening"] {
        let command = format!("\"kind\":\"create_{kind}\"");
        let Some(start) = lines.iter().position(|l| l.contains(&command)) else {
            panic!("the script has no create_{kind}");
        };
        let count = lines[start..]
            .iter()
            .take_while(|l| l.contains(&command))
            .count();
        lines[start..start + count].reverse();
        runs += usize::from(count > 1);
    }
    let command = "\"kind\":\"add_constraint\"";
    let start = lines.iter().position(|l| l.contains(command));
    let start = start.unwrap_or_else(|| panic!("the script has no constraint"));
    let count = lines[start..]
        .iter()
        .take_while(|l| l.contains(command))
        .count();
    lines[start..start + count].reverse();
    assert!(runs == 3 && count > 1, "nothing was reordered");
}

#[test]
fn ifc_is_the_bytes_of_its_writer_every_time() {
    let dir = l_room("ifc-bytes", |_| {});
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let doc = document(&dir);
    let expected = write_ifc(&doc).unwrap_or_else(|e| panic!("{e}"));
    let count = proposed_items(&doc).map(|p| p.len()).unwrap_or(0);
    for name in ["l-room.ifc", "again.ifc"] {
        let (r, status) = archviz("export", &dir, &request("ifc", &out.join(name)));
        assert_eq!(status, 0, "{r}");
        let bytes = std::fs::read(out.join(name)).unwrap_or_default();
        assert_eq!(bytes, expected.as_bytes());
        assert_eq!(r["result"]["format"], "ifc");
        assert_eq!(r["result"]["files"][0]["path"], name);
        assert_eq!(r["result"]["files"][0]["sha256"], sha256_hex(&bytes));
        assert_eq!(r["result"]["proposed_items"], count);
        assert_eq!(r["result"]["provisional"], count > 0);
        assert_eq!(r["result"]["notice"].is_string(), count > 0);
    }
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn commands_in_another_order_give_the_same_ifc_bytes() {
    let mut files = Vec::new();
    for (tag, reorder) in [("ifc-order", false), ("ifc-reordered", true)] {
        let dir = l_room(tag, |lines| {
            if reorder {
                reversed_runs(lines);
            }
        });
        let out = dir.with_file_name("l-room.ifc");
        let (r, status) = archviz("export", &dir, &request("ifc", &out));
        assert_eq!(status, 0, "{r}");
        files.push(std::fs::read(&out).unwrap_or_default());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
    }
    assert!(!files[0].is_empty());
    assert_eq!(files[0], files[1]);
}
