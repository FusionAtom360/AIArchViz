//! A tool call against a project the app shares (T-652; spec 9.1, 9.6): the
//! tools that wait, for the user or for a server, do so with the project
//! unlocked, so the app stays usable.

use std::sync::{Mutex, PoisonError, Weak};

use serde_json::Value;

use super::{Client, call_from, commit_waiting, spec};
use crate::access;
use crate::acquire::{self, Plan, Stoppable};
use crate::fit::measured;
use crate::gate::Refusal;
use crate::host::Shared;
use crate::{CliError, ErrorCode, bad};

/// Only the built-in assistant's calls leave what the user must do for the
/// app's chat (T-593).
pub(super) fn keeping_needs<T>(
    shared: &mut Shared,
    client: Client,
    run: impl FnOnce(&mut Shared) -> T,
) -> T {
    let kept = (client != Client::Agent).then(|| shared.needs.clone());
    let result = run(shared);
    if let Some(kept) = kept {
        shared.needs = kept;
    }
    result
}

/// Whether the tool may be called at all. A fetch or a purchase needs the
/// user's approval first (9.6), whether or not the tool is built.
pub(super) fn gate_check(shared: &mut Shared, name: &str, args: &Value) -> Result<(), CliError> {
    let row = spec(name).ok_or_else(|| bad("unknown tool".to_string()))?;
    if let Err(refusal) = shared.approvals.gate(row.tier, name, args) {
        let error = CliError::new(ErrorCode::Blocked, refusal.to_string());
        let domain = match refusal {
            Refusal::DomainNotAllowed | Refusal::DomainNotApproved => args.get("domain"),
            _ => None,
        };
        // What the user would have to approve is offered to them.
        return Err(access::blocked(
            shared,
            domain.and_then(Value::as_str),
            error,
        ));
    }
    if !row.backed {
        return Err(bad("this tool is not available yet".to_string()));
    }
    Ok(())
}

/// The plan of a tool that uses the network; `None` for any other tool.
pub(super) fn plan(
    shared: &mut Shared,
    name: &str,
    args: &Value,
) -> Option<Result<Plan, CliError>> {
    let plan: fn(&mut Shared, &str, Value) -> Result<Plan, CliError> = match name {
        "search_assets" => |_, _, a| acquire::search_assets(a),
        "fetch_asset" => |s, _, a| acquire::fetch_asset(s, a),
        "search_materials" | "fetch_material" => acquire::material_plan,
        _ => return None,
    };
    Some(plan(shared, name, args.clone()))
}

fn closed() -> CliError {
    CliError::new(ErrorCode::NotFound, "the project was closed".to_string())
}

/// Why a download from `hosts` for `project` is no longer wanted.
fn unwanted(project: &Weak<Mutex<Shared>>, hosts: &[String]) -> Option<&'static str> {
    let Some(shared) = project.upgrade() else {
        return Some("the project was closed");
    };
    let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
    hosts
        .iter()
        .any(|h| shared.approvals.check_fetch(h).is_err())
        .then_some("the approval was taken back")
}

/// Runs one tool for a client of the project `project`, which is held
/// weakly: a call still running does not keep a closed project's lock.
pub fn call_shared(
    project: &Weak<Mutex<Shared>>,
    client: Client,
    name: &str,
    args: Value,
) -> Result<Value, CliError> {
    measured(name, run_shared(project, client, name, args))
}

fn run_shared(
    project: &Weak<Mutex<Shared>>,
    client: Client,
    name: &str,
    args: Value,
) -> Result<Value, CliError> {
    let shared = project.upgrade().ok_or_else(closed)?;
    // A commit waits for the user's Confirm (T-324).
    if name == "commit_proposal" {
        return commit_waiting(&shared, client, args);
    }
    let (download, work, transport, approvals, web) = {
        let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let planned = keeping_needs(&mut guard, client, |s| {
            gate_check(s, name, &args).and_then(|()| self::plan(s, name, &args).transpose())
        });
        let (download, work) = match planned? {
            None => return call_from(&mut guard, client, name, args),
            Some(Plan::Ready(value)) => return Ok(value),
            Some(Plan::Fetch { download, work }) => (download, work),
        };
        (
            download,
            work,
            guard.transport.fork(),
            guard.approvals.clone(),
            guard.web.clone(),
        )
    };
    // Nothing holds the project from here to the finish.
    drop(shared);
    let mut transport = match &download {
        Some(d) => {
            let (project, hosts) = (project.clone(), d.hosts.clone());
            let wanted = Box::new(move || unwanted(&project, &hosts));
            Box::new(Stoppable::while_wanted(transport, &d.turn, wanted))
        }
        None => transport,
    };
    let finish = work(&mut *transport, &approvals, &web);
    // Dropping `finish` unused drops what it downloaded.
    let shared = project.upgrade().ok_or_else(closed)?;
    let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
    if download.as_ref().is_some_and(|d| d.turn.stopped()) {
        return Err(CliError::new(
            ErrorCode::CommandFailed,
            "the user stopped the download; nothing was kept".to_string(),
        ));
    }
    keeping_needs(&mut guard, client, |s| {
        gate_check(s, name, &args)?;
        // A download also needs the hosts it does not name, its files' own.
        for host in download.iter().flat_map(|d| &d.hosts) {
            s.approvals
                .check_fetch(host)
                .map_err(|e| CliError::new(ErrorCode::Blocked, format!("nothing was kept: {e}")))?;
        }
        finish(s)
    })
}
