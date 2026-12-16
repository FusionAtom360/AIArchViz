//! Material acquisition (T-514; spec 9.1, 9.6, 10.3, 10.4; DEC-51), on the
//! T-504 allowlist and per-domain approval.
//!
//! - `search_materials` lists the CC0 library's textures first (the Poly
//!   Haven API), then links found on the other approved domain it was given,
//!   marked paid.
//! - `fetch_material` downloads one CC0 texture's maps into `quarantine` and
//!   returns `pending_confirmation`. It takes nothing from a paid site: the
//!   user buys those and imports the folder.
//! - `request_purchase` (in the parent) is the only way to spend, and only
//!   asks.
//!
//! A download enters the project library only through [`Shared::accept_material`]
//! or its two halves (review.rs), which no tool calls: the T-511 import
//! converts and validates every map, and the command it gives still needs the
//! user's commit. Every name and description from the library is marked
//! untrusted.

use std::fs;
use std::path::PathBuf;

use archviz_core::{Authority, Length, TileSize, format_length};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    FetchError, MAX_CANDIDATE_URL, MAX_DOWNLOAD_BYTES, MAX_PAGE_BYTES, PAGE_EXTENSIONS, QUARANTINE,
    extension, fetch_confined, hrefs, io, parse, refusal, resolve, target, untrusted,
};
use crate::host::Shared;
use crate::tools::{Tier, ToolSpec, schema_of};
use crate::{CliError, ErrorCode, bad};

mod review;

pub use review::{MaterialReview, PendingMaterial};

/// The library's API, which the user approves to search it.
pub const LIBRARY_API: &str = "api.polyhaven.com";
/// Where its files are served from, approved on its own to fetch.
pub const LIBRARY_DOWNLOADS: &str = "dl.polyhaven.org";
/// Its website, never treated as a paid site.
const LIBRARY_SITE: &str = "polyhaven.com";
/// The credit its API terms ask for.
pub const CREDIT: &str = "Powered by Poly Haven";

const LICENSE: &str = "CC0 1.0";
const MAX_RESULTS: usize = 5;
const MAX_PAID: usize = 5;
const MAX_NAME_CHARS: usize = 80;
const MAX_DESCRIPTION_CHARS: usize = 160;
/// The file list of one asset.
const MAX_FILES_BYTES: usize = 2 * 1024 * 1024;
/// Materials waiting for review at once.
const MAX_WAITING: usize = 4;
/// The sizes tried, largest first: 4k is the 10.3 pixel budget.
const RESOLUTIONS: [&str; 3] = ["4k", "2k", "1k"];
/// The library's map keys and the file name each is kept under, which the
/// folder import reads. The base color comes first and is required.
const MAPS: [(&str, &str); 5] = [
    ("Diffuse", "map_diff"),
    ("nor_gl", "map_nor_gl"),
    ("Rough", "map_rough"),
    ("AO", "map_ao"),
    ("Metal", "map_metal"),
];
const GRID_NM: i64 = 1_587_500;
/// The Proposed width of a repeat when the library publishes none: 2 ft.
const PROPOSED_WIDTH_GRID: i64 = 384;

pub(crate) const SEARCH_MATERIALS: ToolSpec = ToolSpec {
    name: "search_materials",
    tier: Tier::T3,
    backed: true,
    description: "Searches for textured materials on domains the user has cleared: free CC0 results from api.polyhaven.com first, then links on a paid site. Names, descriptions and links are marked untrusted. Downloads nothing.",
};
pub(crate) const FETCH_MATERIAL: ToolSpec = ToolSpec {
    name: "fetch_material",
    tier: Tier::T3,
    backed: true,
    description: "Downloads one CC0 material's texture maps from api.polyhaven.com into quarantine and returns pending_confirmation. The user reviews the source and confirms the tile size in the app before it enters the library.",
};

/// The input schema of a material tool.
pub(crate) fn material_schema(name: &str) -> Option<Value> {
    match name {
        "search_materials" => schema_of::<SearchArgs>(),
        "fetch_material" => schema_of::<FetchArgs>(),
        _ => return None,
    }
    .into()
}

/// Runs a material tool; any other name is unknown.
pub(crate) fn material_call(
    shared: &mut Shared,
    name: &str,
    args: Value,
) -> Result<Value, CliError> {
    match name {
        "search_materials" => search_materials(shared, args),
        "fetch_material" => fetch_material(shared, args),
        _ => Err(bad("unknown tool".to_string())),
    }
}

/// A query as the text of a URL query value.
pub(super) fn encode_query(q: &str) -> String {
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

pub(super) fn is_text(content_type: &str) -> bool {
    let t = content_type.trim().to_ascii_lowercase();
    t.starts_with("text/html") || t.starts_with("text/plain") || t.starts_with("application/xhtml")
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SearchArgs {
    /// An approved domain: api.polyhaven.com for the free CC0 library, or a
    /// paid site's, whose links are then listed after the free results.
    domain: String,
    /// What to search for, for example "red brick".
    query: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FetchArgs {
    /// api.polyhaven.com.
    domain: String,
    /// The id search_materials gave.
    id: String,
}

fn valid_slug(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

fn is_library(domain: &str) -> bool {
    [LIBRARY_API, LIBRARY_DOWNLOADS, LIBRARY_SITE]
        .iter()
        .any(|d| domain.eq_ignore_ascii_case(d))
}

fn clean(s: Option<&str>, limit: usize) -> String {
    s.unwrap_or_default()
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// A published length in millimeters, to the nearest whole one. The library
/// writes them as binary fractions ("1919.9999570846558").
fn millimeters(v: &Value) -> Option<Length> {
    let text = v.as_number()?.to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let up = fraction.bytes().next().is_some_and(|d| d >= b'5');
    let mm = whole.parse::<i64>().ok()? + i64::from(up);
    (1..=1_000_000)
        .contains(&mm)
        .then(|| Length::from_nanometers(mm * 1_000_000))
}

fn published(info: &Value) -> Option<TileSize> {
    let d = info.get("dimensions")?.as_array()?;
    Some(TileSize {
        width: millimeters(d.first()?)?,
        height: millimeters(d.get(1)?)?,
        // A library-published size ranks as measured (D-11).
        authority: Authority::MeasuredWithTolerance,
    })
}

/// 2 ft wide, as high as the texture's pixels say, on the 1/16 in grid.
fn default_size(info: &Value) -> TileSize {
    let side = |i: usize| {
        info.get("max_resolution")
            .and_then(|r| r.get(i))
            .and_then(Value::as_i64)
            .filter(|n| (1..=1_000_000).contains(n))
    };
    let (w, h) = side(0).zip(side(1)).unwrap_or((1, 1));
    let height = ((PROPOSED_WIDTH_GRID * h + w / 2) / w).max(1);
    TileSize {
        width: Length::from_nanometers(PROPOSED_WIDTH_GRID * GRID_NM),
        height: Length::from_nanometers(height.saturating_mul(GRID_NM)),
        authority: Authority::ProposedDefault,
    }
}

fn size_json(published: Option<&TileSize>, proposed: &TileSize) -> Value {
    let size = published.unwrap_or(proposed);
    json!({
        "width": format_length(size.width),
        "height": format_length(size.height),
        "source": if published.is_some() { "published" } else { "proposed" },
    })
}

fn get_json(shared: &mut Shared, url: &str, max_bytes: usize) -> Result<Value, CliError> {
    let reply = fetch_confined(&mut *shared.transport, LIBRARY_API, url, max_bytes)?;
    serde_json::from_slice(&reply.body)
        .map_err(|_| FetchError::WrongType("the reply is not JSON".to_string()).into())
}

fn free_results(shared: &mut Shared, query: &str) -> Result<Vec<Value>, CliError> {
    let url = format!(
        "https://{LIBRARY_API}/search?q={}&t=textures&limit={MAX_RESULTS}",
        encode_query(query)
    );
    let found = get_json(shared, &url, MAX_PAGE_BYTES)?;
    let slugs: Vec<String> = found["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["slug"].as_str())
        .filter(|s| valid_slug(s))
        .take(MAX_RESULTS)
        .map(str::to_string)
        .collect();
    let mut out = Vec::new();
    for slug in slugs {
        let url = format!("https://{LIBRARY_API}/info/{slug}");
        let info = get_json(shared, &url, MAX_PAGE_BYTES)?;
        let size = published(&info);
        out.push(json!({
            "cost": "free",
            "license": LICENSE,
            "id": slug,
            "name": untrusted(&clean(info["name"].as_str(), MAX_NAME_CHARS)),
            "description": untrusted(&clean(info["description"].as_str(), MAX_DESCRIPTION_CHARS)),
            "tile_size": size_json(size.as_ref(), &default_size(&info)),
        }));
    }
    Ok(out)
}

/// Links on a paid site's search page whose address holds a word of the
/// query.
fn paid_results(shared: &mut Shared, domain: &str, query: &str) -> Result<Vec<Value>, CliError> {
    let page = target(
        &format!("https://{domain}/search?q={}", encode_query(query)),
        domain,
    )?;
    let reply = fetch_confined(&mut *shared.transport, domain, &page, MAX_PAGE_BYTES)?;
    if !is_text(&reply.content_type) {
        return Err(FetchError::WrongType("the page is not text".to_string()).into());
    }
    let html = String::from_utf8_lossy(&reply.body);
    let mut links: Vec<String> = Vec::new();
    for href in hrefs(&html) {
        let Ok(url) = target(&resolve(&page, &href), domain) else {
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
    Ok(links
        .iter()
        .map(|u| json!({"cost": "paid", "url": untrusted(u)}))
        .collect())
}

/// `search_materials` (T3).
pub(crate) fn search_materials(shared: &mut Shared, args: Value) -> Result<Value, CliError> {
    let a: SearchArgs = parse(args)?;
    let query = clean(Some(&a.query), 100).to_lowercase();
    if query.is_empty() || a.query.chars().count() > 100 {
        return Err(bad("give a query of 1 to 100 characters".to_string()));
    }
    let mut results = Vec::new();
    if shared.approvals.check_fetch(LIBRARY_API).is_ok() {
        results = free_results(shared, &query)?;
    } else {
        shared.approvals.note_request(LIBRARY_API);
    }
    if !is_library(&a.domain) {
        results.extend(paid_results(shared, &a.domain, &query)?);
    }
    Ok(json!({
        "results": results,
        "credit": CREDIT,
        "note": "Free CC0 results come first. fetch_material takes a free one by id. A paid one is bought by the user (request_purchase asks) and imported from its folder.",
    }))
}

fn pending_json(m: &PendingMaterial) -> Value {
    json!({
        "status": "pending_confirmation",
        "material_id": m.id,
        "license": LICENSE,
        "name": untrusted(&m.name),
        "source": untrusted(&m.source_url),
        "maps": m.maps,
        "bytes": m.bytes,
        "tile_size": size_json(m.published.as_ref(), &m.proposed),
        "credit": CREDIT,
        "note": "The maps wait in quarantine. The user reviews the source and confirms the tile size in the app before the material enters the library.",
    })
}

fn is_image(body: &[u8]) -> bool {
    body.starts_with(b"\x89PNG\r\n\x1a\n") || body.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Downloads the maps the file list names into `folder`, and gives their keys
/// and total size.
fn download(
    shared: &mut Shared,
    files: &Value,
    folder: &std::path::Path,
) -> Result<(Vec<String>, usize), CliError> {
    let resolution = RESOLUTIONS
        .iter()
        .find(|r| files["Diffuse"].get(**r).is_some())
        .ok_or_else(|| {
            CliError::from(FetchError::WrongType(
                "the material has no base color map of 4k or less".to_string(),
            ))
        })?;
    let (mut maps, mut bytes) = (Vec::new(), 0usize);
    for (key, name) in MAPS {
        let formats = &files[key][*resolution];
        let Some((ext, file)) = ["jpg", "png"]
            .iter()
            .find_map(|e| formats.get(*e).map(|f| (*e, f)))
        else {
            continue;
        };
        let url = file["url"].as_str().unwrap_or_default();
        let reply = fetch_confined(
            &mut *shared.transport,
            LIBRARY_DOWNLOADS,
            url,
            MAX_DOWNLOAD_BYTES,
        )?;
        let stated = file["size"].as_u64();
        if !is_image(&reply.body) || stated.is_some_and(|n| n != reply.body.len() as u64) {
            return Err(FetchError::WrongType(format!(
                "the {key} map is not the image the library lists"
            ))
            .into());
        }
        fs::write(folder.join(format!("{name}.{ext}")), &reply.body).map_err(|e| io(&e))?;
        maps.push(key.to_string());
        bytes += reply.body.len();
    }
    Ok((maps, bytes))
}

/// `fetch_material` (T3): into quarantine only.
pub(crate) fn fetch_material(shared: &mut Shared, args: Value) -> Result<Value, CliError> {
    let a: FetchArgs = parse(args)?;
    if !a.domain.eq_ignore_ascii_case(LIBRARY_API) {
        return Err(bad(format!(
            "only the CC0 library at {LIBRARY_API} is fetched; the user buys a paid material and imports its folder"
        )));
    }
    if !valid_slug(&a.id) {
        return Err(bad("that is not a material id".to_string()));
    }
    if let Err(e) = shared.approvals.check_fetch(LIBRARY_DOWNLOADS) {
        shared.approvals.note_request(LIBRARY_DOWNLOADS);
        return Err(refusal(e));
    }
    if let Some(waiting) = shared
        .acquisitions
        .materials
        .values()
        .find(|m| m.slug == a.id)
    {
        return Ok(pending_json(waiting));
    }
    if shared.acquisitions.materials.len() >= MAX_WAITING {
        return Err(CliError::new(
            ErrorCode::CommandFailed,
            "too many materials are waiting for review".to_string(),
        ));
    }
    let info = get_json(
        shared,
        &format!("https://{LIBRARY_API}/info/{}", a.id),
        MAX_PAGE_BYTES,
    )?;
    // The library's type 1 is a texture.
    if info["type"].as_i64() != Some(1) {
        return Err(bad("that asset is not a material".to_string()));
    }
    let files = get_json(
        shared,
        &format!("https://{LIBRARY_API}/files/{}", a.id),
        MAX_FILES_BYTES,
    )?;
    let folder = quarantine(shared, &a.id);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(|e| io(&e))?;
    let (maps, bytes) = download(shared, &files, &folder).inspect_err(|_| {
        let _ = fs::remove_dir_all(&folder);
    })?;
    let size = published(&info);
    let id = shared.acquisitions.next_material;
    shared.acquisitions.next_material = id.saturating_add(1);
    let waiting = PendingMaterial {
        id,
        name: clean(info["name"].as_str(), MAX_NAME_CHARS),
        description: clean(info["description"].as_str(), MAX_DESCRIPTION_CHARS),
        source_url: format!("https://{LIBRARY_SITE}/a/{}", a.id),
        slug: a.id,
        maps,
        bytes,
        published: size,
        proposed: size.unwrap_or_else(|| default_size(&info)),
    };
    let out = pending_json(&waiting);
    shared.acquisitions.materials.insert(id, waiting);
    Ok(out)
}

fn quarantine(shared: &Shared, slug: &str) -> PathBuf {
    shared
        .project
        .dir()
        .join(QUARANTINE)
        .join(format!("polyhaven-{slug}"))
}
