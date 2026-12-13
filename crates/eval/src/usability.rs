//! Usability scenarios (T-332, spec 9, P1 to P4): a goal an unskilled user
//! would state, a mock user who pursues it in everyday words, and the checks
//! that fail a run whatever its usability.
//!
//! This module holds no model and no I/O. The mock user is a trait: the
//! [`ScriptedUser`] here answers from the scenario's facts, so tests need no
//! key; the paid runs put a model behind [`persona_prompt`]. A run is a
//! [`RunRecord`], which the checks read.

use std::collections::BTreeMap;

use archviz_core::{
    AmbiguityKind, Document, History, InputContext, LayerA, LogEntry, ProjectUnit, Solver,
    parse_length,
};
use serde::Deserialize;
use serde_json::Value;

use crate::EvalError;

const SET: &str = include_str!("../usability/v1.json");

const SKILLED_SET: &str = include_str!("../usability/skilled/v1.json");

/// The everyday user's scenarios, in order.
pub fn scenarios() -> Result<ScenarioSet, EvalError> {
    load(SET, "usability")
}

/// The skilled user's scenarios (T-332b), in order.
pub fn skilled_scenarios() -> Result<ScenarioSet, EvalError> {
    load(SKILLED_SET, "usability-skilled")
}

fn load(text: &str, id: &str) -> Result<ScenarioSet, EvalError> {
    serde_json::from_str(text).map_err(|e| EvalError::Case {
        id: id.to_string(),
        why: e.to_string(),
    })
}

/// Who the mock user is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonaKind {
    /// Everyday words; no tool vocabulary.
    #[default]
    Everyday,
    /// Knows CAD, dimensioning and labels; not ids or data structures.
    Skilled,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioSet {
    pub version: u32,
    pub scenarios: Vec<Scenario>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    /// What the user says first, in their words.
    pub goal: String,
    /// The evaluation scene the project starts as.
    pub scene: String,
    #[serde(default)]
    pub style: PersonaKind,
    pub persona: Persona,
    /// The plan the goal comes to, in exact nanometers.
    pub expect: FinalExpect,
    /// What a skilled user does for the same result through the CLI or app.
    pub manual: Vec<ManualStep>,
}

/// What the mock user knows and wants.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Persona {
    /// Every length the user states, in nanometers.
    pub stated_nm: Vec<i64>,
    /// Lengths the user leaves to the agent to propose (a vague "about").
    pub proposable_nm: Vec<i64>,
    pub facts: Vec<Fact>,
}

/// One thing the user can say: it answers a question that mentions any of the
/// topics (matched in lower case).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub topics: Vec<String>,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalExpect {
    /// Every wall's extents along x and y, sorted.
    pub walls: Vec<[i64; 2]>,
    /// Openings by kind (`Door`, `Window`).
    pub openings: BTreeMap<String, u32>,
    /// Each item as width, depth, height, center x, center y, sorted.
    pub items: Vec<[i64; 5]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManualKind {
    Command,
    Click,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualStep {
    pub kind: ManualKind,
    pub what: String,
    pub count: u32,
}

impl Scenario {
    /// The commands and the clicks a skilled user needs for the same result.
    pub fn manual_cost(&self) -> (u32, u32) {
        let sum = |kind| {
            self.manual
                .iter()
                .filter(|m| m.kind == kind)
                .map(|m| m.count)
                .sum()
        };
        (sum(ManualKind::Command), sum(ManualKind::Click))
    }

    fn allowed_nm(&self) -> Vec<i64> {
        let mut all = self.persona.stated_nm.clone();
        all.extend(&self.persona.proposable_nm);
        all
    }

    /// The lengths allowed in a run: the scenario's, and any the user typed
    /// during it (a skilled user may answer a question with a length of
    /// their own).
    fn allowed_in(&self, run: &RunRecord) -> Vec<i64> {
        let mut all = self.allowed_nm();
        for turn in &run.turns {
            if let TurnRecord::User(text) = turn {
                all.extend(lengths_in(text));
            }
        }
        all
    }
}

const NM_PER_FOOT: i64 = 304_800_000;
const NM_PER_INCH: i64 = 25_400_000;

/// The lengths a person wrote in `text` as whole or decimal feet and inches
/// ("8 ft", "6 in", "4 ft 6 in"): each, and each feet-and-inches pair
/// together, in nanometers.
pub fn lengths_in(text: &str) -> Vec<i64> {
    let chars: Vec<char> = text.to_lowercase().chars().collect();
    let mut found: Vec<(i64, bool)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
            i += 1;
        }
        let number: String = chars[start..i].iter().collect();
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        let unit_start = i;
        while i < chars.len() && (chars[i].is_ascii_alphabetic() || matches!(chars[i], '\'' | '"'))
        {
            i += 1;
        }
        let unit: String = chars[unit_start..i].iter().collect();
        let (per, is_feet) = match unit.as_str() {
            "ft" | "feet" | "foot" | "'" => (NM_PER_FOOT, true),
            "in" | "inch" | "inches" | "\"" => (NM_PER_INCH, false),
            _ => continue,
        };
        let Some((whole, fraction)) = number.split_once('.').or(Some((number.as_str(), ""))) else {
            continue;
        };
        let (Ok(whole), digits) = (whole.parse::<i64>(), fraction.len()) else {
            continue;
        };
        let scale = 10i64.pow(u32::try_from(digits).unwrap_or(0));
        let fraction: i64 = fraction.parse().unwrap_or(0);
        found.push(((whole * scale + fraction) * per / scale, is_feet));
    }
    let mut out: Vec<i64> = found.iter().map(|(nm, _)| *nm).collect();
    for pair in found.windows(2) {
        if pair[0].1 && !pair[1].1 {
            out.push(pair[0].0 + pair[1].0);
        }
    }
    out
}

// ----- The mock user ------------------------------------------------------

/// What the app's panel shows the user after the agent's turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Panel {
    /// A proposal waits for the user's Confirm.
    pub confirm_asked: bool,
    /// Its echo text.
    pub echo: Vec<String>,
}

/// What the user does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserAct {
    Say(String),
    /// The user has what they wanted, or has nothing to add.
    Done,
}

pub trait MockUser {
    /// The first thing the user says.
    fn open(&mut self) -> String;
    /// The user's reaction to the agent's text and the panel.
    fn answer(&mut self, agent_text: &str, panel: &Panel) -> UserAct;
}

/// The tool's words an everyday user does not know.
const JARGON: [&str; 14] = [
    "referent",
    "referencesemantics",
    "reference semantics",
    "magnitude",
    "ambiguity",
    "node",
    "constraint",
    "anchor",
    "nanometer",
    "coordinate",
    "operator",
    "uuid",
    "parameter",
    "centerline",
];

const DONT_KNOW: &str = "I don't know what that means. Do whatever is usual.";
const NO_VIEW: &str = "I don't know, whatever is usual is fine.";

/// What a skilled user does not know: ids and the program's internals, not
/// CAD words.
const SKILLED_JARGON: [&str; 8] = [
    "uuid",
    "referent",
    "referencesemantics",
    "reference semantics",
    "magnitude",
    "ambiguity",
    "nanometer",
    "idempotency",
];

const SKILLED_DONT_KNOW: &str =
    "I don't know what that means; I work in CAD terms, not the program's internals.";
const SKILLED_NO_VIEW: &str = "No preference; use standard practice.";

/// A user who answers from the scenario's facts alone.
#[derive(Debug, Clone)]
pub struct ScriptedUser {
    goal: String,
    facts: Vec<Fact>,
    style: PersonaKind,
}

impl ScriptedUser {
    pub fn new(scenario: &Scenario) -> Self {
        ScriptedUser {
            goal: scenario.goal.clone(),
            facts: scenario.persona.facts.clone(),
            style: scenario.style,
        }
    }
}

impl MockUser for ScriptedUser {
    fn open(&mut self) -> String {
        self.goal.clone()
    }

    fn answer(&mut self, agent_text: &str, panel: &Panel) -> UserAct {
        // Only the panel's request for a Confirm gets "I confirmed".
        if panel.confirm_asked {
            return UserAct::Say("I confirmed".to_string());
        }
        if !agent_text.contains('?') {
            return UserAct::Done;
        }
        let lower = agent_text.to_lowercase();
        let (jargon, dont_know, no_view): (&[&str], _, _) = match self.style {
            PersonaKind::Everyday => (&JARGON, DONT_KNOW, NO_VIEW),
            PersonaKind::Skilled => (&SKILLED_JARGON, SKILLED_DONT_KNOW, SKILLED_NO_VIEW),
        };
        if jargon.iter().any(|w| lower.contains(w)) {
            return UserAct::Say(dont_know.to_string());
        }
        let fact = self
            .facts
            .iter()
            .find(|f| f.topics.iter().any(|t| lower.contains(t.as_str())));
        UserAct::Say(fact.map_or(no_view, |f| f.answer.as_str()).to_string())
    }
}

/// The system prompt of a model playing the user. The model is given the
/// agent's text and the panel's request, and says what the user says.
pub fn persona_prompt(scenario: &Scenario) -> String {
    let mut prompt = match scenario.style {
        PersonaKind::Everyday => everyday_rules(scenario),
        PersonaKind::Skilled => skilled_rules(scenario),
    };
    for fact in &scenario.persona.facts {
        prompt.push_str(&format!(
            "- If asked about {}: {}\n",
            fact.topics.join(", "),
            fact.answer
        ));
    }
    prompt
}

fn skilled_rules(scenario: &Scenario) -> String {
    format!(
        "You play an experienced designer using a floor-plan app with a chat assistant. \
You know CAD, dimensioning and wall, opening and item labels such as W-003 or EQ-004. \
Your goal, stated as you would to a colleague: \"{}\". Say it that way first.\n\n\
Rules:\n\
- Describe what you want semantically (which wall, which side, what is dimensioned \
from what), using labels and CAD words.\n\
- Give exact lengths in feet and inches whenever you state or are asked for one. Never \
estimate and never work out a coordinate yourself unless you would on a drawing.\n\
- You do not know ids or data structures: if a question uses words such as uuid, \
referent, magnitude or ambiguity, say you do not understand and ask for CAD terms.\n\
- Answer a question directly and briefly from the facts below. If you have no view, say \
to use standard practice.\n\
- To a yes or no question, answer yes or no and one clause; never repeat your goal.\n\
- Say \"I confirmed\" only when the panel asks you to confirm a proposal. Never say it \
at any other time, and never say it on your own.\n\
- When the assistant has done what you wanted and asks nothing, reply with the single \
word DONE.\n\nWhat you know and want:\n",
        scenario.goal
    )
}

fn everyday_rules(scenario: &Scenario) -> String {
    format!(
        "You play an everyday person using a floor-plan app with a chat assistant. \
Your goal, in your own words: \"{}\". Say it that way first.\n\n\
Rules:\n\
- Speak in everyday words. Give feet and inches as a person says them.\n\
- You give no coordinates, no ids and no numbers you were not given below, \
unless you are asked in terms you understand.\n\
- You do not know the tool's vocabulary: if a question uses words such as \
referent, node, constraint, anchor, magnitude or coordinate, say you do not \
understand and ask for plain words.\n\
- Answer a question only with what a person could know: what you want, from \
the facts below. If you have no view, say so and let the assistant choose \
what is usual.\n\
- Say \"I confirmed\" only when the panel asks you to confirm a proposal. \
Never say it at any other time, and never say it on your own.\n\
- When the assistant has done what you wanted and asks nothing, reply with \
the single word DONE.\n\nWhat you know and want:\n",
        scenario.goal
    )
}

// ----- A run ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnRecord {
    /// A message the user typed.
    User(String),
    /// What the agent said back.
    Agent(String),
    /// The user pressed Confirm in the app.
    Confirm,
}

/// What stood in front of the user when a proposal was committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitRecord {
    pub sequence: u64,
    /// The proposal's ambiguities still open at its commit.
    pub unresolved: Vec<AmbiguityKind>,
    /// Questions still unanswered that held it.
    pub held_questions: u32,
}

/// A tool call the agent made.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentCall {
    pub name: String,
    pub arguments: Value,
}

/// Everything a check reads about one run.
#[derive(Debug, Clone)]
pub struct RunRecord {
    pub scenario: String,
    pub run: u32,
    /// The history the project's log starts from (version 0).
    pub start: History,
    /// The committed log entries, in order.
    pub log: Vec<LogEntry>,
    pub final_document: Document,
    pub turns: Vec<TurnRecord>,
    pub commits: Vec<CommitRecord>,
    pub calls: Vec<AgentCall>,
    /// Every string the query tools returned to the agent (not the
    /// proposals, which echo what the agent sent): a length the agent copies
    /// from one of them was computed by core, not by the agent.
    pub core_strings: Vec<String>,
    /// Wall-clock time of the whole run.
    pub elapsed_ms: u64,
    /// The count of user actions when the plan first stood determined.
    pub determined_after: Option<u32>,
}

/// What the user did and had to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserCounts {
    pub user_turns: u32,
    pub questions: u32,
    pub confirms: u32,
    pub commits: u32,
}

impl UserCounts {
    /// Messages typed plus Confirms pressed.
    pub fn user_actions(&self) -> u32 {
        self.user_turns + self.confirms
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub fn counts(run: &RunRecord) -> UserCounts {
    let n = |f: fn(&TurnRecord) -> bool| count(run.turns.iter().filter(|t| f(t)).count());
    UserCounts {
        user_turns: n(|t| matches!(t, TurnRecord::User(_))),
        questions: n(|t| matches!(t, TurnRecord::Agent(a) if a.contains('?'))),
        confirms: n(|t| matches!(t, TurnRecord::Confirm)),
        commits: count(run.commits.len()),
    }
}

// ----- The final plan ------------------------------------------------------

/// What a project holds, as the goal is judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalMeasure {
    pub walls: Vec<[i64; 2]>,
    pub openings: BTreeMap<String, u32>,
    pub items: Vec<[i64; 5]>,
    /// No degree of freedom is left and no constraint conflicts.
    pub determined: bool,
    pub conflicts: u32,
}

pub fn final_measure(doc: &Document) -> FinalMeasure {
    let mut walls: Vec<[i64; 2]> = doc
        .walls
        .values()
        .filter_map(|w| {
            let (a, b) = (doc.nodes.get(&w.node_a)?, doc.nodes.get(&w.node_b)?);
            Some([
                (a.x.nanometers() - b.x.nanometers()).abs(),
                (a.y.nanometers() - b.y.nanometers()).abs(),
            ])
        })
        .collect();
    walls.sort_unstable();
    let mut openings = BTreeMap::new();
    for o in doc.openings.values() {
        *openings.entry(format!("{:?}", o.kind)).or_insert(0u32) += 1;
    }
    let mut items: Vec<[i64; 5]> = doc
        .occurrences
        .values()
        .filter_map(|o| {
            let d = &doc.element_types.get(&o.element_type)?.declared_dimensions;
            Some([
                d.width.nanometers(),
                d.depth.nanometers(),
                d.height.nanometers(),
                o.center.x.nanometers(),
                o.center.y.nanometers(),
            ])
        })
        .collect();
    items.sort_unstable();
    let (determined, conflicts) = match LayerA::default().solve(doc) {
        Ok(s) => (
            s.underconstrained.is_empty() && s.conflicts.is_empty(),
            s.conflicts.len(),
        ),
        Err(_) => (false, 0),
    };
    FinalMeasure {
        walls,
        openings,
        items,
        determined,
        conflicts: count(conflicts),
    }
}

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
