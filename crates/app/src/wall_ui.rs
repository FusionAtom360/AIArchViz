//! The wall tool, and splitting, merging and rotating (T-202b, T-210b, T-211).

use crate::App;
use crate::draw;
use crate::info_ui::wall_label;
use crate::interview;
use crate::join;
use crate::scene::Entity;
use crate::widgets::length_input;
use archviz_core::Action;
use archviz_core::Function;
use archviz_core::Length;
use archviz_core::MergeWalls;
use archviz_core::RotateOccurrence;
use archviz_core::SetWallTop;
use archviz_core::SplitWall;
use archviz_core::Turns;
use archviz_core::Uuid;
use archviz_core::WallTop;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Turns wall mode on or off. On first use in a project without a
    /// storey or datum, proposes them (one proposal).
    pub(crate) fn toggle_walls(&mut self) {
        if self.plan.walls.take().is_some() {
            return;
        }
        self.plan.dimensions = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.leave_split();
        self.plan.walls = Some(draw::WallTool::new());
        let Some(session) = &self.session else {
            return;
        };
        let setup = draw::setup_actions(&session.document());
        if setup.is_empty() {
            return;
        }
        let commands = setup
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                archviz_core::Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        self.propose("Storey and origin datum", commands);
    }

    /// Proposes a drawn run of walls.
    pub(crate) fn propose_run(&mut self, run: &draw::Run) {
        if self.refused_by_pending("Walls") {
            if let Some(tool) = &mut self.plan.walls {
                tool.restore(run);
            }
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let Some(storey) = draw::storey_for(&session.document()) else {
            self.message = "Confirm the storey and origin datum before drawing walls.".to_string();
            return;
        };
        let function = if self.draw_existing {
            Function::Existing
        } else {
            Function::New
        };
        // A typed thickness is the walls' total, the core taking the rest.
        let typed = self.wall_thickness.trim();
        let layers = if typed.is_empty() {
            None
        } else {
            let unit = session.document().project.default_unit;
            let made = crate::dimension::parse_value(typed, unit)
                .and_then(|total| interview::catalog_wall(session.document().project.id, total));
            match made {
                Ok(layers) => Some(layers),
                Err(e) => {
                    self.message = format!("Thickness: {e}");
                    return;
                }
            }
        };
        // Walls drawn into walls split them (T-231); one proposal.
        let (run, mut commands) =
            match join::join_run(&session.document(), storey, run, || session.ids()) {
                Ok(joined) => joined,
                Err(e) => {
                    self.message = format!("Walls: {e}.");
                    return;
                }
            };
        match draw::run_commands_as(&run, storey, function, layers.as_ref(), || session.ids()) {
            Some(walls) => {
                commands.extend(walls);
                self.propose("Walls", commands);
            }
            None => self.message = "Walls must be horizontal or vertical.".to_string(),
        }
    }

    /// Leaves split mode, dropping a clicked point (T-210b).
    pub(crate) fn leave_split(&mut self) {
        self.plan.split = None;
        self.split = None;
    }

    /// Enters split mode for `wall`, or leaves it if it is on (T-210b).
    pub(crate) fn toggle_split(&mut self, wall: Uuid) {
        if self.plan.split.is_some() {
            self.leave_split();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.dimension = None;
        self.split = None;
        self.plan.split = Some(wall);
    }

    /// The offset box of split mode: the wall and end it is measured from,
    /// the offset with its parser echo (5.2), and Propose once it parses
    /// (T-210b).
    pub(crate) fn split_box(&mut self, ui: &mut egui::Ui) {
        if self.plan.split.is_none() {
            self.split = None;
        }
        let (Some(session), Some((point, text))) = (&self.session, &mut self.split) else {
            return;
        };
        let point = *point;
        let label = wall_label(&self.scene, point.wall);
        ui.separator();
        ui.strong(format!(
            "Split {label} from node at ({}, {})",
            format_length(Length::from_nanometers(point.end.0)),
            format_length(Length::from_nanometers(point.end.1))
        ));
        let unit = session.document().project.default_unit;
        let offset = length_input(ui, text, unit, "Propose");
        let cancel = ui.button("Cancel").clicked();
        if cancel {
            self.leave_split();
            self.message = "Split: cancelled.".to_string();
        } else if let Some(offset) = offset
            && !self.refused_by_pending(&format!("Split {label}"))
        {
            self.leave_split();
            self.propose_actions(
                &format!("Split {label}"),
                vec![Action::SplitWall(SplitWall {
                    wall: point.wall,
                    from: point.from,
                    offset,
                    keep_length: true,
                })],
            );
        }
    }

    /// For a selected wall: its total thickness and a box to set it, a
    /// SetWallLayers for this wall alone (a layer set it shares is copied),
    /// through the review panel (T-227).
    pub(crate) fn wall_thickness_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Wall(id))) = (&self.session, self.plan.selected) else {
            return;
        };
        let doc = session.document();
        let Some((wall, set)) = doc
            .walls
            .get(&id)
            .and_then(|w| Some((w, doc.layer_sets.get(&w.layer_set)?)))
        else {
            return;
        };
        let label = wall.label.to_string();
        let mark = if interview::proposed(&set.layers) {
            " (finishes or core Proposed)"
        } else {
            ""
        };
        let total = interview::total(&set.layers)
            .map(format_length)
            .unwrap_or_default();
        ui.separator();
        ui.strong(format!("Thickness: {total}{mark}"));
        let unit = doc.project.default_unit;
        let text = self.typed.entry(format!("{id}/thickness")).or_default();
        let Some(total) = length_input(ui, text, unit, "Set thickness") else {
            return;
        };
        let group = interview::WallGroup {
            walls: vec![(id, label.clone())],
            layers: set.layers.clone(),
        };
        let result = interview::with_total(&group.layers, total)
            .and_then(|layers| interview::set_layers(&group, &layers));
        match result {
            Ok(actions) => self.propose_actions(&format!("Thickness of {label}"), actions),
            Err(e) => self.message = format!("Thickness of {label}: {e}"),
        }
    }

    /// For a selected wall: where its top is, and buttons that propose the
    /// storey height, a typed height or the underside of a roof (SetWallTop,
    /// DEC-22), each through the review panel (T-229). The current top is
    /// shown with the wall's sizes.
    pub(crate) fn wall_top_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Wall(id))) = (&self.session, self.plan.selected) else {
            return;
        };
        let doc = session.document();
        let Some(wall) = doc.walls.get(&id) else {
            return;
        };
        let label = wall.label.to_string();
        let now = wall.top.clone();
        let roofs: Vec<Uuid> = doc
            .roofs
            .iter()
            .filter(|(_, r)| r.storey == wall.storey)
            .map(|(id, _)| *id)
            .collect();
        let unit = doc.project.default_unit;
        let mut chosen: Option<(String, WallTop)> = None;
        ui.separator();
        ui.strong("Top");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    now != WallTop::Storey,
                    egui::Button::new("Top: storey height"),
                )
                .clicked()
            {
                chosen = Some(("the storey height".to_string(), WallTop::Storey));
            }
            for (n, roof) in roofs.iter().enumerate() {
                let text = if roofs.len() == 1 {
                    "Top: follows roof".to_string()
                } else {
                    format!("Top: follows roof {}", n + 1)
                };
                let current = now == WallTop::Roof { roof: *roof };
                if ui.add_enabled(!current, egui::Button::new(text)).clicked() {
                    chosen = Some(("the roof".to_string(), WallTop::Roof { roof: *roof }));
                }
            }
        });
        let text = self.typed.entry(format!("{id}/top-height")).or_default();
        if let Some(height) = length_input(ui, text, unit, "Set height") {
            chosen = Some((
                format!("a height of {}", format_length(height)),
                WallTop::Height {
                    height: archviz_core::Sourced {
                        value: height,
                        source: archviz_core::Source::UserStated,
                    },
                },
            ));
        }
        if let Some((what, top)) = chosen {
            self.propose_actions(
                &format!("Top of {label}: {what}"),
                vec![Action::SetWallTop(SetWallTop { wall: id, top })],
            );
        }
    }

    /// For a selected wall: Split, and "Merge with W-xxx" for each wall
    /// core would merge it with (T-210b).
    pub(crate) fn split_and_merge(&mut self, ui: &mut egui::Ui) {
        let Some(Entity::Wall(id)) = self.plan.selected else {
            return;
        };
        let merges = self.merge_candidates(id);
        let mut merge = None;
        let splitting = self.plan.split == Some(id);
        let mut split = false;
        ui.horizontal_wrapped(|ui| {
            split = ui
                .add(egui::Button::selectable(splitting, "Split"))
                .on_hover_text(crate::shortcuts::hover(
                    "Click the point on the wall to split it at, then Propose",
                    crate::shortcuts::Command::Split,
                ))
                .clicked();
            for (other, label) in &merges {
                if ui.button(format!("Merge with {label}")).clicked() {
                    merge = Some(*other);
                }
            }
        });
        if split {
            self.toggle_split(id);
        }
        if let Some(other) = merge {
            let what = format!(
                "Merge {} with {}",
                wall_label(&self.scene, id),
                wall_label(&self.scene, other)
            );
            if self.refused_by_pending(&what) {
                return;
            }
            self.leave_split();
            self.propose_actions(
                &what,
                vec![Action::MergeWalls(MergeWalls { walls: [id, other] })],
            );
        }
    }

    /// For a selected Floor occurrence: rotate 90° left, 90° right or 180°
    /// about its center, each through the review panel (T-211).
    pub(crate) fn rotate_buttons(&mut self, ui: &mut egui::Ui) {
        let Some(Entity::Occurrence(id)) = self.plan.selected else {
            return;
        };
        let Some((_, Ok(scene))) = &self.scene else {
            return;
        };
        let Some(item) = scene.occurrences.iter().find(|o| o.id == id && o.floor) else {
            return;
        };
        let label = item.label.clone();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for (text, turns) in ROTATIONS {
                if ui.button(text).clicked() {
                    chosen = Some((text, turns));
                }
            }
        });
        let Some((text, turns)) = chosen else {
            return;
        };
        let Some(turns) = Turns::new(turns) else {
            return;
        };
        self.propose_actions(
            &format!("{text} {label}"),
            vec![Action::RotateOccurrence(RotateOccurrence {
                occurrence: id,
                turns,
            })],
        );
    }

    /// The walls `wall` can be merged with, sorted by label: each wall that
    /// shares a node with it and for which core accepts MergeWalls, proposed
    /// against a copy of the document (nothing is sent or stored). Worked
    /// out once per version and wall.
    pub(crate) fn merge_candidates(&mut self, wall: Uuid) -> Vec<(Uuid, String)> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let version = session.version();
        if let Some((v, w, found)) = &self.merge_preview
            && *v == version
            && *w == wall
        {
            return found.clone();
        }
        let doc = session.document();
        let found = mergeable(&doc, wall);
        self.merge_preview = Some((version, wall, found.clone()));
        found
    }
}

/// Proposes `action` against a copy of `doc`, with command ids derived from
/// `seed` and `slot` (no ids of the session's are used, and nothing is sent
/// or stored).
pub(crate) fn propose_locally(
    doc: &archviz_core::Document,
    seed: Uuid,
    slot: &str,
    action: Action,
) -> Result<archviz_core::Proposal, archviz_core::ProposeError> {
    propose_all_locally(doc, seed, slot, vec![action])
}

/// [`propose_locally`] for several actions as one transaction.
pub(crate) fn propose_all_locally(
    doc: &archviz_core::Document,
    seed: Uuid,
    slot: &str,
    actions: Vec<Action>,
) -> Result<archviz_core::Proposal, archviz_core::ProposeError> {
    let commands = actions
        .into_iter()
        .enumerate()
        .map(|(n, action)| archviz_core::Command {
            id: Uuid::derive(seed, "app", &format!("{slot}-{n}")),
            idempotency_key: Uuid::derive(seed, "app", &format!("{slot}-{n}-key")),
            action,
        })
        .collect();
    let history = archviz_core::History::new(doc.clone());
    archviz_core::propose(
        &history,
        &archviz_core::ProposedAction::Commands { commands },
    )
}

/// The walls `wall` can be merged with, sorted by label: each wall that
/// shares a node with it and for which core accepts MergeWalls (T-210b).
/// Core refuses walls that share no node, so no other wall is tried.
pub(crate) fn mergeable(doc: &archviz_core::Document, wall: Uuid) -> Vec<(Uuid, String)> {
    let ends = doc.walls.get(&wall).map(|w| [w.node_a, w.node_b]);
    let mut found: Vec<(Uuid, String)> = doc
        .walls
        .iter()
        .filter(|(other, w)| {
            **other != wall && ends.is_some_and(|e| e.contains(&w.node_a) || e.contains(&w.node_b))
        })
        .filter(|(other, _)| {
            let action = Action::MergeWalls(MergeWalls {
                walls: [wall, **other],
            });
            propose_locally(doc, **other, "merge-preview", action).is_ok()
        })
        .map(|(other, w)| (*other, w.label.to_string()))
        .collect();
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

/// The rotate buttons and their counterclockwise quarter turns (T-211).
pub(crate) const ROTATIONS: [(&str, u8); 3] = [
    ("Rotate 90° left", 1),
    ("Rotate 90° right", 3),
    ("Rotate 180°", 2),
];

#[cfg(test)]
mod tests;
