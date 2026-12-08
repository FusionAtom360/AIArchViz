//! The numeric report of a change (T-289, spec 5.3, 8.4, 13.1): which
//! lengths of one entity differ between two documents, before and after and
//! by how much, in exact nanometers. The app shows them in feet-inches.

use crate::document::Document;
use crate::length::{Length, LengthError};
use crate::proposal::{
    COLLECTIONS, DiffEntry, ProposeError, diff_documents, document_schema, entity_schema,
    map_lengths,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// One Length of an entity that differs between two documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LengthChange {
    /// Index of the entry's `changed_paths` this length is at.
    pub path_index: usize,
    pub before: Length,
    pub after: Length,
    /// `after - before`, exact.
    pub difference: Length,
}

/// Why a report could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    Diff(ProposeError),
    Length(LengthError),
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReportError::Diff(e) => write!(f, "{e}"),
            ReportError::Length(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReportError {}

/// Every entity that differs between `base` and `after`, ordered by
/// collection then id (the diff of a proposal, Q-36).
pub fn diff(base: &Document, after: &Document) -> Result<Vec<DiffEntry>, ReportError> {
    diff_documents(base, after).map_err(ReportError::Diff)
}

/// The Lengths of `entry` that changed, in the order of its changed paths.
/// An added or removed entity has none.
pub fn length_changes(entry: &DiffEntry) -> Result<Vec<LengthChange>, ReportError> {
    let (Some(before), Some(after)) = (&entry.before, &entry.after) else {
        return Ok(Vec::new());
    };
    let root = document_schema().map_err(ReportError::Diff)?;
    let schema = if COLLECTIONS.contains(&entry.collection.as_str()) {
        entity_schema(&root, &entry.collection)
    } else {
        root.get("properties")
            .and_then(|p| p.get(&entry.collection))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let lengths = |value: &Value| {
        let mut found = BTreeMap::new();
        map_lengths(value, &schema, &root, "", &mut |at, nm| {
            found.insert(at.to_string(), nm);
            Value::Null
        });
        found
    };
    let (old, new) = (lengths(before), lengths(after));
    let mut out = Vec::new();
    for (path_index, path) in entry.changed_paths.iter().enumerate() {
        if let (Some(&b), Some(&a)) = (old.get(path), new.get(path)) {
            let (before, after) = (Length::from_nanometers(b), Length::from_nanometers(a));
            out.push(LengthChange {
                path_index,
                before,
                after,
                difference: after.checked_sub(before).map_err(ReportError::Length)?,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::tests::with_wall;
    use crate::proposal::Change;
    use proptest::prelude::*;

    fn moved(x: i64, y: i64) -> Result<(Vec<DiffEntry>, Document), ReportError> {
        let (doc, _, a) = with_wall();
        let mut after = doc.clone();
        let node = after.nodes.get_mut(&a).unwrap_or_else(|| panic!("node"));
        node.x = Length::from_nanometers(x);
        node.y = Length::from_nanometers(y);
        Ok((diff(&doc, &after)?, doc))
    }

    fn nm(v: i64) -> Length {
        Length::from_nanometers(v)
    }

    #[test]
    fn a_moved_node_reports_each_changed_length_with_its_difference() -> Result<(), ReportError> {
        let (entries, doc) = moved(304_800_000, 0)?;
        let entry = entries
            .iter()
            .find(|d| d.collection == "nodes")
            .unwrap_or_else(|| panic!("a nodes entry: {entries:?}"));
        assert_eq!(entry.change, Change::Changed);
        let changes = length_changes(entry)?;
        let [c] = changes.as_slice() else {
            panic!("one length changed: {changes:?}");
        };
        assert_eq!(entry.changed_paths[c.path_index], "/x");
        let before = doc.nodes.values().find(|n| n.x != nm(304_800_000));
        assert_eq!(Some(c.before), before.map(|n| n.x));
        assert_eq!(c.after, nm(304_800_000));
        assert_eq!(
            c.difference.nanometers(),
            304_800_000 - c.before.nanometers()
        );
        Ok(())
    }

    #[test]
    fn a_shorter_length_has_a_negative_difference() -> Result<(), ReportError> {
        let (entries, _) = moved(-304_800_000, 0)?;
        let entry = entries
            .iter()
            .find(|d| d.collection == "nodes")
            .unwrap_or_else(|| panic!("a nodes entry"));
        let changes = length_changes(entry)?;
        assert!(changes.iter().any(|c| c.difference.nanometers() < 0));
        Ok(())
    }

    #[test]
    fn an_added_entity_and_an_unchanged_document_have_no_length_changes() -> Result<(), ReportError>
    {
        let (doc, _, _) = with_wall();
        assert_eq!(diff(&doc, &doc)?, Vec::new());
        let empty = crate::command::tests::genesis();
        for entry in diff(&empty, &doc)? {
            assert_eq!(entry.change, Change::Added);
            assert_eq!(length_changes(&entry)?, Vec::new());
        }
        Ok(())
    }

    proptest! {
        #[test]
        fn the_difference_is_after_minus_before(x in -1_000_000_000_000i64..1_000_000_000_000, y in -1_000_000_000_000i64..1_000_000_000_000) {
            let (doc, _, a) = with_wall();
            let old = doc.nodes.get(&a).map(|n| (n.x.nanometers(), n.y.nanometers()));
            let (entries, _) = moved(x, y).unwrap_or_else(|e| panic!("{e}"));
            let (ox, oy) = old.unwrap_or_default();
            let mut expected = Vec::new();
            if x != ox { expected.push(x - ox); }
            if y != oy { expected.push(y - oy); }
            let got: Vec<i64> = entries
                .iter()
                .filter(|d| d.collection == "nodes")
                .flat_map(|d| length_changes(d).unwrap_or_default())
                .map(|c| c.difference.nanometers())
                .collect();
            prop_assert_eq!(got, expected);
        }
    }
}
