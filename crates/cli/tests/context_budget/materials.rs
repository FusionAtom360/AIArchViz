//! The material tools' part of the context budget test (T-514): a library
//! that answers with as much as it can, and the two calls on it.

use archviz_cli::acquire::Hop;
use archviz_cli::host::Shared;
use serde_json::{Value, json};

use super::bounded;

/// The library's replies and the maps: long names, many results, tiny images.
pub fn reply(url: &str) -> Option<Hop> {
    let slug = |n: usize| format!("{}{n}", "s".repeat(78));
    let long = "\"𝔫\" ".repeat(5000);
    let body = if url.contains("polyhaven.com/assets?") {
        let text = "\"p\" 𝔭".repeat(500);
        let info = json!({"name": text, "description": text, "tags": ["p".repeat(100)],
                          "dimensions": [999_999, 999_999]});
        let catalog: serde_json::Map<String, Value> =
            (0..50).map(|n| (slug(n), info.clone())).collect();
        Value::Object(catalog).to_string().into_bytes()
    } else if url.contains("polyhaven.com/info/") {
        json!({"type": 1, "name": long, "description": long, "dimensions": [999_999, 999_999]})
            .to_string()
            .into_bytes()
    } else if url.contains("polyhaven.com/files/") {
        let map = json!({"4k": {"jpg": {"url": "https://dl.polyhaven.org/a.jpg"}}});
        json!({"Diffuse": map, "nor_gl": map, "Rough": map, "AO": map, "Metal": map})
            .to_string()
            .into_bytes()
    } else if url.starts_with("https://paid.example/") {
        (0..300)
            .map(|n| format!("<a href=\"/{}{n}\">y</a>", "p".repeat(250)))
            .collect::<String>()
            .into_bytes()
    } else if url.ends_with(".jpg") {
        vec![0xFF, 0xD8, 0xFF, 0xE0]
    } else {
        return None;
    };
    Some(Hop {
        status: 200,
        location: None,
        // Only the paid site's page is read as one.
        content_type: "text/html".to_string(),
        body,
    })
}

/// Searches with five free and five paid results, each as long as it may be.
pub fn search(shared: &mut Shared, name: &str) {
    for domain in ["api.polyhaven.com", "dl.polyhaven.org", "paid.example"] {
        shared
            .allow_domain(domain)
            .and_then(|()| shared.approve_domain(domain))
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    let args = json!({"domain": "paid.example", "query": "p".repeat(100)});
    let out = bounded(shared, name, args);
    assert_eq!(out["results"].as_array().map(Vec::len), Some(10));
}

pub fn fetch(shared: &mut Shared, name: &str) {
    let args = json!({"domain": "api.polyhaven.com", "id": "s".repeat(80)});
    let out = bounded(shared, name, args);
    assert_eq!(out["status"], "pending_confirmation");
}
