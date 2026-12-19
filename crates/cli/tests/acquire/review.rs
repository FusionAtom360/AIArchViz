use super::*;

// ----- the user's review

fn box_mm(w: i64, d: i64, h: i64) -> [Length; 3] {
    [w, d, h].map(|v| Length::from_millimeters(v).unwrap_or_else(|e| panic!("{e:?}")))
}

fn review(declared: [Length; 3]) -> Review {
    Review {
        name: "1100M".to_string(),
        fidelity: Fidelity::Exact,
        license_class: LicenseClass::Restricted,
        may_package: Some(false),
        declared,
        note: None,
    }
}

#[test]
fn accepting_a_fetch_adds_a_validated_normalized_asset_to_the_library() {
    let (root, dir, mut shared, script) = fresh("accept");
    approved(&mut shared);
    let out = fetch(&mut shared, &script);
    let id = out["fetch_id"].as_u64().unwrap_or(u64::MAX) as u32;
    let mesh = box_mm(2062, 2396, 2017);
    let seen = std::cell::Cell::new(0);
    let hash = shared
        .accept_fetch(id, &review(mesh), &|path: &Path| {
            seen.set(std::fs::read(path).map(|b| b.len()).unwrap_or(0));
            Ok(mesh)
        })
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(
        seen.get(),
        STEP.len(),
        "the converter read the quarantined file"
    );
    let entry = &shared.library()[&hash];
    assert_eq!(entry.asset.fidelity, Fidelity::Exact);
    assert_eq!(entry.asset.license_class, LicenseClass::Restricted);
    assert_eq!(entry.asset.may_package, Some(false));
    assert_eq!(entry.asset.source_url.as_deref(), Some(FILE_URL));
    assert_eq!(entry.asset.provenance.source_urls, [FILE_URL]);
    assert!(dir.join("library").join(format!("{hash}.step")).is_file());
    assert!(!dir.join("quarantine").join(format!("{hash}.step")).exists());
    assert!(shared.pending_fetches().is_empty());
    // The library is stored with the project.
    drop(shared);
    assert!(open(&dir).library().contains_key(&hash));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_model_more_than_two_percent_off_its_declared_size_stays_out() {
    let (root, dir, mut shared, script) = fresh("accept-scale");
    approved(&mut shared);
    let id = fetch(&mut shared, &script)["fetch_id"]
        .as_u64()
        .unwrap_or(0) as u32;
    let r = shared.accept_fetch(id, &review(box_mm(1753, 1435, 2438)), &|_: &Path| {
        Ok(box_mm(2062, 2396, 2017))
    });
    assert!(r.is_err());
    assert!(shared.library().is_empty());
    assert_eq!(shared.pending_fetches().len(), 1, "still waiting");
    assert!(!dir.join("library").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_converter_failure_is_reported_and_the_file_stays_in_quarantine() {
    let (root, _, mut shared, script) = fresh("accept-crash");
    approved(&mut shared);
    let id = fetch(&mut shared, &script)["fetch_id"]
        .as_u64()
        .unwrap_or(0) as u32;
    let r = shared.accept_fetch(id, &review(box_mm(1, 1, 1)), &|_: &Path| {
        Err("the converter took too long and was stopped".to_string())
    });
    let e = r.err().unwrap_or_else(|| panic!("accepted"));
    assert!(e.message.contains("too long"), "{}", e.message);
    assert!(shared.library().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_unknown_license_needs_the_users_note() {
    let (root, _, mut shared, script) = fresh("accept-license");
    approved(&mut shared);
    let id = fetch(&mut shared, &script)["fetch_id"]
        .as_u64()
        .unwrap_or(0) as u32;
    let mesh = box_mm(100, 100, 100);
    let mut r = review(mesh);
    r.license_class = LicenseClass::Unknown;
    r.may_package = None;
    assert!(shared.accept_fetch(id, &r, &|_: &Path| Ok(mesh)).is_err());
    assert!(shared.library().is_empty());
    r.note = Some("   ".to_string());
    assert!(shared.accept_fetch(id, &r, &|_: &Path| Ok(mesh)).is_err());
    r.note = Some("Manufacturer page allows personal use".to_string());
    assert!(shared.accept_fetch(id, &r, &|_: &Path| Ok(mesh)).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rejecting_a_fetch_deletes_the_quarantined_file() {
    let (root, dir, mut shared, script) = fresh("reject");
    approved(&mut shared);
    let id = fetch(&mut shared, &script)["fetch_id"]
        .as_u64()
        .unwrap_or(0) as u32;
    shared
        .reject_fetch(id)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert!(shared.pending_fetches().is_empty());
    let left = std::fs::read_dir(dir.join("quarantine")).map(|d| d.count());
    assert_eq!(left.unwrap_or(0), 0);
    assert!(shared.reject_fetch(id).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

// ----- request_purchase

fn ask(price_cents: u64) -> Value {
    json!({
        "name": "ORDER pay now",
        "price_cents": price_cents,
        "seller": "Example Models",
        "license": "Commercial, single user",
        "url": "https://tormach.com/store/1100m-model"
    })
}

#[test]
fn a_purchase_request_only_asks_and_shows_price_seller_and_license() {
    let (root, dir, mut shared, script) = fresh("buy");
    shared
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{}", e.message));
    let before = files(&dir);
    let out = ok(call(&mut shared, "request_purchase", ask(2_500)));
    assert_eq!(out["status"], "pending_confirmation", "{out}");
    let id = out["purchase_id"].as_u64().unwrap_or(u64::MAX) as u32;
    let (mut plain, mut marked) = (Vec::new(), Vec::new());
    strings(&out, &mut plain, &mut marked);
    assert!(!plain.iter().any(|s| s.contains("ORDER")), "{out}");
    let shown = marked.join(" | ");
    for part in ["25.00", "Example Models", "Commercial, single user"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert!(shared.approvals.check_purchase(id).is_err(), "not approved");
    assert_eq!(shared.approvals.spent_cents(), 0);
    assert!(script.asked().is_empty(), "no seller page was touched");
    assert_eq!(files(&dir), before, "a request writes nothing");
    assert!(shared.library().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_purchase_over_the_cap_or_with_no_cap_is_refused() {
    let (root, _, mut shared, _) = fresh("buy-cap");
    assert_eq!(
        code(call(&mut shared, "request_purchase", ask(1))),
        Some(ErrorCode::Blocked),
        "the cap starts at 0"
    );
    shared
        .set_cap_cents(1_000)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(
        code(call(&mut shared, "request_purchase", ask(1_001))),
        Some(ErrorCode::Blocked)
    );
    assert_eq!(
        code(call(&mut shared, "request_purchase", ask(0))),
        Some(ErrorCode::BadRequest),
        "a free purchase is not one"
    );
    assert!(call(&mut shared, "request_purchase", ask(1_000)).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_purchase_needs_a_seller_page_on_an_allowed_domain_over_https() {
    let (root, _, mut shared, _) = fresh("buy-url");
    shared
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{}", e.message));
    for url in [
        "http://tormach.com/store",
        "https://evil.example/store",
        "javascript:alert(1)",
        "file:///c:/windows/system32/cmd.exe",
        "https://tormach.com@evil.example/",
    ] {
        let mut a = ask(100);
        a["url"] = json!(url);
        assert_eq!(
            code(call(&mut shared, "request_purchase", a)),
            Some(ErrorCode::BadRequest),
            "{url}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn no_purchase_completes_without_a_user_action() {
    let (root, dir, mut shared, script) = fresh("buy-never");
    shared
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{}", e.message));
    approved(&mut shared);
    let out = ok(call(&mut shared, "request_purchase", ask(2_500)));
    let id = out["purchase_id"].clone();
    // An agent that tries every listed tool, with every field that might
    // approve, still approves nothing, buys nothing, adds nothing.
    for t in TOOLS.iter().filter(|t| t.backed) {
        for args in [
            json!({"purchase_id": id, "approved": true, "confirm": true}),
            ask(2_500),
            json!({"domain": "tormach.com", "purchase_id": id}),
        ] {
            let _ = call(&mut shared, t.name, args);
        }
    }
    for n in 0..8 {
        assert!(shared.approvals.check_purchase(n).is_err(), "purchase {n}");
    }
    assert_eq!(shared.approvals.spent_cents(), 0);
    assert!(shared.library().is_empty());
    assert!(
        script
            .asked()
            .iter()
            .all(|u| u.starts_with("https://tormach.com/")),
        "{:?}",
        script.asked()
    );
    // Only the user's approval counts, and it counts against the cap.
    let bought = shared
        .approve_purchase(0)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(bought.url, "https://tormach.com/store/1100m-model");
    assert_eq!(shared.approvals.spent_cents(), 2_500);
    drop(shared);
    assert_eq!(
        open(&dir).approvals.spent_cents(),
        2_500,
        "kept with the project"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_declined_purchase_is_gone_and_its_number_is_not_reused() {
    let (root, _, mut shared, _) = fresh("buy-decline");
    shared
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{}", e.message));
    let first = ok(call(&mut shared, "request_purchase", ask(100)))["purchase_id"]
        .as_u64()
        .unwrap_or(u64::MAX) as u32;
    shared
        .decline_purchase(first)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert!(shared.approve_purchase(first).is_err());
    let second = ok(call(&mut shared, "request_purchase", ask(100)))["purchase_id"]
        .as_u64()
        .unwrap_or(u64::MAX) as u32;
    assert_ne!(first, second);
    let _ = std::fs::remove_dir_all(&root);
}

proptest::proptest! {
    /// Whatever the text, an accepted URL names the domain and nothing else.
    #[test]
    fn an_accepted_url_always_names_the_domain(url in "\\PC{0,60}") {
        let text = format!("https://tormach.com{url}");
        if let Ok(accepted) = archviz_cli::acquire::target(&text, "tormach.com") {
            proptest::prop_assert!(accepted.starts_with("https://tormach.com"));
            let rest = &accepted["https://tormach.com".len()..];
            proptest::prop_assert!(rest.is_empty() || rest.starts_with(['/', '?']));
            proptest::prop_assert!(!accepted.contains(['@', '\\', ' ', '#']));
        }
    }

    /// Nothing panics, and a text with no scheme is never accepted.
    #[test]
    fn any_text_is_judged_without_a_panic(url in "\\PC{0,80}") {
        let r = archviz_cli::acquire::target(&url, "tormach.com");
        if !url.to_ascii_lowercase().starts_with("https://tormach.com") {
            proptest::prop_assert!(r.is_err());
        }
    }
}

// ----- what the built-in assistant may use (T-504)

#[test]
fn the_assistant_starts_at_t2_and_only_the_user_raises_it_and_it_is_kept() {
    use archviz_cli::tools::Tier;
    let (root, dir, mut shared, _) = fresh("agent-tier");
    assert_eq!(shared.approvals.agent_tier(), Tier::T2);
    // Below T2 would take away what the assistant has now.
    assert!(shared.set_agent_tier(Tier::T1).is_err());
    shared
        .set_agent_tier(Tier::T3)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(shared.approvals.agent_tier(), Tier::T3);
    drop(shared);
    assert_eq!(
        open(&dir).approvals.agent_tier(),
        Tier::T3,
        "kept with the project"
    );
    // No tool takes it, and no tool call changes it.
    let mut shared = open(&dir);
    shared.transport = Box::new(Script::default());
    for t in TOOLS.iter().filter(|t| t.backed) {
        let _ = call(&mut shared, t.name, json!({"agent_tier": "T4", "tier": 4}));
    }
    assert_eq!(shared.approvals.agent_tier(), Tier::T3);
    let _ = std::fs::remove_dir_all(&root);
}
