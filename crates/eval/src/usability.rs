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
    AmbiguityKind, Document, FreeClass, History, InputContext, LayerA, LogEntry, ProjectUnit,
    Solver, parse_length,
};
use serde::Deserialize;
use serde_json::Value;

use crate::EvalError;

mod checks;
mod user;

pub use checks::*;
pub use user::*;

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
    /// No degree of freedom is left, placed items apart (T-577), and no
    /// constraint conflicts.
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
            s.underconstrained.iter().all(FreeClass::holds_only_items) && s.conflicts.is_empty(),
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
