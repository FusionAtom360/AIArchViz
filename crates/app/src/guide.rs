//! T-508: the user guide's pictures. One test checks the guide against the
//! files; the other, run by hand, draws the pictures off screen from the
//! sample shop into `target/screenshots-T-508`, to be copied to
//! `docs/user-guide`:
//!
//! ```text
//! cargo test -p archviz-app guide_pictures -- --ignored
//! ```

use std::collections::BTreeSet;
use std::path::PathBuf;

/// The largest a picture of the guide may be.
const LARGEST: u64 = 200_000;

fn docs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs")
}

#[test]
fn the_guides_pictures_are_there_small_and_all_used() {
    let text = std::fs::read_to_string(docs().join("USER-GUIDE.md"))
        .unwrap_or_else(|e| panic!("USER-GUIDE.md: {e}"));
    let named: BTreeSet<String> = text
        .split("](user-guide/")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .map(str::to_string)
        .collect();
    assert!(named.len() >= 8, "{named:?}");
    let mut there = BTreeSet::new();
    let folder = docs().join("user-guide");
    for entry in std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{e}")) {
        let entry = entry.unwrap_or_else(|e| panic!("{e}"));
        let name = entry.file_name().to_string_lossy().into_owned();
        let size = entry.metadata().map_or(u64::MAX, |m| m.len());
        assert!(size <= LARGEST, "{name} is {size} bytes");
        there.insert(name);
    }
    assert_eq!(named, there);
}

mod pictures;
