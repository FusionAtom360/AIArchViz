use super::*;

fn schema_text<T: JsonSchema>() -> Result<String, String> {
    to_pretty_json(&schemars::schema_for!(T)).map_err(|e| e.to_string())
}

/// Every subcommand's request and response schema, as (file name, JSON):
/// the content of schemas/cli/.
pub fn schemas() -> Result<Vec<(String, String)>, String> {
    let pair = |name: &str, request: String, response: String| {
        vec![
            (format!("{name}.request.schema.json"), request),
            (format!("{name}.response.schema.json"), response),
        ]
    };
    let mut out = Vec::new();
    out.extend(pair(
        "new",
        schema_text::<NewRequest>()?,
        schema_text::<Response<NewResult>>()?,
    ));
    out.extend(pair(
        "apply",
        schema_text::<ApplyRequest>()?,
        schema_text::<Response<CommitResult>>()?,
    ));
    out.extend(pair(
        "propose",
        schema_text::<ProposeRequest>()?,
        schema_text::<Response<Proposal>>()?,
    ));
    out.extend(pair(
        "commit",
        schema_text::<CommitRequest>()?,
        schema_text::<Response<CommitResult>>()?,
    ));
    out.extend(pair(
        "undo",
        schema_text::<UndoRequest>()?,
        schema_text::<Response<CommitResult>>()?,
    ));
    out.extend(pair(
        "redo",
        schema_text::<RedoRequest>()?,
        schema_text::<Response<CommitResult>>()?,
    ));
    out.extend(pair(
        "query",
        schema_text::<QueryRequest>()?,
        schema_text::<Response<Value>>()?,
    ));
    out.extend(pair(
        "solve",
        schema_text::<EmptyRequest>()?,
        schema_text::<Response<Solution>>()?,
    ));
    out.extend(pair(
        "validate",
        schema_text::<EmptyRequest>()?,
        schema_text::<Response<ValidateResult>>()?,
    ));
    out.extend(pair(
        "required-parameters",
        schema_text::<EmptyRequest>()?,
        schema_text::<Response<RequiredParametersResult>>()?,
    ));
    out.extend(pair(
        "export",
        schema_text::<ExportRequest>()?,
        schema_text::<Response<ExportResult>>()?,
    ));
    out.extend(pair(
        "import-selections",
        schema_text::<selections::ImportSelectionsRequest>()?,
        schema_text::<Response<selections::ImportSelectionsResult>>()?,
    ));
    out.extend(pair(
        "import-material",
        schema_text::<materials::ImportMaterialRequest>()?,
        schema_text::<Response<materials::ImportMaterialResult>>()?,
    ));
    out.extend(pair(
        "import-model",
        schema_text::<models::ImportModelRequest>()?,
        schema_text::<Response<models::ImportModelResult>>()?,
    ));
    out.extend(pair(
        "import-light-profile",
        schema_text::<light_profiles::ImportLightProfileRequest>()?,
        schema_text::<Response<light_profiles::ImportLightProfileResult>>()?,
    ));
    Ok(out)
}
