use super::*;
use crate::fit::fit;
use crate::sources::{Maker, Media, Net, Reply};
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

pub(crate) fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, CliError> {
    serde_json::from_value(args).map_err(|e| bad(format!("invalid arguments: {e}")))
}

pub(super) fn untrusted(s: &str) -> Value {
    json!({"untrusted": s})
}

/// `search_assets` (T3).
pub(crate) fn search_assets(args: Value) -> Result<Plan, CliError> {
    let a: SearchArgs = parse(args)?;
    if a.domain.eq_ignore_ascii_case(super::LIBRARY_API) {
        let query = a.query.as_deref().ok_or_else(|| {
            bad("give a query: the library is searched, not read by page".to_string())
        })?;
        return super::models::search_models(query);
    }
    let url = match (&a.page_url, &a.query) {
        (Some(url), _) => url.clone(),
        (None, Some(q)) if !q.trim().is_empty() && q.chars().count() <= 200 => {
            let query = crate::sources::encode_query(q.trim());
            format!("https://{}/search?q={query}", a.domain)
        }
        _ => return Err(bad("give a page_url or a query".to_string())),
    };
    let page_url = target(&url, &a.domain)?;
    Ok(Plan::search(move |transport, approvals, web| {
        let mut net = Net::new(transport, approvals, web);
        let reply = net.get(&[&a.domain], &page_url, MAX_PAGE_BYTES, true);
        // An answer that cannot be read is not kept.
        if reply.as_ref().is_ok_and(|r| !is_text(&r.content_type)) {
            web.forget(&page_url);
        }
        Box::new(move |_| page_result(reply?, &a.domain, &page_url))
    }))
}

fn page_result(reply: Reply, domain: &str, page_url: &str) -> Result<Value, CliError> {
    if !is_text(&reply.content_type) {
        return Err(FetchError::WrongType("the page is not text".to_string()).into());
    }
    let html = String::from_utf8_lossy(&reply.body);
    let page = read_page(&html, page_url, domain);
    let mut out = json!({
        "page_url": page_url,
        "title": page.title.as_deref().map(untrusted),
        "candidates": page.candidates.iter().map(|u| json!({
            "url": untrusted(u),
            "file_type": "step",
        })).collect::<Vec<_>>(),
        "quotes": page.quotes.iter().map(|q| untrusted(q)).collect::<Vec<_>>(),
        "dropped": page.dropped,
        "note": "Candidates are the page's own links. Nothing is downloaded until fetch_asset, and nothing enters the library until the user reviews it in the app.",
    });
    fit(
        &mut out,
        &["/candidates", "/quotes"],
        "Only the first of the page's links and lines are listed. Name a page_url about one \
         item to see the rest.",
    );
    Ok(out)
}

pub(crate) fn looks_like_step(body: &[u8]) -> bool {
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
pub(crate) fn fetch_asset(shared: &mut Shared, args: Value) -> Result<Plan, CliError> {
    let a: FetchArgs = parse(args)?;
    if a.domain.eq_ignore_ascii_case(super::LIBRARY_API) {
        return super::models::fetch_model(shared, &a.url);
    }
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
    let maker = Box::new(Maker { domain: a.domain });
    shared.plan_download(
        maker,
        Media::Model,
        url,
        |_, e| e,
        |shared, id| {
            shared
                .pending_fetches()
                .into_iter()
                .find(|f| f.id == id)
                .map(|f| pending_fetch_json(&f))
                .ok_or_else(|| not_found("download"))
        },
    )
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
