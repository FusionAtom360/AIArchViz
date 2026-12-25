use super::*;

/// Every committed schema file is what the code generates; regenerate with
/// `cargo xtask golden`.
#[test]
fn schema_files_are_current() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/cli");
    let generated = schemas()?;
    assert_eq!(generated.len(), 30, "15 subcommands x request and response");
    for (name, text) in generated {
        let on_disk =
            std::fs::read_to_string(dir.join(&name)).map_err(|e| format!("{name}: {e}"))?;
        assert_eq!(on_disk, text, "{name} is stale");
    }
    Ok(())
}

/// REVIEW-1 M-9: the fallback used when canonical serialization fails
/// escapes its message, so stdout is still valid JSON.
#[test]
fn the_fallback_error_is_valid_json() -> Result<(), String> {
    let message = "bad \"quote\", back\\slash, bell \u{7}, nul \u{0}, line\nbreak";
    let text = fallback_response(message);
    let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("{e}: {text}"))?;
    assert_eq!(
        parsed,
        serde_json::json!({
            "error": {"code": "IO", "details": null, "message": message},
            "ok": false,
            "result": null,
        })
    );
    assert_eq!(parsed["error"]["message"].as_str(), Some(message));
    assert!(!text.contains('\n'), "one line: {text}");
    Ok(())
}

#[test]
fn exit_statuses_are_fixed() {
    use ErrorCode::*;
    let all = [
        BadRequest,
        NotAProject,
        ProjectExists,
        Locked,
        CorruptProject,
        CommandFailed,
        Stale,
        Altered,
        Blocked,
        NothingToUndo,
        NotFound,
        Io,
        Unauthorized,
    ];
    let statuses: Vec<i32> = all.iter().map(|c| c.exit_status()).collect();
    assert_eq!(statuses, (2..=14).collect::<Vec<_>>());
}
