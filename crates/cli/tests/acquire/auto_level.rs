//! The auto-commit level does not come with the project folder (T-667; spec
//! 9.4, 10.4; Q-331).

use std::time::Duration;

use archviz_cli::acquire::FoundApproval;
use archviz_core::AutoCommit;

use super::*;

/// A `settings.json` from someone else, or from before T-667.
const CARRIED: &str =
    "{\"auto_commit\":\"all_but_blocked\",\"confirm_wait_ms\":5000,\"auto_package\":false}\n";

/// What the folder keeps of [`CARRIED`] once the level is answered.
fn kept() -> Value {
    json!({"confirm_wait_ms": 5000, "auto_package": false})
}

fn settings(dir: &Path) -> Value {
    let text = std::fs::read_to_string(dir.join("settings.json")).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// A project whose folder carries a level.
fn carried(name: &str) -> (PathBuf, PathBuf, Shared) {
    let (root, dir, shared, _) = fresh(name);
    drop(shared);
    std::fs::write(dir.join("settings.json"), CARRIED).unwrap_or_else(|e| panic!("{e}"));
    let shared = open(&dir);
    (root, dir, shared)
}

/// Proposes and commits one node, and gives the commit's status.
fn commit_one(shared: &mut Shared, n: u32) -> String {
    let node = json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "0"}}}
    });
    let done = call(shared, "propose_edit", json!({"commands": [node]})).and_then(|p| {
        let args = json!({"proposal_id": p["proposal_id"]});
        call(shared, "commit_proposal", args)
    });
    let out = done.unwrap_or_else(|e| panic!("{}", e.message));
    out["status"].as_str().unwrap_or_default().to_string()
}

#[test]
fn a_level_in_the_project_folder_is_not_used_and_nothing_commits_without_confirm() {
    let (root, dir, mut shared) = carried("level-planted");
    assert_eq!(shared.edit.auto_commit(), AutoCommit::Off);
    assert_eq!(commit_one(&mut shared, 1), "pending_confirmation");
    assert_eq!(shared.project.history.version(), 0);
    assert!(shared.auto_commits.is_empty());
    assert_eq!(
        settings(&dir)["auto_commit"],
        "all_but_blocked",
        "unanswered"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_existing_projects_level_can_be_granted_again_and_the_folder_keeps_the_rest() {
    let (root, dir, mut shared) = carried("level-again");
    let found = shared.found_approvals().to_vec();
    assert_eq!(
        found,
        [FoundApproval::AutoCommit(AutoCommit::AllButBlocked)]
    );
    shared
        .answer_found(&found)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(shared.edit.auto_commit(), AutoCommit::AllButBlocked);
    assert_eq!(settings(&dir), kept());
    assert!(!dir.join("assets.json").exists(), "nothing to keep there");
    drop(shared);
    let mut again = open(&dir);
    assert!(again.found_approvals().is_empty());
    assert!(!again.project.auto_package());
    assert_eq!(again.project.confirm_wait(), Duration::from_secs(5));
    assert_eq!(again.edit.auto_commit(), AutoCommit::AllButBlocked);
    assert_eq!(commit_one(&mut again, 1), "committed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn refusing_the_level_takes_it_out_of_the_folder() {
    let (root, dir, mut shared) = carried("level-none");
    shared
        .answer_found(&[])
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(shared.edit.auto_commit(), AutoCommit::Off);
    assert_eq!(settings(&dir), kept());
    drop(shared);
    let again = open(&dir);
    assert!(again.found_approvals().is_empty());
    assert_eq!(again.edit.auto_commit(), AutoCommit::Off);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_unanswered_level_outlasts_a_change_of_the_other_settings() {
    let (root, dir, mut shared) = carried("level-unanswered");
    shared
        .set_confirm_wait(Duration::from_secs(9))
        .unwrap_or_else(|e| panic!("{e:?}"));
    drop(shared);
    let again = open(&dir);
    assert_eq!(again.project.confirm_wait(), Duration::from_secs(9));
    assert_eq!(again.edit.auto_commit(), AutoCommit::Off);
    assert_eq!(
        again.found_approvals(),
        [FoundApproval::AutoCommit(AutoCommit::AllButBlocked)]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_chosen_level_is_kept_in_the_users_record_and_not_in_the_folder() {
    let (root, dir, mut shared, _) = fresh("level-kept");
    shared
        .set_auto_commit(AutoCommit::Unambiguous)
        .unwrap_or_else(|e| panic!("{e:?}"));
    // Another approval stored afterwards keeps it.
    approved(&mut shared);
    assert!(!dir.join("settings.json").exists());
    drop(shared);
    assert_eq!(open(&dir).edit.auto_commit(), AutoCommit::Unambiguous);
    let _ = std::fs::remove_dir_all(&root);
}
