use super::*;

/// How often a waiting commit_proposal looks again for the user's Confirm.
const CONFIRM_POLL: Duration = Duration::from_millis(20);

/// commit_proposal that waits (T-324, 9.4): when the user has not confirmed
/// an edit's echo text, it looks again until they do or the project's
/// confirm wait has passed, then returns committed or `pending_confirmation`.
/// The project is locked only while it looks, so the app can confirm
/// meanwhile, and a proposal that times out is left as it was. A proposal
/// that cannot be confirmed (unknown, blocked, behind another) returns at
/// once, as does an export, which the user's Confirm writes.
pub fn commit_waiting(
    shared: &Mutex<Shared>,
    client: Client,
    args: Value,
) -> Result<Value, CliError> {
    let id = parse::<ProposalArgs>(args.clone())?.proposal_id;
    let started = Instant::now();
    let mut waited = false;
    let result = loop {
        let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let out = call_from(&mut guard, client, "commit_proposal", args.clone());
        let unconfirmed = matches!(&out, Ok(v) if v["status"] == "pending_confirmation")
            && guard.edit.echo(id).is_some();
        let left = guard
            .project
            .confirm_wait()
            .saturating_sub(started.elapsed());
        if !unconfirmed || left.is_zero() {
            break out;
        }
        guard.waiting.insert(id);
        waited = true;
        drop(guard);
        std::thread::sleep(CONFIRM_POLL.min(left));
    };
    if waited {
        let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
        guard.waiting.remove(&id);
    }
    result
}

/// commit_proposal (9.4): the entry is appended to log.jsonl before the
/// history moves, as every other commit is (T-280).
pub(super) fn commit_proposal(
    shared: &mut Shared,
    client: Client,
    id: Uuid,
) -> Result<Value, CliError> {
    if let Some(job) = shared.exports.get(id) {
        let Some(done) = &job.written else {
            return Ok(pending_export(id, &job.echo()));
        };
        let mut out = value(&done.summary())?;
        if let Some(out) = out.as_object_mut() {
            out.insert("status".to_string(), json!("exported"));
        }
        return Ok(out);
    }
    let timestamp_ms = shared.host.now_ms();
    // The first commit the level makes after the user spoke names the
    // exchange; the rest of it joins that group (T-323).
    if shared.edit.exchange().is_none() && shared.edit.auto_commit_allows(id) {
        let group = shared.host.new_uuid();
        shared.edit.begin_exchange(group);
    }
    let Shared {
        project,
        edit,
        auto_commits,
        ..
    } = shared;
    let echo = edit.echo(id).map(<[String]>::to_vec).unwrap_or_default();
    // `record` needs the project's log while `commit_proposal_recorded`
    // needs its history, so the history is taken out for the call.
    let mut history = project.history.clone();
    let result = edit
        .commit_proposal_recorded(&mut history, id, timestamp_ms, actor(client), |entry| {
            project.append(entry).map_err(|e| e.message)
        })
        .map_err(edit_error)?;
    if let CommitResult::Committed { sequence, auto } = &result {
        project.history = history;
        if let Some(auto) = auto {
            let text = |lines: &[archviz_core::query::Untrusted]| {
                lines.iter().map(|l| l.untrusted.clone()).collect()
            };
            auto_commits.push(AutoCommitRecord {
                sequence: *sequence,
                actor: actor(client).to_string(),
                level: auto.level,
                echo,
                proposed: text(&auto.proposed),
                consequences: text(&auto.consequences),
            });
        }
    }
    let mut out = value(&result)?;
    // What a commit made on its own decided grows with the commit (DEC-42);
    // the app's record above keeps all of it.
    crate::fit::fit(
        &mut out,
        &["/auto/proposed", "/auto/consequences", "/auto/entities"],
        "The app lists everything this commit decided. get_entity and find_entities show the \
         values now.",
    );
    Ok(out)
}

/// What an agent is told about an export the user has not confirmed. The
/// echo holds the agent's own path, and is marked like every echo.
fn pending_export(id: Uuid, echo: &str) -> Value {
    json!({
        "status": "pending_confirmation",
        "proposal_id": id,
        "echo": [{"untrusted": echo}],
    })
}

/// An agent's export only asks: the user's Confirm writes it (Q-113 1 (a)).
/// A destination that could not be written is refused at once.
pub(super) fn export_tool(
    shared: &mut Shared,
    args: Value,
    format: ExportFormat,
) -> Result<Value, CliError> {
    let a: ExportArgs = parse(args)?;
    let target = confine(shared.project.dir(), &a.destination)?;
    check_free(&target, format)?;
    let job = Job {
        format,
        destination: a.destination,
        base_version: shared.project.history.version(),
        written: None,
    };
    let id = shared.host.new_uuid();
    let echo = job.echo();
    shared.exports.add(id, job)?;
    Ok(pending_export(id, &echo))
}

/// Writes a confirmed export. The path is confined again: the folder may have
/// changed since it was asked for.
pub(crate) fn write_export(
    dir: &Path,
    document: &Document,
    format: ExportFormat,
    destination: &str,
) -> Result<ExportResult, CliError> {
    let target = confine(dir, destination)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CliError::new(ErrorCode::Io, format!("nothing was exported: {e}")))?;
    }
    let request = ExportRequest {
        format,
        destination: target.display().to_string(),
        // An agent's export never replaces anything.
        overwrite: false,
    };
    let mut done = export(dir, document, &request)?;
    done.destination = destination.to_string();
    Ok(done)
}
