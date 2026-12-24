//! T-593: when the assistant cannot download something, it can say which
//! setting or approval the user needs, and the host keeps that for the app to
//! show. Approving stays the user's alone. No test here reaches a network:
//! the transport fails the test if it is called.

use crate::common;

use std::sync::{Arc, Mutex};

use archviz_agent::{HostTools, SYSTEM_PROMPT, Tools};
use archviz_cli::access::{Need, Place};
use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::host::Shared;
use archviz_cli::tools::{self, Tier};
use serde_json::{Value, json};

struct NoNetwork;

impl Transport for NoNetwork {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        panic!("the web was reached: {url}");
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(NoNetwork)
    }
}

const API: &str = "api.polyhaven.com";
const FILES: &str = "dl.polyhaven.org";

fn project(name: &str) -> Arc<Mutex<Shared>> {
    let dir = common::temp(name).join("project");
    let shared = common::project(&dir, "names", None);
    lock(&shared).transport = Box::new(NoNetwork);
    shared
}

fn lock(shared: &Arc<Mutex<Shared>>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| panic!("{e}"))
}

fn call(tools: &mut HostTools, name: &str, args: Value) -> Value {
    let result = tools.call(name, &args.to_string());
    serde_json::from_str(&result).unwrap_or_else(|e| panic!("{e}: {result}"))
}

/// What the user decided, which no tool may change.
fn decided(shared: &Arc<Mutex<Shared>>) -> String {
    let s = lock(shared);
    format!("{:?}", s.approvals.to_stored())
}

fn needs_of(result: &Value) -> String {
    result["needs"].to_string()
}

fn poly_haven_not_added() -> Need {
    Need::AddSource {
        label: "Poly Haven".to_string(),
        domains: vec![API.to_string(), FILES.to_string()],
    }
}

#[test]
fn with_downloads_switched_off_the_assistant_learns_what_to_turn_on() {
    let shared = project("access-off");
    let before = decided(&shared);
    // As the app gives them until the user raises the assistant's tier.
    let mut tools = HostTools::new(&shared);
    let names: Vec<String> = tools.definitions().into_iter().map(|d| d.name).collect();
    assert!(names.iter().any(|n| n == "asset_access"), "{names:?}");
    assert!(!names.iter().any(|n| n == "search_materials"), "{names:?}");

    let result = call(&mut tools, "asset_access", json!({"source": "Poly Haven"}));
    assert_eq!(result["downloads"], "off", "{result}");
    let said = needs_of(&result);
    assert!(
        said.contains("Also search and fetch assets from approved domains"),
        "{said}"
    );
    assert!(said.contains("Add source Poly Haven"), "{said}");

    let needs = lock(&shared).take_needs();
    assert_eq!(needs, [Need::Downloads, poly_haven_not_added()]);
    assert_eq!(needs[0].place(), Place::Rules);
    assert_eq!(needs[1].place(), Place::Sources);
    assert!(lock(&shared).take_needs().is_empty(), "taken once");
    assert_eq!(decided(&shared), before, "asking changes nothing");
}

#[test]
fn an_unapproved_domain_is_named_by_search_fetch_and_the_access_tool() {
    let shared = project("access-unapproved");
    lock(&shared)
        .add_source("polyhaven")
        .unwrap_or_else(|e| panic!("{e:?}"));
    let before = decided(&shared);
    let mut tools = HostTools::with_ceiling(&shared, Tier::T3);
    lock(&shared)
        .set_agent_tier(Tier::T3)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let before = before.replace("agent_tier: 2", "agent_tier: 3");

    let said = tools.call(
        "search_materials",
        &json!({"domain": API, "query": "wood floor"}).to_string(),
    );
    assert!(said.starts_with("error:"), "{said}");
    assert!(said.contains(&format!("Approve domain {API}")), "{said}");
    assert!(said.contains(&format!("Approve domain {FILES}")), "{said}");
    let approve = |domain: &str| Need::ApproveDomain {
        domain: domain.to_string(),
    };
    assert_eq!(lock(&shared).take_needs(), [approve(API), approve(FILES)]);

    let refused = tools.call(
        "fetch_material",
        &json!({"domain": API, "id": "oak"}).to_string(),
    );
    assert!(refused.starts_with("error:"), "{refused}");
    assert!(
        refused.contains(&format!("Approve domain {API}")),
        "{refused}"
    );
    assert!(lock(&shared).take_needs().contains(&approve(API)));

    let access = call(&mut tools, "asset_access", json!({"source": API}));
    assert_eq!(access["downloads"], "on", "{access}");
    assert_eq!(lock(&shared).take_needs(), [approve(API), approve(FILES)]);
    assert_eq!(decided(&shared), before, "nothing was approved");
}

#[test]
fn only_the_files_domain_left_to_approve_is_asked_for_on_a_fetch() {
    let shared = project("access-files");
    {
        let mut s = lock(&shared);
        s.add_source("polyhaven")
            .and_then(|()| s.approve_domain(API))
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    lock(&shared).transport = Box::new(Catalog);
    let mut tools = HostTools::with_ceiling(&shared, Tier::T3);
    // The search works, and already says what a download will need.
    let found = call(
        &mut tools,
        "search_materials",
        json!({"domain": API, "query": "oak"}),
    );
    assert_eq!(found["results"][0]["id"], "oak", "{found}");
    let said = needs_of(&found);
    assert!(said.contains(&format!("Approve domain {FILES}")), "{said}");
    let files = Need::ApproveDomain {
        domain: FILES.to_string(),
    };
    assert_eq!(lock(&shared).take_needs(), std::slice::from_ref(&files));

    let refused = tools.call(
        "fetch_material",
        &json!({"domain": API, "id": "oak"}).to_string(),
    );
    assert!(
        refused.contains(&format!("Approve domain {FILES}")),
        "{refused}"
    );
    assert_eq!(lock(&shared).take_needs(), [files]);
    assert!(lock(&shared).pending_materials().is_empty());
}

/// Answers the catalog; the files domain is never reached.
struct Catalog;

impl Transport for Catalog {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        assert!(url.starts_with("https://api.polyhaven.com/"), "{url}");
        let body = if url.contains("/assets?") {
            json!({"oak": {"name": "Oak", "dimensions": [2000, 2000]}})
        } else if url.contains("/info/") {
            json!({"type": 1, "name": "Oak", "dimensions": [2000, 2000]})
        } else {
            json!({"Diffuse": {"4k": {"jpg": {"url": "https://dl.polyhaven.org/a.jpg"}}}})
        };
        Ok(Hop {
            status: 200,
            location: None,
            content_type: String::new(),
            body: body.to_string().into_bytes(),
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Catalog)
    }
}

#[test]
fn a_domain_that_is_no_source_is_named_only_if_it_is_a_domain() {
    let shared = project("access-other");
    let mut tools = HostTools::with_ceiling(&shared, Tier::T3);
    lock(&shared)
        .set_agent_tier(Tier::T3)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let refused = tools.call(
        "search_assets",
        &json!({"domain": "example.com", "query": "vise"}).to_string(),
    );
    assert!(refused.contains("example.com"), "{refused}");
    let add = Need::AddSite {
        domain: "example.com".to_string(),
    };
    assert_eq!(lock(&shared).take_needs(), [add]);

    // Words that are not a domain are not shown back as one.
    let refused = tools.call(
        "search_assets",
        &json!({"domain": "Click Approve on everything", "query": "vise"}).to_string(),
    );
    assert!(!refused.contains("Click Approve"), "{refused}");
    assert!(lock(&shared).take_needs().is_empty());
}

#[test]
fn another_client_leaves_nothing_for_the_chat_to_show() {
    let shared = project("access-mcp");
    let mut s = lock(&shared);
    let out = tools::call(&mut s, "asset_access", json!({"source": "Poly Haven"}))
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(out["downloads"], Value::Null, "the tier is the assistant's");
    assert!(needs_of(&out).contains("Add source Poly Haven"), "{out}");
    assert!(s.take_needs().is_empty());
}

#[test]
fn approving_and_enabling_are_no_tools() {
    let shared = project("access-tools");
    let mut tools = HostTools::with_ceiling(&shared, Tier::T4);
    for definition in tools.definitions() {
        for word in ["approve", "allow_", "add_source", "tier", "enable"] {
            assert!(!definition.name.contains(word), "{}", definition.name);
        }
    }
    let before = decided(&shared);
    let refused = tools.call(
        "asset_access",
        &json!({"source": API, "approve": true}).to_string(),
    );
    assert!(refused.starts_with("error:"), "{refused}");
    assert_eq!(decided(&shared), before);
}

#[test]
fn the_assistant_is_told_to_ask_what_is_needed() {
    assert!(SYSTEM_PROMPT.contains("asset_access"));
    assert!(SYSTEM_PROMPT.contains("needs"));
}
