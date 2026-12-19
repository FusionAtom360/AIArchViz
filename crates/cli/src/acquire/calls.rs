use super::*;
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

pub(super) fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, CliError> {
    serde_json::from_value(args).map_err(|e| bad(format!("invalid arguments: {e}")))
}

pub(super) fn untrusted(s: &str) -> Value {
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
