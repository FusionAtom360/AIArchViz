//! Scenes the cases run against: a fixture script replayed through core.
//!
//! A script is the format of `fixtures/<name>/commands.txt`: a `new` line,
//! then `apply` lines, each `<subcommand> <request JSON>`. Replay is
//! `propose` then `commit` with a fixed timestamp and actor, so a scene is
//! the same document every time.

use archviz_core::{
    Building, Document, History, Project, ProjectUnit, ProposedAction, Uuid, commit, propose,
};
use serde::Deserialize;

use crate::EvalError;

const SHOP: &str = include_str!("../../../fixtures/shop/commands.txt");
const L_ROOM: &str = include_str!("../../../fixtures/l-room/commands.txt");
const NAMES: &str = include_str!("../scenes/names.txt");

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
    /// One of the scenes this crate ships: `shop`, `l-room` or `names`.
    pub fn named(name: &str) -> Result<Scene, EvalError> {
        let script = match name {
            "shop" => SHOP,
            "l-room" => L_ROOM,
            "names" => NAMES,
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

    /// The wall or occurrence with this label, such as `W-003`.
    pub fn resolve_label(&self, label: &str) -> Option<Uuid> {
        let doc = self.history.document();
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
}
