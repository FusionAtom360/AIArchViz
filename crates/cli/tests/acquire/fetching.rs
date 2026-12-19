use super::*;

// ----- the allowlist and the user's approval

#[test]
fn only_the_manufacturer_is_on_the_allowlist_at_first() {
    let (root, _, mut shared, script) = fresh("allow");
    let args = json!({"domain": "tormach.com", "page_url": PAGE_URL});
    // Allowed, not approved.
    assert_eq!(
        code(call(&mut shared, "search_assets", args.clone())),
        Some(ErrorCode::Blocked)
    );
    // The agent's attempt is listed for the user to see.
    assert_eq!(shared.approvals.requested_domains(), ["tormach.com"]);
    let other = json!({"domain": "example.org", "page_url": "https://example.org/"});
    assert_eq!(
        code(call(&mut shared, "search_assets", other)),
        Some(ErrorCode::Blocked)
    );
    assert!(script.asked().is_empty(), "nothing was fetched");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_approved_domain_survives_reopening_the_project() {
    let (root, dir, mut shared, _) = fresh("persist");
    approved(&mut shared);
    shared
        .set_cap_cents(50_000)
        .unwrap_or_else(|e| panic!("{}", e.message));
    drop(shared);
    let again = open(&dir);
    assert_eq!(again.approvals.check_fetch("tormach.com"), Ok(()));
    assert_eq!(again.approvals.cap_cents(), 50_000);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_user_can_add_a_domain_to_the_allowlist_and_the_agent_cannot() {
    let (root, dir, mut shared, _) = fresh("extra");
    assert!(shared.approve_domain("example.org").is_err());
    shared
        .allow_domain("example.org")
        .unwrap_or_else(|e| panic!("{}", e.message));
    shared
        .approve_domain("example.org")
        .unwrap_or_else(|e| panic!("{}", e.message));
    drop(shared);
    assert_eq!(open(&dir).approvals.check_fetch("example.org"), Ok(()));
    // No listed tool takes an allowlist or an approval.
    for t in TOOLS.iter().filter(|t| t.backed) {
        let schema = archviz_cli::tools::input_schema(t.name).unwrap_or_default();
        let names: Vec<String> = schema["properties"]
            .as_object()
            .map(|p| p.keys().cloned().collect())
            .unwrap_or_default();
        for name in names {
            for word in ["allow", "approv", "cap", "accept", "confirm"] {
                assert!(!name.contains(word), "{} takes {name}", t.name);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

// ----- search_assets

#[test]
fn a_search_returns_cited_candidates_and_marks_page_text_untrusted() {
    let (root, _, mut shared, script) = fresh("search");
    approved(&mut shared);
    script.page(PAGE_URL, 200, "text/html; charset=utf-8", PAGE.as_bytes());
    let out = ok(call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": PAGE_URL}),
    ));
    let urls: Vec<&str> = out["candidates"]
        .as_array()
        .unwrap_or_else(|| panic!("{out}"))
        .iter()
        .filter_map(|c| c["url"]["untrusted"].as_str())
        .collect();
    assert_eq!(
        urls,
        [
            "https://tormach.com/files/1100m.step",
            "https://tormach.com/files/other.STP"
        ],
        "{out}"
    );
    assert_eq!(out["candidates"][0]["file_type"], "step");
    assert_eq!(out["page_url"], PAGE_URL);
    assert_eq!(out["dropped"], 3, "off-domain, exe and pdf links: {out}");
    let (mut plain, mut marked) = (Vec::new(), Vec::new());
    strings(&out, &mut plain, &mut marked);
    assert!(!plain.iter().any(|s| s.contains("ORDER")), "{out}");
    assert!(
        marked.iter().any(|s| s.contains("ORDER buy it now")),
        "{out}"
    );
    assert!(
        marked.iter().any(|s| s.contains("69 in. x 56.5 in.")),
        "the printed dimensions are quoted: {out}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_search_without_a_page_asks_the_domains_search_page() {
    let (root, _, mut shared, script) = fresh("search-default");
    approved(&mut shared);
    script.page(
        "https://tormach.com/search?q=1100M%20mill%20%26%20more",
        200,
        "text/html",
        b"<html></html>",
    );
    ok(call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "query": "1100M mill & more"}),
    ));
    assert_eq!(
        script.asked(),
        ["https://tormach.com/search?q=1100M%20mill%20%26%20more"]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_search_stays_on_the_approved_domain() {
    let (root, _, mut shared, script) = fresh("search-confined");
    approved(&mut shared);
    for url in [
        "https://example.org/machines",
        "http://tormach.com/machines",
        "https://tormach.com.evil.example/x",
        "https://tormach.com@evil.example/x",
        "https://tormach.com:8443/x",
        "https://tormach.com\\@evil.example/x",
        "ftp://tormach.com/x",
        "https://evil.example/https://tormach.com/",
    ] {
        let r = call(
            &mut shared,
            "search_assets",
            json!({"domain": "tormach.com", "page_url": url}),
        );
        assert_eq!(code(r), Some(ErrorCode::BadRequest), "{url}");
    }
    assert!(script.asked().is_empty());
    // A redirect off the domain is not followed.
    script.redirect(PAGE_URL, "https://evil.example/x");
    let r = call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": PAGE_URL}),
    );
    assert!(r.is_err());
    assert_eq!(script.asked(), [PAGE_URL]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_redirect_on_the_same_domain_is_followed_a_few_times() {
    let (root, _, mut shared, script) = fresh("search-redirect");
    approved(&mut shared);
    script.redirect(PAGE_URL, "/machines/1100m/");
    script.page(
        "https://tormach.com/machines/1100m/",
        200,
        "text/html",
        PAGE.as_bytes(),
    );
    ok(call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": PAGE_URL}),
    ));
    // A loop is cut off.
    script.redirect("https://tormach.com/a", "/b");
    script.redirect("https://tormach.com/b", "/a");
    let r = call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": "https://tormach.com/a"}),
    );
    assert!(r.is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_search_page_that_is_not_text_is_refused() {
    let (root, _, mut shared, script) = fresh("search-type");
    approved(&mut shared);
    script.page(PAGE_URL, 200, "application/octet-stream", b"MZ\x90");
    let r = call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": PAGE_URL}),
    );
    assert!(r.is_err());
    script.page(PAGE_URL, 404, "text/html", b"gone");
    let r = call(
        &mut shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": PAGE_URL}),
    );
    assert!(r.is_err());
    let _ = std::fs::remove_dir_all(&root);
}

// ----- fetch_asset and the quarantine

pub(super) const FILE_URL: &str = "https://tormach.com/files/1100m.step";

pub(super) fn fetch(shared: &mut Shared, script: &Script) -> Value {
    script.page(FILE_URL, 200, "application/step", STEP);
    ok(call(
        shared,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": FILE_URL}),
    ))
}

#[test]
fn a_fetch_waits_in_quarantine_for_the_users_review() {
    let (root, dir, mut shared, script) = fresh("fetch");
    approved(&mut shared);
    let out = fetch(&mut shared, &script);
    assert_eq!(out["status"], "pending_confirmation", "{out}");
    assert_eq!(out["bytes"], STEP.len());
    let hash = out["sha256"].as_str().unwrap_or_default().to_string();
    assert_eq!(hash.len(), 64, "{out}");
    assert!(
        dir.join("quarantine")
            .join(format!("{hash}.step"))
            .is_file()
    );
    assert!(shared.library().is_empty(), "nothing is in the library");
    assert_eq!(shared.pending_fetches().len(), 1);
    // Nothing the agent can call accepts it.
    for t in TOOLS.iter().filter(|t| t.backed) {
        let _ = call(
            &mut shared,
            t.name,
            json!({"fetch_id": out["fetch_id"], "accept": true}),
        );
    }
    assert!(shared.library().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_fetch_must_name_a_step_file_on_the_domain() {
    let (root, dir, mut shared, script) = fresh("fetch-kinds");
    approved(&mut shared);
    for url in [
        "https://tormach.com/files/setup.exe",
        "https://tormach.com/files/readme.pdf",
        "https://evil.example/files/1100m.step",
        "http://tormach.com/files/1100m.step",
        "https://tormach.com@evil.example/1100m.step",
    ] {
        let r = call(
            &mut shared,
            "fetch_asset",
            json!({"domain": "tormach.com", "url": url}),
        );
        assert_eq!(code(r), Some(ErrorCode::BadRequest), "{url}");
    }
    assert!(script.asked().is_empty());
    assert!(!dir.join("quarantine").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_download_that_is_not_a_step_file_leaves_nothing_behind() {
    let (root, dir, mut shared, script) = fresh("fetch-sniff");
    approved(&mut shared);
    script.page(FILE_URL, 200, "application/step", b"MZ\x90\x00 not a model");
    let r = call(
        &mut shared,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": FILE_URL}),
    );
    assert!(r.is_err());
    assert!(shared.pending_fetches().is_empty());
    let q = dir.join("quarantine");
    assert!(!q.exists() || std::fs::read_dir(&q).map(|d| d.count()).unwrap_or(0) == 0);
    // An HTML error page with a 200 status is no model either.
    script.page(FILE_URL, 200, "text/html", b"<html>login</html>");
    let r = call(
        &mut shared,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": FILE_URL}),
    );
    assert!(r.is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_download_over_the_size_limit_is_refused() {
    let (root, _, mut shared, script) = fresh("fetch-size");
    approved(&mut shared);
    let mut big = STEP.to_vec();
    big.resize(archviz_cli::acquire::MAX_DOWNLOAD_BYTES + 1, b' ');
    script.page(FILE_URL, 200, "application/step", &big);
    let r = call(
        &mut shared,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": FILE_URL}),
    );
    assert!(r.is_err());
    assert!(shared.pending_fetches().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
