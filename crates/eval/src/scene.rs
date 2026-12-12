//! Scenes the cases run against: a fixture script replayed through core.
//!
//! A script is the format of `fixtures/<name>/commands.txt`: a `new` line,
//! then `apply` lines, each `<subcommand> <request JSON>`. Replay is
//! `propose` then `commit` with a fixed timestamp and actor, so a scene is
//! the same document every time.

use archviz_core::{
    Building, ConstraintKind, Document, History, Project, ProjectUnit, ProposedAction, Reference,
    Uuid, commit, propose,
};
use serde::Deserialize;

use crate::EvalError;

const SHOP: &str = include_str!("../../../fixtures/shop/commands.txt");
const L_ROOM: &str = include_str!("../../../fixtures/l-room/commands.txt");
const NAMES: &str = include_str!("../scenes/names.txt");
const DIMS: &str = include_str!("../scenes/dims.txt");
const BLANK: &str = include_str!("../scenes/blank.txt");
const SHELL: &str = include_str!("../scenes/shell.txt");
const ROOM: &str = include_str!("../scenes/room.txt");

/// A replayed scene.
#[derive(Debug, Clone)]
pub struct Scene {
    pub history: History,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewLine {
    name: String,
    building: String,
    project_id: Uuid,
    building_id: Uuid,
}

#[derive(Deserialize)]
struct ApplyLine {
    action: ProposedAction,
}

impl Scene {
    /// One of the scenes this crate ships: `shop`, `l-room`, `names`, `dims`,
    /// `blank`, or the 12 by 14 ft room as `shell` (undimensioned) and
    /// `room` (dimensioned and anchored).
    pub fn named(name: &str) -> Result<Scene, EvalError> {
        let script = match name {
            "shop" => SHOP,
            "l-room" => L_ROOM,
            "names" => NAMES,
            "dims" => DIMS,
            "blank" => BLANK,
            "shell" => SHELL,
            "room" => ROOM,
            other => return Err(EvalError::UnknownScene(other.to_string())),
        };
        Scene::from_script(script)
    }

    /// Replays `script`; the first non-comment line must be `new`.
    pub fn from_script(script: &str) -> Result<Scene, EvalError> {
        let mut history: Option<History> = None;
        for (index, line) in script.lines().enumerate() {
            let number = index + 1;
            let fail = |why: String| EvalError::Script { line: number, why };
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
            match (sub, history.as_mut()) {
                ("new", None) => {
                    let n: NewLine = serde_json::from_str(json).map_err(|e| fail(e.to_string()))?;
                    history = Some(History::new(Document::new(
                        Project {
                            id: n.project_id,
                            name: n.name,
                            default_unit: ProjectUnit::Inches,
                        },
                        Building {
                            id: n.building_id,
                            name: n.building,
                        },
                    )));
                }
                ("apply", Some(h)) => {
                    let a: ApplyLine =
                        serde_json::from_str(json).map_err(|e| fail(e.to_string()))?;
                    let proposal = propose(h, &a.action).map_err(|e| fail(e.to_string()))?;
                    commit(h, &proposal, i64::try_from(number).unwrap_or(0), "eval")
                        .map_err(|e| fail(e.to_string()))?;
                }
                (other, _) => return Err(fail(format!("unexpected line {other:?}"))),
            }
        }
        history
            .map(|history| Scene { history })
            .ok_or(EvalError::Script {
                line: 0,
                why: "the script has no new line".to_string(),
            })
    }

    /// The scene with its last `commits` commits undone.
    pub fn undone(mut self, commits: u32) -> Result<Scene, EvalError> {
        let fail = |why: String| EvalError::Script { line: 0, why };
        for _ in 0..commits {
            let proposal =
                propose(&self.history, &ProposedAction::Undo).map_err(|e| fail(e.to_string()))?;
            commit(&mut self.history, &proposal, 0, "eval").map_err(|e| fail(e.to_string()))?;
        }
        Ok(self)
    }

    /// The id a case file's label stands for:
    /// - `W-003`, `EQ-005`: that wall or occurrence;
    /// - `W-003.a`, `W-003.b`: the wall's start or end node;
    /// - `type:NAME`, `storey:NAME`: the element type or storey so named;
    /// - `dim:A:B`: the distance constraint between A and B, each a wall
    ///   label or a datum name.
    pub fn resolve_label(&self, label: &str) -> Option<Uuid> {
        let doc = self.history.document();
        if let Some(name) = label.strip_prefix("type:") {
            let mut types = doc.element_types.iter();
            return types.find(|(_, t)| t.name == name).map(|(id, _)| *id);
        }
        if let Some(name) = label.strip_prefix("storey:") {
            let mut storeys = doc.storeys.iter();
            return storeys.find(|(_, s)| s.name == name).map(|(id, _)| *id);
        }
        if let Some(ends) = label.strip_prefix("dim:") {
            let (a, b) = ends.split_once(':')?;
            return self.distance_between(a, b);
        }
        if let Some((wall, end)) = label.split_once('.') {
            let wall = doc.walls.get(&self.resolve_label(wall)?)?;
            return match end {
                "a" => Some(wall.node_a),
                "b" => Some(wall.node_b),
                _ => None,
            };
        }
        let walls = doc.walls.iter().map(|(id, w)| (*id, w.label.to_string()));
        let items = doc
            .occurrences
            .iter()
            .map(|(id, o)| (*id, o.label.to_string()));
        walls
            .chain(items)
            .find(|(_, l)| l == label)
            .map(|(id, _)| id)
    }

    fn distance_between(&self, a: &str, b: &str) -> Option<Uuid> {
        let doc = self.history.document();
        let name = |r: &Reference| match r {
            Reference::WallCenter { wall } => doc.walls.get(wall).map(|w| w.label.to_string()),
            Reference::Datum { datum } => doc.datums.get(datum).map(|d| d.name.clone()),
            _ => None,
        };
        doc.constraints.iter().find_map(|(id, c)| {
            let ConstraintKind::Distance { a: from, b: to, .. } = &c.kind else {
                return None;
            };
            let (from, to) = (name(from)?, name(to)?);
            ((from == a && to == b) || (from == b && to == a)).then_some(*id)
        })
    }
}
