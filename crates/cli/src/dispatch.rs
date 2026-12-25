use super::*;

/// A parsed request for a subcommand that works on an open project.
pub(super) enum Request {
    Apply(ApplyRequest),
    Propose(ProposeRequest),
    Commit(CommitRequest),
    Undo(UndoRequest),
    Redo(RedoRequest),
    Query(QueryRequest),
    Solve,
    Validate,
    RequiredParameters,
    Export(ExportRequest),
    ImportSelections(selections::ImportSelectionsRequest),
    ImportMaterial(materials::ImportMaterialRequest),
    ImportModel(models::ImportModelRequest),
    ImportLightProfile(light_profiles::ImportLightProfileRequest),
}

/// Parses the request of a subcommand other than `new`, before the project
/// is opened.
pub(super) fn parse_request(sub: &str, stdin: &str) -> Result<Request, CliError> {
    Ok(match sub {
        "apply" => Request::Apply(parse(stdin)?),
        "propose" => Request::Propose(parse(stdin)?),
        "commit" => Request::Commit(parse(stdin)?),
        "undo" => Request::Undo(parse(stdin)?),
        "redo" => Request::Redo(parse(stdin)?),
        "query" => Request::Query(parse(stdin)?),
        "solve" => {
            let _: EmptyRequest = parse(stdin)?;
            Request::Solve
        }
        "validate" => {
            let _: EmptyRequest = parse(stdin)?;
            Request::Validate
        }
        "required-parameters" => {
            let _: EmptyRequest = parse(stdin)?;
            Request::RequiredParameters
        }
        "export" => Request::Export(parse(stdin)?),
        "import-selections" => Request::ImportSelections(parse(stdin)?),
        "import-material" => Request::ImportMaterial(parse(stdin)?),
        "import-model" => Request::ImportModel(parse(stdin)?),
        "import-light-profile" => Request::ImportLightProfile(parse(stdin)?),
        other => return Err(bad(format!("unknown subcommand {other:?}; {USAGE}"))),
    })
}

pub(super) fn dispatch(
    args: &[String],
    stdin: &str,
    host: &mut dyn Host,
) -> Result<Value, CliError> {
    let [sub, dir] = args else {
        return Err(bad(USAGE.to_string()));
    };
    let dir = Path::new(dir);
    if sub == "new" {
        return value(&new_project(dir, parse(stdin)?, host)?);
    }
    let req = parse_request(sub, stdin)?;
    let mut project = store::open(dir)?;
    execute(&mut project, req, host)
}

/// Runs a parsed request on an open project.
pub(super) fn execute(
    project: &mut store::Project,
    req: Request,
    host: &mut dyn Host,
) -> Result<Value, CliError> {
    match req {
        Request::Apply(req) => {
            let proposal = propose(&project.history, &req.action).map_err(propose_error)?;
            commit_to(project, proposal, req.timestamp_ms, req.actor, host)
        }
        Request::Propose(req) => {
            value(&propose(&project.history, &req.action).map_err(propose_error)?)
        }
        Request::Commit(req) => {
            let head = project.history.version();
            if req.base_version != head {
                let mut e = commit_error(CommitError::Stale {
                    base_version: req.base_version,
                    head_version: head,
                });
                e.details = Some(
                    serde_json::json!({ "base_version": req.base_version, "head_version": head }),
                );
                return Err(e);
            }
            let fresh = propose(&project.history, &req.action).map_err(propose_error)?;
            if fresh.proposal_id != req.proposal_id {
                return Err(commit_error(CommitError::Altered));
            }
            commit_to(project, fresh, req.timestamp_ms, req.actor, host)
        }
        Request::Undo(req) => {
            let proposal =
                propose(&project.history, &ProposedAction::Undo).map_err(propose_error)?;
            commit_to(project, proposal, req.timestamp_ms, req.actor, host)
        }
        Request::Redo(req) => {
            let proposal =
                propose(&project.history, &ProposedAction::Redo).map_err(propose_error)?;
            commit_to(project, proposal, req.timestamp_ms, req.actor, host)
        }
        Request::Query(req) => {
            let doc = value(project.history.document())?;
            let not_found = |what: String| CliError::new(ErrorCode::NotFound, what);
            match (req.collection, req.id) {
                (None, None) => Ok(doc),
                (None, Some(_)) => Err(bad("query by id needs a collection".to_string())),
                (Some(c), id) => {
                    let part = doc
                        .get(&c)
                        .cloned()
                        .ok_or_else(|| not_found(format!("no collection {c}")))?;
                    match id {
                        None => Ok(part),
                        Some(id) => part
                            .get(id.to_string())
                            .cloned()
                            .ok_or_else(|| not_found(format!("no {c} entity {id}"))),
                    }
                }
            }
        }
        Request::Solve => {
            let solution = LayerA::default()
                .solve(project.history.document())
                .map_err(|e| CliError::new(ErrorCode::CommandFailed, e.to_string()))?;
            value(&solution)
        }
        Request::Validate => {
            let violations = validate(project.history.document(), MIN_JAMB_DISTANCE)
                .map_err(|e| CliError::new(ErrorCode::CommandFailed, e.to_string()))?;
            value(&ValidateResult {
                blocks_commit: blocks_commit(&violations),
                violations,
            })
        }
        Request::Export(req) => value(&export::export(
            project.dir(),
            project.history.document(),
            &req,
        )?),
        Request::ImportSelections(req) => selections::import(project, req, host),
        Request::ImportMaterial(req) => import_material(project, req, host),
        Request::ImportModel(req) => models::import_model(project, req, host),
        Request::ImportLightProfile(req) => light_profiles::import(project, req, host),
        Request::RequiredParameters => {
            let doc = project.history.document();
            let parameters = required_parameters(doc)
                .map_err(|e| CliError::new(ErrorCode::CommandFailed, e.to_string()))?;
            value(&RequiredParametersResult {
                provisional: !parameters.is_empty(),
                parameters,
            })
        }
    }
}
