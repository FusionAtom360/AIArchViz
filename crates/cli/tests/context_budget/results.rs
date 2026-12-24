//! T-654 (spec 9.8, REVIEW-5 H-7): results that were over the bound, fitted
//! by cutting whole entries, saying how many and how to see more.

use std::path::PathBuf;

use archviz_cli::host::Shared;
use archviz_core::AutoCommit;
use serde_json::{Value, json};

use super::*;

/// How many of `list` the result holds, and how many it says were left out.
fn kept_and_left(out: &Value, list: &Value, name: &str) -> (usize, u64) {
    let kept = list.as_array().map_or(0, Vec::len);
    (kept, out["left_out"][name].as_u64().unwrap_or(0))
}

fn approve(shared: &mut Shared, domain: &str) {
    shared
        .allow_domain(domain)
        .and_then(|()| shared.approve_domain(domain))
        .unwrap_or_else(|e| panic!("{e:?}"));
}

/// `count` added folders, each holding one material file, `file`.
pub fn folders(shared: &mut Shared, tag: &str, count: usize, name: &str, file: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("archviz-own-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for n in 0..count {
        let folder = root.join(format!("{n:02} {name}"));
        std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(folder.join(file), [0xFF, 0xD8, 0xFF, 0xE0])
            .unwrap_or_else(|e| panic!("{e}"));
        shared
            .add_folder(&folder)
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    root
}

#[test]
fn a_page_of_four_byte_characters_is_cut_to_the_bound() {
    let (dir, mut shared) = big_project("page");
    shared.transport = Box::new(Hostile);
    approve(&mut shared, "tormach.com");
    let args = json!({"domain": "tormach.com", "query": "mill"});
    let out = bounded(&mut shared, "search_assets", args);

    let (links, links_left) = kept_and_left(&out, &out["candidates"], "candidates");
    let (quotes, quotes_left) = kept_and_left(&out, &out["quotes"], "quotes");
    assert_eq!(links as u64 + links_left, 10, "{out}");
    assert_eq!(quotes as u64 + quotes_left, 8, "{out}");
    assert!(links_left + quotes_left > 0);
    assert!(links > 0 && quotes > 0, "neither list is emptied: {out}");
    // Whole entries went: what is left is as the page printed it.
    for quote in out["quotes"].as_array().into_iter().flatten() {
        let text = quote["untrusted"].as_str().unwrap_or_default();
        assert_eq!(text.chars().count(), 240, "{text}");
    }
    assert!(out["see_more"].is_string(), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sixty_folders_are_cut_whole_to_the_bound() {
    let (dir, mut shared) = big_project("folders");
    shared.transport = Box::new(Hostile);
    approve(&mut shared, "paid.example");
    // 240 bytes: a file name may have 255 on other systems.
    let name = "𝔅".repeat(60);
    let root = folders(&mut shared, "sixty", 60, &name, "brick.jpg");
    let args = json!({"domain": "paid.example", "query": "brick"});
    let out = bounded(&mut shared, "search_materials", args);

    let (kept, left) = kept_and_left(&out, &out["results"], "results");
    assert_eq!(kept as u64 + left, 60, "{out}");
    assert!(kept > 0 && left > 0, "{out}");
    assert!(out["see_more"].is_string(), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&root);
}

/// The echo and the first details nearly fill the result; what a proposal
/// adds after them must still fit, and the paging must not skip any.
#[test]
fn a_proposal_with_long_names_stays_within_the_bound() {
    let (dir, mut shared) = big_project("proposal");
    let (storey, bench) = (made_by(1), made_by(2));
    let mut largest = 0;
    for count in 1..8 {
        let commands: Vec<Value> = (0..count)
            .map(|n| agent_place(3000 + count * 10 + n, storey, bench, 5000))
            .collect();
        // Longer echoes are refused outright, which is a bounded answer too.
        let Ok(out) = call(&mut shared, "propose_edit", json!({"commands": commands})) else {
            break;
        };
        assert!(size(&out) <= BOUND, "{count}: {} bytes", size(&out));
        largest = count;
        let shown = out["details"].as_array().map_or(0, Vec::len);
        let total = out["detail_total"].as_u64().unwrap_or(0) as usize;
        if shown < total {
            assert_eq!(out["next"], json!(shown), "{out}");
        }
        let kept = out["created"].as_array().map_or(0, Vec::len);
        let more = out["created_more"].as_u64().unwrap_or(0);
        if out.get("created").is_some() {
            assert_eq!(kept as u64 + more, u64::from(count), "{out}");
        }
    }
    assert!(largest >= 4, "only {largest} commands were taken");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A commit made without Confirm lists what it decided (DEC-42), which grows
/// with the commit.
#[test]
fn an_automatic_commit_of_many_proposed_values_is_cut() {
    let (dir, mut shared) = big_project("auto");
    let proposed = |at: String| json!({"value": at, "source": "proposed"});
    let commands: Vec<Value> = (0..45)
        .map(|n| {
            command(
                4000 + n,
                "set_storey",
                json!({
                    "storey": null,
                    "name": format!("S{n}"),
                    "elevation": proposed(format!("{} ft", 20 + 20 * n)),
                    "floor_to_floor": proposed("10 ft".to_string()),
                    "default_ceiling_height": proposed("9 ft".to_string()),
                }),
            )
        })
        .collect();
    shared
        .set_auto_commit(AutoCommit::AllButBlocked)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let p = bounded(&mut shared, "propose_edit", json!({"commands": commands}));
    let args = json!({"proposal_id": p["proposal_id"]});
    let out = bounded(&mut shared, "commit_proposal", args);
    assert_eq!(out["status"], "committed", "{out}");
    assert!(out["left_out"].is_object(), "{out}");
    assert!(out["see_more"].is_string(), "{out}");
    // The app's record keeps the whole list.
    assert!(shared.auto_commits.iter().any(|a| a.proposed.len() >= 45));
    let _ = std::fs::remove_dir_all(&dir);
}
