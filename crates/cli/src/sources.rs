//! Asset sources (T-574; spec 9.1, 10.3, 10.4): one adapter interface for
//! every place an asset can be searched for, previewed and fetched from,
//! used by the agent's tools and by the app's Online tab alike. Each fetch
//! goes into quarantine; nothing here adds anything to a project. Every name
//! and description from a source is untrusted text.

use std::fmt;
use std::path::Path;

use archviz_core::{Authority, Length, TileSize};
use serde::{Deserialize, Serialize};

use crate::acquire::FetchError;
use crate::{CliError, ErrorCode};

mod ambientcg;
mod downloads;
mod folder;
mod manage;
mod polyhaven;
mod search;
mod sites;
mod unzip;
mod web;

pub use ambientcg::AmbientCg;
pub use downloads::Turn;
pub use folder::OwnFolder;
pub use manage::{DomainRow, Role, SourceRow, Status};
pub use polyhaven::PolyHaven;
pub use search::{PAGE_SIZE, SearchPage, Sources, Unavailable};
pub(crate) use search::{is_built_in, query_of};
pub use sites::{Maker, PaidSite};
pub use web::{CACHE_FOR, Clock, Net, PER_HOST, Reply, Web};

/// The largest page or catalog read, in bytes.
const MAX_CATALOG_BYTES: usize = 8 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 80;
const MAX_DESCRIPTION_CHARS: usize = 160;
/// The grid a Proposed size lies on, 1/16 in.
const GRID_NM: i64 = 1_587_500;
/// The Proposed width of a repeat when a source publishes none: 2 ft.
const PROPOSED_WIDTH_GRID: i64 = 384;

/// What kind of place a source is (the Sources list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Cc0Library,
    PaidLibrary,
    Manufacturer,
    OwnFolder,
}

impl SourceKind {
    pub fn words(self) -> &'static str {
        match self {
            SourceKind::Cc0Library => "CC0 library",
            SourceKind::PaidLibrary => "paid library",
            SourceKind::Manufacturer => "manufacturer",
            SourceKind::OwnFolder => "own folder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Material,
    Model,
}

/// The published size of a hit; None is "the source publishes none".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Published {
    Tile(Option<TileSize>),
    /// Width, depth and height.
    Model(Option<[Length; 3]>),
}

/// One search result. `name` and `description` are the source's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// The adapter's key, which [`Sources::get`] takes.
    pub source: String,
    pub source_label: String,
    pub kind: SourceKind,
    pub media: Media,
    /// What fetch takes; an address for a site's link.
    pub id: String,
    pub name: String,
    pub description: String,
    /// The license the source states for it, if it states one.
    pub license: Option<String>,
    pub size: Published,
    /// The host and address of a small picture.
    pub preview: Option<(String, String)>,
    /// Its page, to open in a browser.
    pub page_url: Option<String>,
    /// Whether [`SourceAdapter::fetch`] can download it.
    pub fetchable: bool,
}

/// One part of a source's results.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// How many there are in all.
    pub total: usize,
    pub hits: Vec<Hit>,
}

/// A downloaded texture set, its maps in the folder given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialDownload {
    pub name: String,
    pub description: String,
    pub source_url: String,
    /// The kinds of the maps downloaded.
    pub maps: Vec<String>,
    pub bytes: usize,
    pub published: Option<TileSize>,
    /// The published size, or else a Proposed one for the user to confirm.
    pub proposed: TileSize,
}

/// A downloaded model, in the folder given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDownload {
    pub name: String,
    pub source_url: String,
    /// The model file's name in the folder.
    pub file: String,
    pub bytes: usize,
    pub published: Option<[Length; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Downloaded {
    Material(MaterialDownload),
    Model(ModelDownload),
    /// A manufacturer's STEP file, held in memory.
    Step {
        url: String,
        bytes: Vec<u8>,
    },
}

/// Why a source gave nothing. No text of the source's is in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    NotApproved(String),
    /// It could not be reached, or answered with an error.
    Offline(FetchError),
    /// Its answer is not what its API promises.
    Malformed(String),
    /// The request itself is wrong.
    Bad(String),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::NotApproved(host) => write!(f, "{host} is not approved"),
            SourceError::Offline(e) => write!(f, "{e}"),
            SourceError::Malformed(why) => f.write_str(why),
            SourceError::Bad(why) => f.write_str(why),
        }
    }
}

impl From<SourceError> for CliError {
    fn from(e: SourceError) -> Self {
        match e {
            SourceError::Offline(e) => e.into(),
            SourceError::NotApproved(_) => CliError::new(ErrorCode::Blocked, e.to_string()),
            SourceError::Malformed(_) => CliError::new(ErrorCode::Io, e.to_string()),
            SourceError::Bad(_) => CliError::new(ErrorCode::BadRequest, e.to_string()),
        }
    }
}

/// One place to search. Every request goes through [`Net`].
pub trait SourceAdapter: Send {
    fn key(&self) -> String;
    fn label(&self) -> String;
    fn kind(&self) -> SourceKind;
    /// Every host it uses, and what for. Each is approved on its own.
    fn hosts(&self) -> Vec<(String, Role)>;
    /// The credit its terms ask for.
    fn credit(&self) -> Option<&'static str> {
        None
    }
    fn media(&self) -> &'static [Media];
    /// `limit` results from `offset`, and how many there are. `query` is
    /// lower case and clean.
    fn search(
        &self,
        net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError>;
    /// Downloads one result into `folder`, which exists and is empty.
    fn fetch(
        &self,
        net: &mut Net<'_>,
        media: Media,
        id: &str,
        folder: &Path,
    ) -> Result<Downloaded, SourceError> {
        let _ = (net, media, id, folder);
        Err(SourceError::Bad(format!(
            "{} has nothing to download here; buy or save it in your browser and import it",
            self.label()
        )))
    }
}

/// A source's text on one line, cut to `limit`.
pub(crate) fn clean(s: Option<&str>, limit: usize) -> String {
    s.unwrap_or_default()
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// A query as the text of a URL query value.
pub(crate) fn encode_query(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A published size ranks as measured (D-11).
fn published_tile(width: Length, height: Length) -> TileSize {
    TileSize {
        width,
        height,
        authority: Authority::MeasuredWithTolerance,
    }
}

/// 2 ft wide, as high as `w` by `h` pixels say, on the 1/16 in grid.
fn proposed_tile(w: i64, h: i64) -> TileSize {
    let (w, h) = if (1..=1_000_000).contains(&w) && (1..=1_000_000).contains(&h) {
        (w, h)
    } else {
        (1, 1)
    };
    let height = ((PROPOSED_WIDTH_GRID * h + w / 2) / w).max(1);
    TileSize {
        width: Length::from_nanometers(PROPOSED_WIDTH_GRID * GRID_NM),
        height: Length::from_nanometers(height.saturating_mul(GRID_NM)),
        authority: Authority::ProposedDefault,
    }
}

/// A JSON number of `unit_nm` nanometer units, to the nearest whole
/// millionth of a meter or coarser. No float: the number's text is read.
fn length_of(v: &serde_json::Value, unit_nm: i64) -> Option<Length> {
    let text = v.as_number()?.to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let up = fraction.bytes().next().is_some_and(|d| d >= b'5');
    let n = whole.parse::<i64>().ok()?.checked_add(i64::from(up))?;
    (1..=1_000_000)
        .contains(&n)
        .then(|| n.checked_mul(unit_nm).map(Length::from_nanometers))?
}

fn is_image(body: &[u8]) -> bool {
    body.starts_with(b"\x89PNG\r\n\x1a\n") || body.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// The words of `query` all appear in one of `texts`.
fn matches(query: &str, texts: &[&str]) -> bool {
    let all = texts.join(" ").to_lowercase();
    query.split(' ').all(|word| all.contains(word))
}

fn write(folder: &Path, name: &str, body: &[u8]) -> Result<(), SourceError> {
    std::fs::write(folder.join(name), body)
        .map_err(|e| SourceError::Bad(format!("the download could not be kept: {e}")))
}
