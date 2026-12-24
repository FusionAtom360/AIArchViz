//! Material acquisition (T-514, T-574; spec 9.1, 9.6, 10.3, 10.4; DEC-51), on
//! the T-504 allowlist and per-domain approval, over the source adapters.
//!
//! - `search_materials` lists the CC0 libraries' textures and the user's own
//!   folders first, then links found on the other approved domain it was
//!   given, marked paid.
//! - `fetch_material` downloads one CC0 texture's maps into `quarantine` and
//!   returns `pending_confirmation`. It takes nothing from a paid site: the
//!   user buys those and imports the folder.
//! - `request_purchase` (in the parent) is the only way to spend, and only
//!   asks.
//!
//! A download enters the project library only through
//! [`Shared::accept_material`] or its two halves (review.rs), which no tool
//! calls: the T-511 import converts and validates every map, and the command
//! it gives still needs the user's commit. Every name and description from a
//! source is marked untrusted.

use archviz_core::{TileSize, format_length};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Plan, parse, untrusted};
use crate::access;
use crate::fit::fit;
use crate::host::Shared;
use crate::sources::{
    AmbientCg, Hit, Media, Net, PaidSite, PolyHaven, Published, SourceAdapter, SourceKind,
    is_built_in, query_of,
};
use crate::tools::{Tier, ToolSpec, schema_of};
use crate::{CliError, ErrorCode, bad};

mod review;

pub use review::{MaterialReview, PendingMaterial};

/// Poly Haven's API, which the user approves to search it.
pub const LIBRARY_API: &str = "api.polyhaven.com";
/// Where its files are served from, approved on its own to fetch.
pub const LIBRARY_DOWNLOADS: &str = "dl.polyhaven.org";
/// The credit its API terms ask for.
pub const CREDIT: &str = "Powered by Poly Haven";

/// Results the agent takes from each source, so a reply stays inside 9.8's
/// 8 KB; the Online tab shows 20 to a page.
const MAX_RESULTS: usize = 5;
/// Materials waiting for review at once.
pub(crate) const MAX_WAITING: usize = 4;

pub(crate) const SEARCH_MATERIALS: ToolSpec = ToolSpec {
    name: "search_materials",
    tier: Tier::T3,
    backed: true,
    description: "Searches for textured materials in the sources the user has approved: free CC0 libraries (api.polyhaven.com, ambientcg.com) and the user's folders first, then links on a paid site. Names, descriptions and links are marked untrusted. A source that does not answer is listed as unavailable. Downloads nothing.",
};
pub(crate) const FETCH_MATERIAL: ToolSpec = ToolSpec {
    name: "fetch_material",
    tier: Tier::T3,
    backed: true,
    description: "Downloads one CC0 material's texture maps from api.polyhaven.com or ambientcg.com into quarantine and returns pending_confirmation. The user reviews the source and confirms the tile size in the app before it enters the library.",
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

/// Plans a material tool; any other name is unknown.
pub(crate) fn material_plan(
    shared: &mut Shared,
    name: &str,
    args: Value,
) -> Result<Plan, CliError> {
    match name {
        "search_materials" => search_materials(shared, args),
        "fetch_material" => fetch_material(shared, args),
        _ => Err(bad("unknown tool".to_string())),
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SearchArgs {
    /// An approved domain: api.polyhaven.com or ambientcg.com for the free
    /// CC0 libraries, or a paid site's, whose links are then listed after
    /// the free results.
    domain: String,
    /// What to search for, for example "red brick".
    query: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FetchArgs {
    /// api.polyhaven.com or ambientcg.com, as search_materials gave.
    domain: String,
    /// The id search_materials gave.
    id: String,
}

fn size_json(published: Option<&TileSize>, proposed: Option<&TileSize>) -> Value {
    match published.or(proposed) {
        Some(size) => json!({
            "width": format_length(size.width),
            "height": format_length(size.height),
            "source": if published.is_some() { "published" } else { "proposed" },
        }),
        None => json!({"source": "none published"}),
    }
}

fn result_json(hit: &Hit, domain: Option<&str>) -> Value {
    let published = match &hit.size {
        Published::Tile(t) => *t,
        Published::Model(_) => None,
    };
    let cost = match hit.kind {
        SourceKind::Cc0Library => "free",
        SourceKind::OwnFolder => "own",
        _ => "paid",
    };
    match hit.kind {
        SourceKind::Cc0Library => json!({
            "cost": cost,
            "license": hit.license,
            "domain": domain,
            "id": hit.id,
            "name": untrusted(&hit.name),
            "description": untrusted(&hit.description),
            "tile_size": size_json(published.as_ref(), None),
        }),
        // A folder of the user's is named; its path stays with the user.
        SourceKind::OwnFolder => json!({"cost": cost, "name": untrusted(&hit.name)}),
        _ => json!({"cost": cost, "url": untrusted(&hit.id)}),
    }
}

/// `search_materials` (T3).
pub(crate) fn search_materials(shared: &mut Shared, args: Value) -> Result<Plan, CliError> {
    let a: SearchArgs = parse(args)?;
    let query = query_of(&a.query)?;
    let sources = shared.source_set();
    let domain = a.domain;
    Ok(Plan::search(move |transport, approvals, web| {
        let mut adapters: Vec<&dyn SourceAdapter> = sources
            .all()
            .filter(|s| {
                matches!(s.kind(), SourceKind::Cc0Library | SourceKind::OwnFolder)
                    && s.media().contains(&Media::Material)
            })
            .collect();
        let paid = PaidSite {
            domain: domain.clone(),
        };
        if !is_built_in(&domain) {
            adapters.push(&paid);
        }
        let allowed = approvals.allowed_domains();
        let mut net = Net::new(transport, approvals, web);
        let (mut results, mut unavailable, mut credits) = (Vec::new(), Vec::new(), Vec::new());
        for adapter in adapters {
            let search_host = adapter.hosts().into_iter().next().map(|(h, _)| h);
            if let Some(host) = &search_host
                && (!allowed.contains(&host.as_str()) || net.check(&[host]).is_err())
            {
                continue;
            }
            match adapter.search(&mut net, Media::Material, &query, 0, MAX_RESULTS) {
                Ok(found) => {
                    if !found.hits.is_empty() {
                        credits.extend(adapter.credit());
                    }
                    let domain = search_host.as_deref();
                    results.extend(found.hits.iter().map(|h| result_json(h, domain)));
                }
                Err(e) => unavailable.push(json!({
                    "source": adapter.label(),
                    "why": e.to_string(),
                })),
            }
        }
        let wanted = std::mem::take(&mut net.wanted);
        let mut out = json!({
            "results": results,
            "note": "Free CC0 results come first. fetch_material takes a free one by domain and id. An own folder is imported by the user. A paid one is bought by the user (request_purchase asks) and imported from its folder.",
        });
        if !credits.is_empty() {
            out["credit"] = json!(credits.join(", "));
        }
        if !unavailable.is_empty() {
            out["unavailable"] = json!(unavailable);
        }
        Box::new(move |shared| {
            shared.note_wanted(wanted.iter().map(String::as_str));
            // A library left out above is named, with what the user would do
            // (T-593).
            let needs = access::source_needs(shared, Some(&domain));
            access::report(shared, &mut out, &needs);
            // Own folders have no limit but this one (T-654).
            fit(
                &mut out,
                &["/results", "/unavailable"],
                "Paid links come last and go first. Search with more specific words; the Online \
                 tab in the app pages through every result.",
            );
            Ok(out)
        })
    }))
}

fn pending_json(m: &PendingMaterial) -> Value {
    let mut out = json!({
        "status": "pending_confirmation",
        "material_id": m.id,
        "license": "CC0 1.0",
        "name": untrusted(&m.name),
        "source": untrusted(&m.source_url),
        "maps": m.maps,
        "bytes": m.bytes,
        "tile_size": size_json(m.published.as_ref(), Some(&m.proposed)),
        "note": "The maps wait in quarantine. The user reviews the source and confirms the tile size in the app before the material enters the library.",
    });
    if let Some(credit) = m.credit {
        out["credit"] = json!(credit);
    }
    out
}

/// `fetch_material` (T3): into quarantine only.
pub(crate) fn fetch_material(shared: &mut Shared, args: Value) -> Result<Plan, CliError> {
    let a: FetchArgs = parse(args)?;
    // The wording of a refusal names the library asked, so there is one for
    // each.
    let libraries: [(Box<dyn SourceAdapter>, super::register::Refusal); 2] = [
        (Box::new(PolyHaven), |shared, e| {
            access::blocked(shared, Some(LIBRARY_API), e)
        }),
        (Box::new(AmbientCg), |shared, e| {
            access::blocked(shared, Some("ambientcg.com"), e)
        }),
    ];
    let (adapter, refusal) = libraries
        .into_iter()
        .find(|(s, _)| {
            s.hosts()
                .first()
                .is_some_and(|(h, _)| h.eq_ignore_ascii_case(&a.domain))
        })
        .ok_or_else(|| {
            bad("only the CC0 libraries at api.polyhaven.com and ambientcg.com are fetched; the user buys a paid material and imports its folder".to_string())
        })?;
    shared.plan_download(adapter, Media::Material, a.id, refusal, |shared, id| {
        let waiting = shared
            .pending_materials()
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| CliError::new(ErrorCode::Io, "the download is gone".to_string()))?;
        Ok(pending_json(&waiting))
    })
}
