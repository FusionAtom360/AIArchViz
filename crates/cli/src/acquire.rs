//! Asset acquisition (T-504; spec 9.1, 9.6, 10.3, 10.4; Q-134).
//!
//! Three tools, all of which only ask:
//! - `search_assets` reads one page on an allowed, user-approved domain and
//!   returns cited candidates (links to STEP files on that domain and the
//!   dimensions the page prints, quoted). Every string from the page is marked
//!   untrusted. It never returns geometry or coordinates.
//! - `fetch_asset` downloads one STEP file from that domain into the
//!   project's `quarantine` folder (size limit, no redirect off the domain,
//!   file sniffed, never opened or run) and returns `pending_confirmation`.
//! - `request_purchase` records price, seller and license for the user to
//!   approve. Nothing here can check out: the user approves in the app, buys
//!   in their own browser and imports the file themselves.
//!
//! What moves a download into the library, approves a domain, sets the cap or
//! approves a purchase is a method of [`Shared`] that no tool calls: only the
//! app does. What the user decided is kept in `assets.json` beside the
//! project; what an agent asked for waits in memory, so asking writes nothing.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use archviz_core::{
    Asset, AssetProvenance, ContentHash, Fidelity, Length, LicenseClass, check_license, normalize,
};
use archviz_export::sha256_hex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::gate::{Approvals, Purchase, Refusal, StoredApprovals};
use crate::host::Shared;
use crate::{CliError, ErrorCode, bad};

/// The largest download taken, in bytes (10.3's size limit).
pub const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;
/// The largest page read, in bytes.
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_REDIRECTS: usize = 4;
const MAX_URL: usize = 2000;
/// Candidates a search returns, and the longest address kept, so a result
/// stays well inside the 8 KB bound of 9.8.
const MAX_CANDIDATES: usize = 10;
const MAX_CANDIDATE_URL: usize = 300;
const MAX_QUOTES: usize = 8;
const MAX_QUOTE_CHARS: usize = 240;
/// Downloads waiting for review at once.
const MAX_PENDING: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(60);

/// Where downloads wait for the user's review.
pub const QUARANTINE: &str = "quarantine";
/// Where accepted files go, named by content hash.
pub const LIBRARY: &str = "library";
/// What the user decided and the library's records.
pub const ASSETS_FILE: &str = "assets.json";

// ----- fetching

/// Why a fetch did not give a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The address is not one this tool may fetch.
    NotAllowed(String),
    Network(String),
    TooLarge,
    Status(u16),
    TooManyRedirects,
    /// The reply is not the kind of thing asked for.
    WrongType(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::NotAllowed(why) => f.write_str(why),
            FetchError::Network(why) => write!(f, "the request failed: {why}"),
            FetchError::TooLarge => f.write_str("the reply is larger than the limit"),
            FetchError::Status(s) => write!(f, "the server answered {s}"),
            FetchError::TooManyRedirects => f.write_str("too many redirects"),
            FetchError::WrongType(what) => f.write_str(what),
        }
    }
}

impl From<FetchError> for CliError {
    fn from(e: FetchError) -> Self {
        let code = match e {
            FetchError::NotAllowed(_) => ErrorCode::BadRequest,
            _ => ErrorCode::Io,
        };
        CliError::new(code, e.to_string())
    }
}

/// One reply, redirects not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pub status: u16,
    pub location: Option<String>,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// One GET, with the body read up to `max_bytes` (more is `TooLarge`) and no
/// redirect followed: [`fetch_confined`] decides where to go next.
pub trait Transport: Send {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Hop, FetchError>;
}

/// The HTTPS client. TLS and root certificates are Windows' own, a redirect
/// is never followed here, and no header names the user or the project.
pub struct UreqTransport {
    http: ureq::Agent,
    https_only: bool,
}

impl Default for UreqTransport {
    fn default() -> Self {
        UreqTransport::new()
    }
}

impl UreqTransport {
    pub fn new() -> Self {
        UreqTransport::build(true)
    }

    fn build(https_only: bool) -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent("archviz")
            .build();
        UreqTransport {
            http: config.new_agent(),
            https_only,
        }
    }
}

impl Transport for UreqTransport {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Hop, FetchError> {
        if self.https_only && !url.starts_with("https://") {
            return Err(FetchError::NotAllowed("only https is fetched".to_string()));
        }
        let mut reply = self
            .http
            .get(url)
            .call()
            .map_err(|e| FetchError::Network(e.to_string()))?;
        let header = |name: &str| {
            reply
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let location = header("location");
        let content_type = header("content-type").unwrap_or_default();
        let status = reply.status().as_u16();
        let limit = u64::try_from(max_bytes).unwrap_or(u64::MAX);
        let body = reply
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => FetchError::TooLarge,
                other => FetchError::Network(other.to_string()),
            })?;
        Ok(Hop {
            status,
            location,
            content_type,
            body,
        })
    }
}

/// `url` as an https address on `domain` and nothing else, or why not. The
/// authority must equal the domain exactly: no user info, no port, no
/// look-alike host, no backslash. A fragment is dropped.
pub fn target(url: &str, domain: &str) -> Result<String, FetchError> {
    let refuse = |why: &str| FetchError::NotAllowed(why.to_string());
    if url.len() > MAX_URL
        || !url.bytes().all(|b| b.is_ascii_graphic())
        || url.contains(['\\', '@'])
    {
        return Err(refuse("the address has characters a fetch does not take"));
    }
    let url = url.split('#').next().unwrap_or_default();
    let rest = match (url.get(..8), url.get(8..)) {
        (Some(head), Some(rest)) if head.eq_ignore_ascii_case("https://") => rest,
        _ => return Err(refuse("only https addresses are fetched")),
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = (rest.get(..end), rest.get(end..));
    match (authority, tail) {
        (Some(a), Some(tail)) if a.eq_ignore_ascii_case(domain) => {
            Ok(format!("https://{domain}{tail}"))
        }
        _ => Err(refuse("the address is not on the approved domain")),
    }
}

/// Where a redirect or a link points, as an absolute address text (not yet
/// checked).
fn resolve(base: &str, reference: &str) -> String {
    let reference = reference.trim();
    if reference.contains("://") {
        return reference.to_string();
    }
    let after = base.get(8..).unwrap_or_default();
    let host_end = after.find(['/', '?']).unwrap_or(after.len());
    let origin = base.get(..8 + host_end).unwrap_or(base);
    if let Some(rest) = reference.strip_prefix("//") {
        return format!("https://{rest}");
    }
    if reference.starts_with('/') {
        return format!("{origin}{reference}");
    }
    let path = base.get(origin.len()..).unwrap_or_default();
    let path = path.split('?').next().unwrap_or_default();
    let dir = path.rfind('/').and_then(|i| path.get(..=i)).unwrap_or("/");
    format!("{origin}{dir}{reference}")
}

/// A reply the fetch accepted.
#[derive(Debug)]
pub struct Fetched {
    pub content_type: String,
    pub body: Vec<u8>,
}

/// Fetches `url`, which must be on `domain`, following at most a few
/// redirects, each checked the same way, so no reply from elsewhere is read.
pub fn fetch_confined(
    transport: &mut dyn Transport,
    domain: &str,
    url: &str,
    max_bytes: usize,
) -> Result<Fetched, FetchError> {
    let mut url = target(url, domain)?;
    for _ in 0..=MAX_REDIRECTS {
        let hop = transport.get(&url, max_bytes)?;
        match hop.status {
            200 => {
                return Ok(Fetched {
                    content_type: hop.content_type,
                    body: hop.body,
                });
            }
            301 | 302 | 303 | 307 | 308 => {
                let to = hop.location.ok_or(FetchError::Status(hop.status))?;
                url = target(&resolve(&url, &to), domain)?;
            }
            other => return Err(FetchError::Status(other)),
        }
    }
    Err(FetchError::TooManyRedirects)
}

// ----- reading a page

/// What a page offers, already cut down. Every string is the page's.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub title: Option<String>,
    /// STEP files on the domain, as absolute addresses.
    pub candidates: Vec<String>,
    /// Lines that print a measure, such as "69 in. x 56.5 in.".
    pub quotes: Vec<String>,
    /// Links to files that were left out: off the domain, or not STEP.
    pub dropped: usize,
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `html` without the `<tag ...>...</tag>` blocks of `tag`.
fn cut_blocks(html: &str, tag: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let (open, close) = (format!("<{tag}"), format!("</{tag}"));
    let mut out = String::new();
    let mut at = 0;
    while let Some(start) = lower.get(at..).and_then(|s| s.find(&open)) {
        let start = at + start;
        out.push_str(html.get(at..start).unwrap_or_default());
        let after = start + open.len();
        match lower.get(after..).and_then(|s| s.find(&close)) {
            Some(end) => {
                let end = after + end;
                at = lower
                    .get(end..)
                    .and_then(|s| s.find('>'))
                    .map_or(lower.len(), |i| end + i + 1);
            }
            None => {
                at = lower.len();
            }
        }
    }
    out.push_str(html.get(at..).unwrap_or_default());
    out
}

/// The text lines of a page: tags become line breaks.
fn text_lines(html: &str) -> Vec<String> {
    let html = cut_blocks(&cut_blocks(html, "script"), "style");
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match (c, in_tag) {
            ('<', _) => {
                in_tag = true;
                text.push('\n');
            }
            ('>', true) => in_tag = false,
            (_, false) => text.push(c),
            _ => {}
        }
    }
    decode_entities(&text)
        .lines()
        .map(squeeze)
        .filter(|l| !l.is_empty())
        .collect()
}

fn title_of(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open = start + lower.get(start..)?.find('>')? + 1;
    let end = open + lower.get(open..)?.find("</title")?;
    let text = squeeze(&decode_entities(html.get(open..end)?));
    (!text.is_empty()).then(|| text.chars().take(200).collect())
}

/// The `href` values of a page, entities decoded.
fn hrefs(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower.get(at..).and_then(|s| s.find("href")) {
        let start = at + i + 4;
        at = start;
        let Some(rest) = html.get(start..).map(str::trim_start) else {
            break;
        };
        let Some(rest) = rest.strip_prefix('=').map(str::trim_start) else {
            continue;
        };
        let (quote, body) = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), rest.get(1..).unwrap_or_default()),
            _ => (None, rest),
        };
        let end = match quote {
            Some(q) => body.find(q),
            None => body.find(|c: char| c.is_whitespace() || c == '>'),
        };
        if let Some(value) = end.and_then(|e| body.get(..e)) {
            out.push(decode_entities(value.trim()));
        }
    }
    out
}

/// The extension of the last path segment, if it looks like a file's.
fn extension(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let after = path.get(path.find("://").map_or(0, |i| i + 3)..)?;
    let path = after.get(after.find('/')?..)?;
    let segment = path.rsplit('/').next()?;
    let ext = segment.rsplit_once('.')?.1;
    let plain = (1..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric());
    plain.then(|| ext.to_ascii_lowercase())
}

const PAGE_EXTENSIONS: [&str; 6] = ["html", "htm", "php", "asp", "aspx", "jsp"];

fn is_step(ext: &str) -> bool {
    matches!(ext, "step" | "stp")
}

/// Whether `s` prints a measure: a number, then a unit as a word.
fn has_measure(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            continue;
        }
        let mut j = i;
        while bytes
            .get(j)
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
        {
            j += 1;
        }
        let mut k = j;
        while bytes.get(k) == Some(&b' ') {
            k += 1;
        }
        let rest = s.get(k..).unwrap_or_default().to_ascii_lowercase();
        if rest.starts_with('"') {
            return true;
        }
        for unit in ["inches", "inch", "in", "mm", "cm", "ft"] {
            if let Some(after) = rest.strip_prefix(unit)
                && !after.starts_with(|c: char| c.is_ascii_alphabetic())
            {
                return true;
            }
        }
        i = j.max(i + 1);
    }
    false
}

/// Reads a fetched page for what a search returns. `page_url` is the
/// address the page was fetched from.
pub fn read_page(html: &str, page_url: &str, domain: &str) -> Page {
    let mut page = Page {
        title: title_of(html),
        ..Page::default()
    };
    for href in hrefs(html) {
        let absolute = resolve(page_url, &href);
        let Some(ext) = extension(&absolute) else {
            continue;
        };
        if PAGE_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        match target(&absolute, domain) {
            Ok(url) if is_step(&ext) && url.len() <= MAX_CANDIDATE_URL => {
                if !page.candidates.contains(&url) && page.candidates.len() < MAX_CANDIDATES {
                    page.candidates.push(url);
                }
            }
            _ => page.dropped += 1,
        }
    }
    for line in text_lines(html) {
        if page.quotes.len() >= MAX_QUOTES {
            break;
        }
        if has_measure(&line) {
            let quote: String = line.chars().take(MAX_QUOTE_CHARS).collect();
            if !page.quotes.contains(&quote) {
                page.quotes.push(quote);
            }
        }
    }
    page
}

/// A query as the text of a URL query value.
fn encode_query(q: &str) -> String {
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

fn is_text(content_type: &str) -> bool {
    let t = content_type.trim().to_ascii_lowercase();
    t.starts_with("text/html") || t.starts_with("text/plain") || t.starts_with("application/xhtml")
}

// ----- the project's record: what the user decided, and the library

/// One accepted model (10.3, 10.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryEntry {
    /// The user's name for it.
    pub name: String,
    pub asset: Asset,
    /// The declared dimensions it was normalized to (10.2).
    pub declared: [Length; 3],
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredFile {
    #[serde(default)]
    approvals: StoredApprovals,
    #[serde(default)]
    library: BTreeMap<String, LibraryEntry>,
}

/// A download waiting for the user's review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFetch {
    pub id: u32,
    /// The address it came from. Untrusted.
    pub source_url: String,
    pub sha256: String,
    pub bytes: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Acquisitions {
    fetches: BTreeMap<u32, PendingFetch>,
    next_fetch: u32,
    library: BTreeMap<String, LibraryEntry>,
}

/// What the user decides about a download (10.2, 10.4). The agent supplies
/// none of it.
#[derive(Debug, Clone)]
pub struct Review {
    pub name: String,
    pub fidelity: Fidelity,
    pub license_class: LicenseClass,
    pub may_package: Option<bool>,
    /// The manufacturer's declared width, depth and height.
    pub declared: [Length; 3],
    /// The user's note; it is what lets an Unknown license through.
    pub note: Option<String>,
}

fn io(e: &std::io::Error) -> CliError {
    CliError::new(ErrorCode::Io, e.to_string())
}

/// The approvals and library a project folder keeps. A missing file is an
/// empty record. An unreadable one is set aside as `assets.json.bad` and
/// read as empty, which approves nothing.
pub(crate) fn load(dir: &Path) -> (Approvals, Acquisitions) {
    let path = dir.join(ASSETS_FILE);
    let stored = match fs::read(&path) {
        Err(_) => StoredFile::default(),
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = fs::rename(&path, dir.join(format!("{ASSETS_FILE}.bad")));
            StoredFile::default()
        }),
    };
    let acquisitions = Acquisitions {
        library: stored.library,
        ..Acquisitions::default()
    };
    (Approvals::from_stored(stored.approvals), acquisitions)
}

fn write_file(
    dir: &Path,
    approvals: &Approvals,
    library: &BTreeMap<String, LibraryEntry>,
) -> Result<(), CliError> {
    let stored = StoredFile {
        approvals: approvals.to_stored(),
        library: library.clone(),
    };
    let mut text = serde_json::to_string_pretty(&stored)
        .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    text.push('\n');
    let temp = dir.join(format!("{ASSETS_FILE}.tmp"));
    let mut file = File::create(&temp).map_err(|e| io(&e))?;
    file.write_all(text.as_bytes()).map_err(|e| io(&e))?;
    file.sync_data().map_err(|e| io(&e))?;
    drop(file);
    fs::rename(&temp, dir.join(ASSETS_FILE)).map_err(|e| io(&e))
}

fn valid_domain(d: &str) -> bool {
    d.len() <= 253
        && d.contains('.')
        && d.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn refusal(e: Refusal) -> CliError {
    CliError::new(ErrorCode::Blocked, e.to_string())
}

fn not_found(what: &str) -> CliError {
    CliError::new(ErrorCode::NotFound, format!("no such {what}"))
}

/// The user's side. Only the app calls these; no tool does.
impl Shared {
    /// The accepted models, by content hash (lower-case hex).
    pub fn library(&self) -> &BTreeMap<String, LibraryEntry> {
        &self.acquisitions.library
    }

    /// Downloads waiting for review, oldest first.
    pub fn pending_fetches(&self) -> Vec<PendingFetch> {
        self.acquisitions.fetches.values().cloned().collect()
    }

    /// Keeps `next` as the approvals, after storing them.
    fn keep(&mut self, next: Approvals) -> Result<(), CliError> {
        write_file(self.project.dir(), &next, &self.acquisitions.library)?;
        self.approvals = next;
        Ok(())
    }

    /// Adds a domain to the allowlist.
    pub fn allow_domain(&mut self, domain: &str) -> Result<(), CliError> {
        if !valid_domain(domain) {
            return Err(bad(
                "a domain is lower-case letters, digits, hyphens and dots".to_string(),
            ));
        }
        let mut next = self.approvals.clone();
        next.allow(domain);
        self.keep(next)
    }

    /// Approves an allowed domain for fetching.
    pub fn approve_domain(&mut self, domain: &str) -> Result<(), CliError> {
        let mut next = self.approvals.clone();
        next.approve_domain(domain).map_err(refusal)?;
        self.keep(next)
    }

    /// The highest tier the built-in assistant is given, T2 to T4.
    pub fn set_agent_tier(&mut self, tier: crate::tools::Tier) -> Result<(), CliError> {
        let mut next = self.approvals.clone();
        if !next.set_agent_tier(tier) {
            return Err(bad("the assistant keeps at least T2".to_string()));
        }
        self.keep(next)
    }

    /// The most the project may spend, in cents.
    pub fn set_cap_cents(&mut self, cap: u64) -> Result<(), CliError> {
        let mut next = self.approvals.clone();
        next.set_cap_cents(cap);
        self.keep(next)
    }

    /// Approves a purchase, which counts against the cap and returns what
    /// the user is to open and buy. The System does not check out.
    pub fn approve_purchase(&mut self, id: u32) -> Result<Purchase, CliError> {
        let mut next = self.approvals.clone();
        next.approve_purchase(id).map_err(refusal)?;
        let purchase = next
            .purchase(id)
            .map(|(p, _)| p.clone())
            .ok_or_else(|| not_found("purchase"))?;
        self.keep(next)?;
        Ok(purchase)
    }

    /// Declines a purchase that is waiting.
    pub fn decline_purchase(&mut self, id: u32) -> Result<(), CliError> {
        self.approvals.decline_purchase(id).map_err(refusal)
    }

    /// Throws a download away.
    pub fn reject_fetch(&mut self, id: u32) -> Result<(), CliError> {
        let fetch = self
            .acquisitions
            .fetches
            .remove(&id)
            .ok_or_else(|| not_found("download"))?;
        let _ = fs::remove_file(self.quarantined(&fetch.sha256));
        Ok(())
    }

    fn quarantined(&self, hash: &str) -> PathBuf {
        self.project
            .dir()
            .join(QUARANTINE)
            .join(format!("{hash}.step"))
    }

    /// Accepts a download into the library: the license rule (10.4), then
    /// `convert` (the T-503 converter, which gives the mesh's extents in the
    /// file's own scale), then the 10.2 normalization to the declared size.
    /// Any failure leaves the file in quarantine, still waiting. Returns the
    /// content hash.
    pub fn accept_fetch(
        &mut self,
        id: u32,
        review: &Review,
        convert: &dyn Fn(&Path) -> Result<[Length; 3], String>,
    ) -> Result<String, CliError> {
        let path = self.prepare_accept(id, review)?;
        self.finish_accept(id, review, convert(&path))
    }

    /// The first half of [`accept_fetch`](Self::accept_fetch): checks the
    /// license rule and gives the quarantined file's path, so the app can
    /// run the converter without holding the host.
    pub fn prepare_accept(&self, id: u32, review: &Review) -> Result<PathBuf, CliError> {
        let fetch = self
            .acquisitions
            .fetches
            .get(&id)
            .ok_or_else(|| not_found("download"))?;
        check_license(&self.asset_for(fetch, review)?).map_err(|e| bad(e.to_string()))?;
        Ok(self.quarantined(&fetch.sha256))
    }

    fn asset_for(&self, fetch: &PendingFetch, review: &Review) -> Result<Asset, CliError> {
        let hash = ContentHash::parse(&format!("sha256:{}", fetch.sha256))
            .ok_or_else(|| bad("the download has no valid hash".to_string()))?;
        Ok(Asset {
            content_hash: hash,
            source_url: Some(fetch.source_url.clone()),
            license: review
                .note
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| format!("{:?}, recorded by the user", review.license_class)),
            fidelity: review.fidelity,
            converter_log: Vec::new(),
            license_class: review.license_class,
            license_override_note: review.note.clone(),
            may_package: review.may_package,
            provenance: AssetProvenance {
                source_urls: vec![fetch.source_url.clone()],
                ..AssetProvenance::default()
            },
            kind: Default::default(),
            maps: Default::default(),
        })
    }

    /// The second half: takes the converter's result (the mesh's extents in
    /// the file's own scale, or why it failed), normalizes to the declared
    /// size and moves the file from quarantine into the library.
    pub fn finish_accept(
        &mut self,
        id: u32,
        review: &Review,
        converted: Result<[Length; 3], String>,
    ) -> Result<String, CliError> {
        let fetch = self
            .acquisitions
            .fetches
            .get(&id)
            .cloned()
            .ok_or_else(|| not_found("download"))?;
        let mut asset = self.asset_for(&fetch, review)?;
        check_license(&asset).map_err(|e| bad(e.to_string()))?;
        let path = self.quarantined(&fetch.sha256);
        let mesh = converted.map_err(|e| CliError::new(ErrorCode::CommandFailed, e))?;
        let scale = normalize(mesh, review.declared).map_err(|e| bad(e.to_string()))?;
        if let Some(line) = scale.log_entry() {
            asset.converter_log.push(line);
        }
        let library_dir = self.project.dir().join(LIBRARY);
        fs::create_dir_all(&library_dir).map_err(|e| io(&e))?;
        let destination = library_dir.join(format!("{}.step", fetch.sha256));
        fs::rename(&path, &destination).map_err(|e| io(&e))?;
        let entry = LibraryEntry {
            name: review.name.clone(),
            asset,
            declared: review.declared,
        };
        let mut library = self.acquisitions.library.clone();
        library.insert(fetch.sha256.clone(), entry);
        if let Err(e) = write_file(self.project.dir(), &self.approvals, &library) {
            let _ = fs::rename(&destination, &path);
            return Err(e);
        }
        self.acquisitions.library = library;
        self.acquisitions.fetches.remove(&id);
        Ok(fetch.sha256)
    }
}

// ----- the tools

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SearchArgs {
    /// An allowed domain, for example the manufacturer's.
    domain: String,
    /// What to search for, when no page is named.
    query: Option<String>,
    /// A page on that domain to read, as an https address.
    page_url: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FetchArgs {
    /// An allowed domain.
    domain: String,
    /// A STEP file (.step or .stp) on that domain, as an https address.
    url: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PurchaseArgs {
    /// What it is.
    name: String,
    /// The price in cents.
    price_cents: u64,
    seller: String,
    /// The license, as the seller states it.
    license: String,
    /// The seller's page, on an allowed domain, where the user checks out.
    url: String,
}

fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, CliError> {
    serde_json::from_value(args).map_err(|e| bad(format!("invalid arguments: {e}")))
}

fn untrusted(s: &str) -> Value {
    json!({"untrusted": s})
}

/// `search_assets` (T3).
pub(crate) fn search_assets(shared: &mut Shared, args: Value) -> Result<Value, CliError> {
    let a: SearchArgs = parse(args)?;
    let url = match (&a.page_url, &a.query) {
        (Some(url), _) => url.clone(),
        (None, Some(q)) if !q.trim().is_empty() && q.chars().count() <= 200 => {
            format!("https://{}/search?q={}", a.domain, encode_query(q.trim()))
        }
        _ => return Err(bad("give a page_url or a query".to_string())),
    };
    let page_url = target(&url, &a.domain)?;
    let fetched = fetch_confined(&mut *shared.transport, &a.domain, &page_url, MAX_PAGE_BYTES)?;
    if !is_text(&fetched.content_type) {
        return Err(FetchError::WrongType("the page is not text".to_string()).into());
    }
    let html = String::from_utf8_lossy(&fetched.body);
    let page = read_page(&html, &page_url, &a.domain);
    Ok(json!({
        "page_url": page_url,
        "title": page.title.as_deref().map(untrusted),
        "candidates": page.candidates.iter().map(|u| json!({
            "url": untrusted(u),
            "file_type": "step",
        })).collect::<Vec<_>>(),
        "quotes": page.quotes.iter().map(|q| untrusted(q)).collect::<Vec<_>>(),
        "dropped": page.dropped,
        "note": "Candidates are the page's own links. Nothing is downloaded until fetch_asset, and nothing enters the library until the user reviews it in the app.",
    }))
}

fn looks_like_step(body: &[u8]) -> bool {
    let body = body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(body);
    let start = body
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(body.len());
    body.get(start..)
        .is_some_and(|b| b.starts_with(b"ISO-10303-21;"))
}

fn pending_fetch_json(f: &PendingFetch) -> Value {
    json!({
        "status": "pending_confirmation",
        "fetch_id": f.id,
        "sha256": f.sha256,
        "bytes": f.bytes,
        "source": untrusted(&f.source_url),
        "note": "The file waits in quarantine. The user reviews its source, size, license and declared dimensions in the app before it enters the library.",
    })
}

/// `fetch_asset` (T3): into quarantine only.
pub(crate) fn fetch_asset(shared: &mut Shared, args: Value) -> Result<Value, CliError> {
    let a: FetchArgs = parse(args)?;
    let url = target(&a.url, &a.domain)?;
    if !extension(&url).is_some_and(|e| is_step(&e)) {
        return Err(bad("only .step and .stp files are fetched".to_string()));
    }
    if shared.acquisitions.fetches.len() >= MAX_PENDING {
        return Err(CliError::new(
            ErrorCode::CommandFailed,
            "too many downloads are waiting for review".to_string(),
        ));
    }
    let fetched = fetch_confined(&mut *shared.transport, &a.domain, &url, MAX_DOWNLOAD_BYTES)?;
    if fetched
        .content_type
        .trim()
        .to_ascii_lowercase()
        .starts_with("text/html")
    {
        return Err(
            FetchError::WrongType("the reply is a web page, not a model".to_string()).into(),
        );
    }
    if !looks_like_step(&fetched.body) {
        return Err(FetchError::WrongType("the file is not a STEP file".to_string()).into());
    }
    let sha256 = sha256_hex(&fetched.body);
    if shared.acquisitions.library.contains_key(&sha256) {
        return Err(bad("that file is in the library already".to_string()));
    }
    if let Some(waiting) = shared
        .acquisitions
        .fetches
        .values()
        .find(|f| f.sha256 == sha256)
    {
        return Ok(pending_fetch_json(waiting));
    }
    let folder = shared.project.dir().join(QUARANTINE);
    fs::create_dir_all(&folder).map_err(|e| io(&e))?;
    fs::write(folder.join(format!("{sha256}.step")), &fetched.body).map_err(|e| io(&e))?;
    let id = shared.acquisitions.next_fetch;
    shared.acquisitions.next_fetch = id.saturating_add(1);
    let waiting = PendingFetch {
        id,
        source_url: url,
        sha256,
        bytes: fetched.body.len(),
    };
    let out = pending_fetch_json(&waiting);
    shared.acquisitions.fetches.insert(id, waiting);
    Ok(out)
}

fn plain_line(s: &str, what: &str) -> Result<(), CliError> {
    if s.trim().is_empty() || s.chars().count() > 200 || s.chars().any(char::is_control) {
        return Err(bad(format!(
            "{what} must be 1 to 200 characters on one line"
        )));
    }
    Ok(())
}

/// `request_purchase` (T4): records the request for the user to approve.
/// There is no checkout here.
pub(crate) fn request_purchase(shared: &mut Shared, args: Value) -> Result<Value, CliError> {
    let a: PurchaseArgs = parse(args)?;
    plain_line(&a.name, "name")?;
    plain_line(&a.seller, "seller")?;
    plain_line(&a.license, "license")?;
    if a.price_cents == 0 {
        return Err(bad("the price must be more than 0".to_string()));
    }
    let url = shared
        .approvals
        .allowed_domains()
        .into_iter()
        .find_map(|d| target(&a.url, d).ok())
        .ok_or_else(|| {
            bad("the seller's page must be an https address on an allowed domain".to_string())
        })?;
    let purchase = Purchase {
        name: a.name,
        price_cents: a.price_cents,
        seller: a.seller,
        license: a.license,
        url,
    };
    let echo = format!(
        "Buy {} from {} for ${}.{:02} under the license: {}",
        purchase.name,
        purchase.seller,
        purchase.price_cents / 100,
        purchase.price_cents % 100,
        purchase.license
    );
    let id = shared
        .approvals
        .request_purchase(purchase)
        .map_err(refusal)?;
    Ok(json!({
        "status": "pending_confirmation",
        "purchase_id": id,
        "echo": [untrusted(&echo)],
        "note": "Only a request. The user approves it in the app, then buys it themselves in their own browser; nothing is bought here.",
    }))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// A server on 127.0.0.1 that answers one request with `reply`.
    fn serve(reply: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut seen = Vec::new();
                let mut chunk = [0u8; 512];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => seen.extend_from_slice(chunk.get(..n).unwrap_or_default()),
                    }
                }
                let _ = stream.write_all(&reply);
            }
        });
        format!("http://127.0.0.1:{port}/file.step")
    }

    fn http(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn the_real_transport_reads_a_body_and_its_headers() {
        let url = serve(http("200 OK", "Content-Type: application/step\r\n", b"abc"));
        let hop = UreqTransport::build(false)
            .get(&url, 100)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hop.status, 200);
        assert_eq!(hop.content_type, "application/step");
        assert_eq!(hop.body, b"abc");
    }

    #[test]
    fn the_real_transport_stops_a_body_over_the_limit() {
        let url = serve(http("200 OK", "", &[b'x'; 1000]));
        let r = UreqTransport::build(false).get(&url, 100);
        assert_eq!(r.err(), Some(FetchError::TooLarge));
    }

    #[test]
    fn the_real_transport_reports_a_redirect_and_does_not_follow_it() {
        let url = serve(http(
            "302 Found",
            "Location: https://evil.example/x\r\n",
            b"",
        ));
        let hop = UreqTransport::build(false)
            .get(&url, 100)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hop.status, 302);
        assert_eq!(hop.location.as_deref(), Some("https://evil.example/x"));
    }

    #[test]
    fn the_real_transport_takes_only_https_by_default() {
        let r = UreqTransport::new().get("http://127.0.0.1:9/x", 100);
        assert!(matches!(r, Err(FetchError::NotAllowed(_))));
    }

    #[test]
    fn a_reference_resolves_against_its_page() {
        let base = "https://tormach.com/machines/1100m?tab=2";
        for (reference, want) in [
            ("/files/a.step", "https://tormach.com/files/a.step"),
            ("a.step", "https://tormach.com/machines/a.step"),
            ("//cdn.example/a.step", "https://cdn.example/a.step"),
            ("https://x.example/a", "https://x.example/a"),
            ("http://x.example/a", "http://x.example/a"),
        ] {
            assert_eq!(resolve(base, reference), want, "{reference}");
        }
        assert_eq!(
            resolve("https://tormach.com", "x.step"),
            "https://tormach.com/x.step"
        );
    }

    #[test]
    fn a_measure_is_a_number_then_a_unit_word() {
        for yes in [
            "69 in. x 56.5 in.",
            "1,753 mm x 1,435 mm",
            "height 96\"",
            "34in wide",
            "18 inches",
        ] {
            assert!(has_measure(yes), "{yes}");
        }
        for no in ["in 2019 we", "100 percent", "index 5", "model 1100M", ""] {
            assert!(!has_measure(no), "{no}");
        }
    }

    #[test]
    fn script_and_style_text_is_not_quoted() {
        let html =
            "<script>var w = '10 in';</script><style>a{width:5 mm}</style><p>Table 34 in. wide</p>";
        let page = read_page(html, "https://tormach.com/", "tormach.com");
        assert_eq!(page.quotes, ["Table 34 in. wide"]);
    }

    #[test]
    fn a_page_of_junk_gives_an_empty_result() {
        for html in [
            "",
            "<",
            "<a href",
            "<a href=",
            "<a href=\"",
            "<title>",
            "<script",
        ] {
            let page = read_page(html, "https://tormach.com/", "tormach.com");
            assert!(page.candidates.is_empty(), "{html}");
        }
    }
}
