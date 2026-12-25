//! What has been checked of the project library's files (T-665), and a
//! package built with it: a library file checked before is not read again.

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::ContentHash;

/// The library files already checked, by content hash. A hash names one
/// file's bytes, so what was found once stays true.
#[derive(Debug, Default)]
pub struct Checked {
    pub(super) pngs: BTreeSet<String>,
    pub(super) profiles: BTreeSet<String>,
    pub(super) models: BTreeMap<String, ModelFacts>,
}

impl Checked {
    /// Drops what is known of one file, so the next build reads it.
    pub fn forget(&mut self, hash: &ContentHash) {
        self.pngs.remove(hash.as_str());
        self.profiles.remove(hash.as_str());
        self.models.remove(hash.as_str());
    }
}

/// What a build needs of a checked model file besides its bytes.
#[derive(Debug, Clone)]
pub(super) struct ModelFacts {
    pub extents: [f64; 3],
    pub textures: Vec<String>,
}

/// Files of a package by path. None is a library file that was checked
/// before and so was not read: its path names its content hash.
pub type PackageFiles = BTreeMap<String, Option<Vec<u8>>>;

/// Adds `from` to `into`, keeping bytes either of them has.
pub(super) fn merge(into: &mut PackageFiles, from: PackageFiles) {
    for (path, bytes) in from {
        add(into, path, bytes);
    }
}

pub(super) fn add(into: &mut PackageFiles, path: String, bytes: Option<Vec<u8>>) {
    let entry = into.entry(path).or_default();
    if bytes.is_some() {
        *entry = bytes;
    }
}
