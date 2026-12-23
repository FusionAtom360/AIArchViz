//! What the user has to switch on or approve before the assistant can search
//! or download (T-593; spec 9.1, 9.6). `asset_access` and the asset tools
//! report it, and the app shows each step with a button that opens the place.
//! Nothing here changes a setting or an approval: those stay the user's.
//!
//! A step's words are fixed text. The only names in them are a built-in
//! source's and a domain that passes the domain check, never text from a page.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::acquire::valid_domain;
use crate::host::Shared;
use crate::sources::{Role, SourceAdapter, SourceKind};
use crate::tools::{Client, Tier};
use crate::{CliError, bad};

/// The setting that lets the built-in assistant search and download, as the
/// app labels it.
pub const DOWNLOAD_SETTING: &str = "Also search and fetch assets from approved domains";
/// Sources an `asset_access` result lists, so it stays within 9.8's bound.
const MAX_ROWS: usize = 10;

/// One step only the user can take.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The assistant may not search or download.
    Downloads,
    /// A built-in library that is not one of the project's sources.
    AddSource { label: String, domains: Vec<String> },
    /// A domain that is no source of the project's.
    AddSite { domain: String },
    /// A source's domain waiting for approval.
    ApproveDomain { domain: String },
}

/// Where in the app a step is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// Library, Rules.
    Rules,
    /// Library, Online, Sources.
    Sources,
}

impl Need {
    pub fn place(&self) -> Place {
        match self {
            Need::Downloads => Place::Rules,
            _ => Place::Sources,
        }
    }

    /// The step, in words for the user.
    pub fn words(&self) -> String {
        match self {
            Need::Downloads => format!(
                "Downloading is switched off. Under Library, Rules, \"The built-in assistant \
                 may:\", choose \"{DOWNLOAD_SETTING}\"."
            ),
            Need::AddSource { label, domains } => format!(
                "{label} is not one of your sources. Under Library, Online, Sources, press \"Add \
                 source {label}\", then approve its domains {}.",
                domains.join(" and ")
            ),
            Need::AddSite { domain } => format!(
                "{domain} is not one of your sources. If you trust it, add it under Library, \
                 Online, Sources with \"Add source\", then approve it."
            ),
            Need::ApproveDomain { domain } => format!(
                "{domain} is not approved. Under Library, Online, Sources, press \"Approve domain \
                 {domain}\"."
            ),
        }
    }
}

/// Lower-case letters and digits only, so "polyhaven" is "Poly Haven".
fn squashed(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Whether the user or the assistant means `adapter` by `named`.
fn means(named: &str, adapter: &dyn SourceAdapter) -> bool {
    let library = adapter.kind() == SourceKind::Cc0Library;
    squashed(named) == squashed(&adapter.label())
        || adapter.hosts().iter().any(|(host, _)| {
            host.eq_ignore_ascii_case(named)
                || (library && named.contains('.') && host.ends_with(&format!(".{named}")))
        })
}

/// What `adapter` still needs for a search and a download. Its pictures are
/// only for the Online tab.
fn needs_of(shared: &Shared, adapter: &dyn SourceAdapter) -> Vec<Need> {
    let hosts: Vec<String> = adapter
        .hosts()
        .into_iter()
        .filter(|(_, role)| *role != Role::Pictures)
        .map(|(host, _)| host)
        .collect();
    let allowed = shared.approvals.allowed_domains();
    if hosts.iter().any(|h| !allowed.contains(&h.as_str())) {
        // Only a built-in library can be a source that is not on the list.
        return vec![Need::AddSource {
            label: adapter.label(),
            domains: hosts,
        }];
    }
    hosts
        .into_iter()
        .filter(|h| shared.approvals.check_fetch(h).is_err())
        .map(|domain| Need::ApproveDomain { domain })
        .collect()
}

/// The steps for the source `named`, a library's name or a domain. With none
/// named, or one not understood, the CC0 libraries' steps, and none if one of
/// them is ready.
pub(crate) fn source_needs(shared: &Shared, named: Option<&str>) -> Vec<Need> {
    let sources = shared.source_set();
    if let Some(named) = named {
        let named = named.trim().to_ascii_lowercase();
        if let Some(adapter) = sources.all().find(|a| means(&named, *a)) {
            return needs_of(shared, adapter);
        }
        if named.contains('.') && valid_domain(&named) {
            return vec![Need::AddSite { domain: named }];
        }
    }
    let libraries: Vec<Vec<Need>> = sources
        .all()
        .filter(|a| a.kind() == SourceKind::Cc0Library)
        .map(|a| needs_of(shared, a))
        .collect();
    if libraries.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    libraries.into_iter().flatten().collect()
}

/// Keeps `needs` for the app to show, and offers an allowed domain for
/// approval in the Library window.
pub(crate) fn note(shared: &mut Shared, needs: &[Need]) {
    for need in needs {
        if let Need::ApproveDomain { domain } = need {
            shared.note_wanted(std::iter::once(domain.as_str()));
        }
        shared.needs.insert(need.clone());
    }
}

fn words_of(needs: &[Need]) -> Vec<String> {
    needs.iter().map(Need::words).collect()
}

/// `error` for a call on `domain`, with what the user has to do about it, if
/// anything.
pub(crate) fn blocked(shared: &mut Shared, domain: Option<&str>, error: CliError) -> CliError {
    let Some(domain) = domain.filter(|d| valid_domain(d)) else {
        return error;
    };
    let needs = source_needs(shared, Some(domain));
    if needs.is_empty() {
        return error;
    }
    note(shared, &needs);
    let message = format!(
        "{}. Only the user can do this: {}",
        error.message,
        words_of(&needs).join(" ")
    );
    CliError::new(error.code, message)
}

/// Adds `needs` to a tool's result when there are any.
pub(crate) fn report(shared: &mut Shared, out: &mut Value, needs: &[Need]) {
    if needs.is_empty() {
        return;
    }
    note(shared, needs);
    out["needs"] = json!(words_of(needs));
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AccessArgs {
    /// The library or site the user named, by name or domain, for example
    /// "Poly Haven". Null if they named none.
    source: Option<String>,
}

/// `asset_access` (T0): reads the settings, changes none.
pub(crate) fn asset_access(
    shared: &mut Shared,
    client: Client,
    args: Value,
) -> Result<Value, CliError> {
    if !args.is_object() {
        return Err(bad("invalid arguments: expected an object".to_string()));
    }
    let a: AccessArgs =
        serde_json::from_value(args).map_err(|e| bad(format!("invalid arguments: {e}")))?;
    let rows = shared.source_rows();
    let listed: Vec<Value> = rows
        .iter()
        .take(MAX_ROWS)
        .map(|row| {
            // A folder's name is the user's own text from outside (9.6).
            let source = match row.kind {
                SourceKind::OwnFolder => json!({"untrusted": row.label}),
                _ => json!(row.label),
            };
            json!({
                "source": source,
                "kind": row.kind.words(),
                "domains": row.domains.iter().map(|d| json!({
                    "domain": d.domain,
                    "status": d.status.words(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut out = json!({
        "sources": listed,
        "note": "Only the user can turn downloading on, add a source or approve a domain, in the \
                 app. No tool does. The chat shows a button that opens the place. The user can \
                 also import a file they downloaded themselves.",
    });
    if rows.len() > MAX_ROWS {
        out["sources_more"] = json!(rows.len() - MAX_ROWS);
    }
    let mut needs = Vec::new();
    // The setting is the built-in assistant's; another client has its own.
    if client == Client::Agent {
        let on = shared.approvals.agent_tier() >= Tier::T3;
        out["downloads"] = json!(if on { "on" } else { "off" });
        if !on {
            needs.push(Need::Downloads);
        }
    }
    needs.extend(source_needs(shared, a.source.as_deref()));
    report(shared, &mut out, &needs);
    Ok(out)
}
