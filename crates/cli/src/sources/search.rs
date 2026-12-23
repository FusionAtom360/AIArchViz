//! One search over every source (T-574): CC0 libraries first, then the
//! user's folders, manufacturers and paid sites, 20 results to a page. A
//! source that cannot be reached or answers wrongly is named as unavailable;
//! the others still answer. Identical files are merged only when they enter
//! the library, by content hash (owner, T-574).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use super::polyhaven::SITE;
use super::{
    AmbientCg, Hit, Maker, Media, Net, OwnFolder, PaidSite, PolyHaven, SourceAdapter, SourceError,
    SourceKind, clean,
};
use crate::gate::Approvals;

/// Results to a page.
pub const PAGE_SIZE: usize = 20;
const MAX_QUERY_CHARS: usize = 100;

/// A source that gave nothing, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unavailable {
    pub source: String,
    pub why: String,
}

#[derive(Debug, Clone, Default)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    /// How many there are in all the sources that answered.
    pub total: usize,
    pub unavailable: Vec<Unavailable>,
    /// Sources added but not approved, which were not asked.
    pub not_approved: Vec<String>,
    /// The credits the sources' terms ask for.
    pub credits: Vec<&'static str>,
    /// The age of the oldest cached answer used.
    pub age: Duration,
}

/// The sources a project has.
pub struct Sources {
    all: Vec<Box<dyn SourceAdapter>>,
}

/// The adapters built in, whether or not they are turned on.
pub(super) fn built_in() -> Vec<Box<dyn SourceAdapter>> {
    vec![Box::new(PolyHaven), Box::new(AmbientCg)]
}

/// Whether `domain` belongs to a built-in source, so it is no other site.
pub(crate) fn is_built_in(domain: &str) -> bool {
    domain.eq_ignore_ascii_case(SITE)
        || built_in()
            .iter()
            .flat_map(|a| a.hosts())
            .any(|(h, _)| h.eq_ignore_ascii_case(domain))
}

impl Sources {
    /// The built-in libraries, the user's folders, and every other domain on
    /// the allowlist as the kind the user gave it (a manufacturer's if none).
    pub fn new(
        approvals: &Approvals,
        sites: &BTreeMap<String, SourceKind>,
        folders: &BTreeSet<String>,
    ) -> Sources {
        let mut all = built_in();
        for folder in folders {
            all.push(Box::new(OwnFolder {
                path: PathBuf::from(folder),
            }));
        }
        let others: Vec<&str> = approvals
            .allowed_domains()
            .into_iter()
            .filter(|d| !is_built_in(d))
            .collect();
        let paid = |d: &str| sites.get(d) == Some(&SourceKind::PaidLibrary);
        for &domain in others.iter().filter(|d| !paid(d)) {
            all.push(Box::new(Maker {
                domain: domain.to_string(),
            }));
        }
        for &domain in others.iter().filter(|d| paid(d)) {
            all.push(Box::new(PaidSite {
                domain: domain.to_string(),
            }));
        }
        Sources { all }
    }

    pub fn all(&self) -> impl Iterator<Item = &dyn SourceAdapter> {
        self.all.iter().map(AsRef::as_ref)
    }

    pub fn get(&self, key: &str) -> Option<&dyn SourceAdapter> {
        self.all().find(|a| a.key() == key)
    }

    /// Page `page` (from 0) of `query` over the sources that are turned on.
    pub fn search(
        &self,
        net: &mut Net<'_>,
        approvals: &Approvals,
        media: Media,
        query: &str,
        page: usize,
    ) -> Result<SearchPage, SourceError> {
        let query = query_of(query)?;
        let start = page.saturating_mul(PAGE_SIZE);
        let mut out = SearchPage::default();
        for adapter in self.all().filter(|a| a.media().contains(&media)) {
            let search_host = adapter.hosts().into_iter().next().map(|(h, _)| h);
            if let Some(host) = &search_host {
                let on = adapter
                    .hosts()
                    .iter()
                    .any(|(h, _)| approvals.allowed_domains().contains(&h.as_str()));
                if !on {
                    continue;
                }
                if net.check(&[host]).is_err() {
                    out.not_approved.push(adapter.label());
                    continue;
                }
            }
            let offset = start.saturating_sub(out.total);
            let room = PAGE_SIZE - out.hits.len();
            match adapter.search(net, media, &query, offset, room) {
                Ok(found) => {
                    out.total = out.total.saturating_add(found.total);
                    if !found.hits.is_empty() {
                        out.credits.extend(adapter.credit());
                    }
                    out.hits.extend(found.hits.into_iter().take(room));
                }
                Err(e) => out.unavailable.push(Unavailable {
                    source: adapter.label(),
                    why: e.to_string(),
                }),
            }
        }
        out.age = net.oldest;
        Ok(out)
    }
}

/// The query as sources take it: lower case, single spaces.
pub(crate) fn query_of(query: &str) -> Result<String, SourceError> {
    let cleaned = clean(Some(query), MAX_QUERY_CHARS).to_lowercase();
    if cleaned.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
        return Err(SourceError::Bad(format!(
            "give a query of 1 to {MAX_QUERY_CHARS} characters"
        )));
    }
    Ok(cleaned)
}
