//! The browser's search box, filters and sort. Pure.

use std::cmp::Reverse;

use archviz_core::{Authority, Fidelity, LicenseClass};

use super::items::{Item, Packaging, Section, Size};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Name,
    Recent,
    Size,
}

/// What the search box and the filters ask for; None and blank ask nothing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Query {
    pub(crate) search: String,
    pub(crate) fidelity: Option<Fidelity>,
    /// `Some(None)` is "no license": a material with no asset.
    pub(crate) class: Option<Option<LicenseClass>>,
    pub(crate) packaging: Option<Packaging>,
    /// True: the tile size is known. False: Proposed or not set.
    pub(crate) tile_known: Option<bool>,
    pub(crate) used: Option<bool>,
    /// `Some("")` is Uncategorized.
    pub(crate) category: Option<String>,
    pub(crate) sort: Sort,
}

fn tile_known(item: &Item) -> bool {
    matches!(&item.size, Some(Size::Tile(t)) if t.authority != Authority::ProposedDefault)
}

impl Query {
    fn matches(&self, item: &Item) -> bool {
        let needle = self.search.trim().to_lowercase();
        let material = item.section != Section::Models;
        (needle.is_empty()
            || item.name.to_lowercase().contains(&needle)
            || item
                .category
                .as_ref()
                .is_some_and(|c| c.to_lowercase().contains(&needle)))
            && self.fidelity.is_none_or(|f| f == item.fidelity)
            && self.class.is_none_or(|c| c == item.class)
            && self.packaging.is_none_or(|p| p == item.packaging)
            && self.used.is_none_or(|u| u == item.used())
            // A model has no tile and no category, so neither narrows it.
            && (!material || self.tile_known.is_none_or(|k| k == tile_known(item)))
            && (!material
                || self
                    .category
                    .as_deref()
                    .is_none_or(|c| c == item.category.as_deref().unwrap_or_default()))
    }

    /// The items of `section` the query keeps, in its order: by name,
    /// latest used first, or largest first; ties by name.
    pub(crate) fn apply<'a>(&self, items: &'a [Item], section: Section) -> Vec<&'a Item> {
        let mut out: Vec<&Item> = items
            .iter()
            .filter(|i| i.section == section && self.matches(i))
            .collect();
        let by_name = |i: &Item| (i.name.to_lowercase(), i.key.clone());
        match self.sort {
            Sort::Name => out.sort_by_cached_key(|i| by_name(i)),
            Sort::Recent => out.sort_by_cached_key(|i| (Reverse(i.recent), by_name(i))),
            Sort::Size => out
                .sort_by_cached_key(|i| (Reverse(i.size.as_ref().map(Size::measure)), by_name(i))),
        }
        out
    }
}
