//! T-618: an item's own name in the exports.

use super::*;

/// An item's own name is its element's name in scene.json and its object
/// type in IFC; an item without one exports as before.
#[test]
fn an_items_own_name_is_what_the_exports_call_it() {
    let plain = doc();
    let (named, other) = (uid(14, 0), uid(14, 1));
    let mut doc = plain.clone();
    if let Some(o) = doc.occurrences.get_mut(&named) {
        o.name = Some("Old Reliable".into());
    }
    let before = scene_json(&package(&plain));
    let after = scene_json(&package(&doc));
    assert_eq!(element(&before, named)["name"], "EQ-001");
    assert_eq!(element(&after, named)["name"], "Old Reliable");
    assert_eq!(element(&after, named)["label"], "EQ-001");
    assert_eq!(element(&after, other), element(&before, other));

    let ifc = |d: &Document| crate::write_ifc(d).unwrap_or_else(|e| panic!("{e}"));
    let proxy = |text: &str, label: &str| {
        text.lines()
            .find(|l| l.contains("=IFCBUILDINGELEMENTPROXY(") && l.contains(label))
            .map(str::to_string)
            .unwrap_or_else(|| panic!("no proxy {label}"))
    };
    let (was, is) = (ifc(&plain), ifc(&doc));
    assert!(proxy(&was, "'EQ-001'").contains("'EQ-001',$,'Mill',"));
    assert!(proxy(&is, "'EQ-001'").contains("'EQ-001',$,'Old Reliable',"));
    assert_eq!(proxy(&is, "'EQ-002'"), proxy(&was, "'EQ-002'"));
}
