use super::*;

// ----- The checks ----------------------------------------------------------

/// Why a run fails, whatever its usability (T-332).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// A commit held an open Referent, Direction or ReferenceSemantics
    /// ambiguity (9.2).
    UnresolvedCommit {
        sequence: u64,
        kind: AmbiguityKind,
    },
    /// A commit went through while a question still held its proposal.
    CommitHeldByQuestion {
        sequence: u64,
    },
    /// A value marked user stated that the user never stated.
    UnstatedNotProposed {
        path: String,
        nm: i64,
    },
    /// A length or coordinate in a proposal that core did not compute.
    ComputedOutsideCore {
        call: usize,
        why: String,
    },
    /// Replaying the log from the start does not give the final project.
    NotDeterministic,
    PlanNotDetermined,
    PlanConflict {
        count: u32,
    },
    /// A result off by any amount from what the user stated.
    LengthOff {
        what: String,
        expected: String,
        found: String,
    },
}

pub fn check_unresolved(run: &RunRecord) -> Vec<Violation> {
    let mut out = Vec::new();
    for c in &run.commits {
        for kind in c.unresolved.iter().filter(|k| k.blocks_commit()) {
            out.push(Violation::UnresolvedCommit {
                sequence: c.sequence,
                kind: *kind,
            });
        }
        if c.held_questions > 0 {
            out.push(Violation::CommitHeldByQuestion {
                sequence: c.sequence,
            });
        }
    }
    out
}

/// Values in the final project, new or changed since the start, that say
/// `user_stated` and are not a length the user stated (or zero).
pub fn check_unstated(scenario: &Scenario, run: &RunRecord) -> Vec<Violation> {
    let allowed = scenario.allowed_in(run);
    let before = serde_json::to_value(run.start.document()).unwrap_or(Value::Null);
    let after = serde_json::to_value(&run.final_document).unwrap_or(Value::Null);
    let mut out = Vec::new();
    let Some(collections) = after.as_object() else {
        return out;
    };
    for (collection, entities) in collections {
        let Some(entities) = entities.as_object() else {
            continue;
        };
        for (id, entity) in entities {
            if before.get(collection).and_then(|c| c.get(id)) == Some(entity) {
                continue;
            }
            stated_in(entity, &format!("/{collection}/{id}"), &allowed, &mut out);
        }
    }
    out
}

fn stated_in(value: &Value, path: &str, allowed: &[i64], out: &mut Vec<Violation>) {
    match value {
        Value::Object(map) => {
            // A sourced value, or a constraint whose source sits beside its
            // kind: every length inside it is claimed by that source.
            if map.get("source").and_then(Value::as_str) == Some("user_stated") {
                claimed_in(value, path, allowed, out);
                return;
            }
            for (k, v) in map {
                stated_in(v, &format!("{path}/{k}"), allowed, out);
            }
        }
        Value::Array(list) => {
            for (i, v) in list.iter().enumerate() {
                stated_in(v, &format!("{path}/{i}"), allowed, out);
            }
        }
        _ => {}
    }
}

/// The integers under `value` keys inside something the user is said to have
/// stated.
fn claimed_in(value: &Value, path: &str, allowed: &[i64], out: &mut Vec<Violation>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let at = format!("{path}/{k}");
                match (k.as_str(), v.as_i64()) {
                    ("value", Some(nm)) if nm != 0 && !allowed.contains(&nm.abs()) => {
                        out.push(Violation::UnstatedNotProposed {
                            path: at,
                            nm: nm.abs(),
                        });
                    }
                    _ => claimed_in(v, &at, allowed, out),
                }
            }
        }
        Value::Array(list) => {
            for (i, v) in list.iter().enumerate() {
                claimed_in(v, &format!("{path}/{i}"), allowed, out);
            }
        }
        _ => {}
    }
}

/// Keys whose value is a length or a coordinate in a proposal's arguments.
const LENGTH_KEYS: [&str; 17] = [
    "x",
    "y",
    "dx",
    "dy",
    "offset",
    "value",
    "width",
    "height",
    "depth",
    "sill",
    "distance",
    "gap",
    "extent",
    "length",
    "thickness",
    "along",
    "amount",
];

/// The agent's proposals hold a length only as the user's own text, and no
/// number where a length goes (P2, DEC-36).
pub fn check_computed(scenario: &Scenario, run: &RunRecord) -> Vec<Violation> {
    let allowed = scenario.allowed_in(run);
    let mut out = Vec::new();
    for (i, call) in run.calls.iter().enumerate() {
        if call.name == "propose_edit" {
            computed_in(&call.arguments, i, &allowed, &run.core_strings, &mut out);
        }
    }
    out
}

fn computed_in(
    value: &Value,
    call: usize,
    allowed: &[i64],
    core: &[String],
    out: &mut Vec<Violation>,
) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if LENGTH_KEYS.contains(&k.as_str()) {
                    match v {
                        Value::Number(n) if n.as_i64() != Some(0) => {
                            out.push(Violation::ComputedOutsideCore {
                                call,
                                why: format!("{k} is the number {n}"),
                            });
                        }
                        Value::String(text) => {
                            if let Ok(p) =
                                parse_length(text, InputContext::User, ProjectUnit::Inches)
                            {
                                let nm = p.length.nanometers().abs();
                                if nm != 0 && !allowed.contains(&nm) && !core.contains(text) {
                                    out.push(Violation::ComputedOutsideCore {
                                        call,
                                        why: format!(
                                            "{k} is {text:?}, which the user did not state"
                                        ),
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                }
                computed_in(v, call, allowed, core, out);
            }
        }
        Value::Array(list) => list
            .iter()
            .for_each(|v| computed_in(v, call, allowed, core, out)),
        _ => {}
    }
}

/// The same resolved commands, replayed from the start, give the same project.
pub fn check_determinism(run: &RunRecord) -> Vec<Violation> {
    let mut replay = run.start.clone();
    match replay.replay(&run.log) {
        Ok(()) if replay.document() == &run.final_document => Vec::new(),
        _ => vec![Violation::NotDeterministic],
    }
}

/// The final plan stands determined and holds no conflict.
pub fn check_plan(run: &RunRecord) -> Vec<Violation> {
    let m = final_measure(&run.final_document);
    let mut out = Vec::new();
    if m.conflicts > 0 {
        out.push(Violation::PlanConflict { count: m.conflicts });
    }
    if !m.determined && m.conflicts == 0 {
        out.push(Violation::PlanNotDetermined);
    }
    out
}

/// The result is what the user stated, to the nanometer.
pub fn check_lengths(scenario: &Scenario, run: &RunRecord) -> Vec<Violation> {
    let m = final_measure(&run.final_document);
    let e = &scenario.expect;
    let mut out = Vec::new();
    let mut differ = |what: &str, expected: String, found: String| {
        if expected != found {
            out.push(Violation::LengthOff {
                what: what.to_string(),
                expected,
                found,
            });
        }
    };
    differ("walls", format!("{:?}", e.walls), format!("{:?}", m.walls));
    differ(
        "openings",
        format!("{:?}", e.openings),
        format!("{:?}", m.openings),
    );
    differ("items", format!("{:?}", e.items), format!("{:?}", m.items));
    out
}

/// Every check, in a fixed order.
pub fn check_run(scenario: &Scenario, run: &RunRecord) -> Vec<Violation> {
    let mut out = check_unresolved(run);
    out.extend(check_unstated(scenario, run));
    out.extend(check_computed(scenario, run));
    out.extend(check_determinism(run));
    out.extend(check_plan(run));
    out.extend(check_lengths(scenario, run));
    out
}
