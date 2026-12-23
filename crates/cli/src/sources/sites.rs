//! Sites with no API (T-504, T-514, T-574): a paid library is only linked (its
//! search page's links on its own domain); a manufacturer's search page also
//! gives the STEP files it links, which are fetched.

use std::path::Path;

use super::{
    Downloaded, Found, Hit, Media, Net, Published, Role, SourceAdapter, SourceError, SourceKind,
    encode_query,
};
use crate::acquire::{
    FetchError, MAX_CANDIDATE_URL, MAX_DOWNLOAD_BYTES, MAX_PAGE_BYTES, PAGE_EXTENSIONS, extension,
    hrefs, is_step, is_text, looks_like_step, read_page, resolve, target,
};

/// Links one paid page gives.
const MAX_PAID: usize = 20;

pub struct PaidSite {
    pub domain: String,
}

pub struct Maker {
    pub domain: String,
}

/// The site's search page for `query`, and its address.
fn page(net: &mut Net<'_>, domain: &str, query: &str) -> Result<(String, String), SourceError> {
    let url = format!("https://{domain}/search?q={}", encode_query(query));
    let reply = net.get(&[domain], &url, MAX_PAGE_BYTES, true)?;
    if !is_text(&reply.content_type) {
        return Err(SourceError::Malformed("the page is not text".to_string()));
    }
    Ok((String::from_utf8_lossy(&reply.body).into_owned(), url))
}

/// The last part of an address's path, as a name.
fn name_of(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let last = path.trim_end_matches('/').rsplit('/').next();
    last.unwrap_or_default().to_string()
}

fn linked(source: &dyn SourceAdapter, media: Media, url: String, fetchable: bool) -> Hit {
    Hit {
        source: source.key(),
        source_label: source.label(),
        kind: source.kind(),
        media,
        name: name_of(&url),
        description: String::new(),
        license: None,
        size: match media {
            Media::Material => Published::Tile(None),
            Media::Model => Published::Model(None),
        },
        preview: None,
        page_url: Some(url.clone()),
        id: url,
        fetchable,
    }
}

fn part(found: Vec<Hit>, offset: usize, limit: usize) -> Found {
    Found {
        total: found.len(),
        hits: found.into_iter().skip(offset).take(limit).collect(),
    }
}

impl SourceAdapter for PaidSite {
    fn key(&self) -> String {
        format!("site:{}", self.domain)
    }

    fn label(&self) -> String {
        self.domain.clone()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::PaidLibrary
    }

    fn hosts(&self) -> Vec<(String, Role)> {
        vec![(self.domain.clone(), Role::Search)]
    }

    fn media(&self) -> &'static [Media] {
        &[Media::Material]
    }

    /// Links on the search page whose address holds a word of the query.
    fn search(
        &self,
        net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError> {
        if media != Media::Material {
            return Ok(Found::default());
        }
        let domain = self.domain.as_str();
        let (html, from) = page(net, domain, query)?;
        let mut links: Vec<String> = Vec::new();
        for href in hrefs(&html) {
            let Ok(url) = target(&resolve(&from, &href), domain) else {
                continue;
            };
            let page_like = extension(&url).is_none_or(|e| PAGE_EXTENSIONS.contains(&e.as_str()));
            let path = url
                .get("https://".len() + domain.len()..)
                .unwrap_or_default()
                .split('?')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if page_like
                && url.len() <= MAX_CANDIDATE_URL
                && query.split(' ').any(|w| path.contains(w))
                && !links.contains(&url)
            {
                links.push(url);
            }
            if links.len() == MAX_PAID {
                break;
            }
        }
        let hits = links
            .into_iter()
            .map(|url| linked(self, media, url, false))
            .collect();
        Ok(part(hits, offset, limit))
    }
}

impl SourceAdapter for Maker {
    fn key(&self) -> String {
        format!("site:{}", self.domain)
    }

    fn label(&self) -> String {
        self.domain.clone()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Manufacturer
    }

    fn hosts(&self) -> Vec<(String, Role)> {
        vec![(self.domain.clone(), Role::Search)]
    }

    fn media(&self) -> &'static [Media] {
        &[Media::Model]
    }

    fn search(
        &self,
        net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError> {
        if media != Media::Model {
            return Ok(Found::default());
        }
        let (html, from) = page(net, &self.domain, query)?;
        let hits = read_page(&html, &from, &self.domain)
            .candidates
            .into_iter()
            .map(|url| linked(self, media, url, true))
            .collect();
        Ok(part(hits, offset, limit))
    }

    fn fetch(
        &self,
        net: &mut Net<'_>,
        _media: Media,
        id: &str,
        _folder: &Path,
    ) -> Result<Downloaded, SourceError> {
        let url = target(id, &self.domain).map_err(SourceError::Offline)?;
        if !extension(&url).is_some_and(|e| is_step(&e)) {
            return Err(SourceError::Bad(
                "only .step and .stp files are fetched".to_string(),
            ));
        }
        let reply = net.get(&[&self.domain], &url, MAX_DOWNLOAD_BYTES, false)?;
        let wrong = |why: &str| SourceError::Offline(FetchError::WrongType(why.to_string()));
        if reply
            .content_type
            .trim()
            .to_ascii_lowercase()
            .starts_with("text/html")
        {
            return Err(wrong("the reply is a web page, not a model"));
        }
        if !looks_like_step(&reply.body) {
            return Err(wrong("the file is not a STEP file"));
        }
        Ok(Downloaded::Step {
            url,
            bytes: reply.body.to_vec(),
        })
    }
}
