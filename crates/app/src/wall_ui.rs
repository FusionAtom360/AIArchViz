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
mod tests {
    use crate::App;
    use crate::scene::Entity;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::Action;
    use archviz_core::Length;
    use archviz_core::SplitWall;
    use archviz_core::format_length;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::vec2;

    /// T-210b Done when: a user splits a wall at a typed offset and the
    /// committed node lies exactly at that offset, from fractional pointer
    /// positions; once accepting the clicked offset and once retyping it.
    #[test]
    fn splitting_a_wall_puts_the_node_exactly_at_the_offset() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("split-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        assert!(!click_on(&ctx, &mut app, "Split"));
        assert_eq!(app.plan.split, Some(wall.id));
        assert!(
            app.status()
                .starts_with("Split W-008: click the point on the wall to split it at"),
            "{}",
            app.status()
        );

        // Several fractional positions: each shows and fills a grid offset
        // from the nearer end.
        for (fraction, nudge) in [
            ((1, 7), vec2(0.37, 0.41)),
            ((5, 8), vec2(-0.29, 0.13)),
            ((2, 3), vec2(0.5, -0.77)),
        ] {
            click_split_point(&ctx, &mut app, &wall, fraction, nudge);
            assert!(app.pending.is_none(), "a click proposes nothing");
        }

        // 1. Accept the clicked offset: the node lies exactly there.
        let point = click_split_point(&ctx, &mut app, &wall, (3, 10), vec2(0.23, 0.61));
        let shown = format_length(point.offset);
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| *t == format!("reads as {shown}")),
            "the parser echo is drawn"
        );
        assert!(!click_on(&ctx, &mut app, "Propose"));
        assert!(app.plan.split.is_none() && app.split.is_none());
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert_eq!(what, "Split W-008");
        let echo = review.echo.first().cloned().unwrap_or_default();
        assert!(
            echo.starts_with(&format!("Split W-008 at {shown} from node at")),
            "{echo}"
        );
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        assert_split_at(&doc, &document(&app), wall.id, point.from, point.offset);

        // Undo it from the command line.
        let args = ["undo".to_string(), dir.display().to_string()];
        let (out, code) = archviz_cli::host::run_client(&args, "", &mut Unused);
        assert_eq!(code, 0, "{out}");
        assert_eq!(canonical(&app), before);

        // 2. Retype the offset: the node lies exactly at the typed value.
        texts(&ctx, &mut app);
        app.plan.selected = Some(Entity::Wall(wall.id));
        assert!(!click_on(&ctx, &mut app, "Split"));
        let point = click_split_point(&ctx, &mut app, &wall, (9, 10), vec2(-0.45, 0.05));
        if let Some((_, text)) = &mut app.split {
            *text = "2'-3 5/16\"".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "reads as 2'-3 5/16\""),
            "the parser echo is drawn"
        );
        assert!(!click_on(&ctx, &mut app, "Propose"));
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let typed = Length::from_nanometers(27 * 25_400_000 + 5 * 25_400_000 / 16);
        assert_split_at(&doc, &document(&app), wall.id, point.from, typed);
    }

    /// T-210b Done when: Esc leaves split mode with nothing proposed, before
    /// and after a click; so does Cancel. Since T-234 (Q-97 (1)) Esc after a
    /// click first drops the point, and leaves the mode on the next press.
    #[test]
    fn esc_leaves_split_mode_with_nothing_proposed() {
        let ctx = context();
        let mut app = App::new();
        let (dir, _) = shop("split-esc");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let version = app.session.as_ref().map(Session::version);
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        let pointer = Pos2::new(1200.0, 600.0);

        // Before a click.
        click_on(&ctx, &mut app, "Split");
        assert_eq!(app.plan.split, Some(wall.id));
        shapes_after(&ctx, &mut app, pointer, escape_press());
        assert!(app.plan.split.is_none() && app.split.is_none());

        // After a click.
        click_on(&ctx, &mut app, "Split");
        click_split_point(&ctx, &mut app, &wall, (1, 3), vec2(0.3, 0.3));
        shapes_after(&ctx, &mut app, pointer, escape_press());
        assert!(app.plan.split.is_some() && app.split.is_none());
        shapes_after(&ctx, &mut app, pointer, escape_press());
        assert!(app.plan.split.is_none() && app.split.is_none());
        assert!(app.plan.split_hover.is_none());
        assert!(!app.status().starts_with("Split W-008"), "{}", app.status());

        // Cancel.
        click_on(&ctx, &mut app, "Split");
        click_split_point(&ctx, &mut app, &wall, (1, 3), vec2(0.3, 0.3));
        click_on(&ctx, &mut app, "Cancel");
        assert!(app.plan.split.is_none() && app.split.is_none());

        assert!(app.pending.is_none());
        assert_eq!(canonical(&app), before);
        assert_eq!(app.session.as_ref().map(Session::version), version);
    }

    /// T-210b Done when: on the shop fixture the Merge buttons appear
    /// exactly for the walls core would accept, checked against every other
    /// wall; before and after W-008 is split, when the halves can be merged
    /// back. Merging them through the button gives back the shop.
    #[test]
    fn merge_buttons_appear_exactly_for_the_walls_core_accepts() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("merge-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        for id in doc.walls.keys() {
            assert_eq!(
                merge_buttons(&ctx, &mut app, *id),
                core_merges(&doc, *id),
                "{id}"
            );
        }

        // Split W-008; its halves merge, and nothing else changes.
        let wall = wall_shape(&app, "W-008");
        app.propose_actions(
            "Split W-008",
            vec![Action::SplitWall(SplitWall {
                wall: wall.id,
                from: archviz_core::WallEnd::NodeA,
                offset: Length::from_nanometers(104 * 25_400_000),
                keep_length: true,
            })],
        );
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let split = document(&app);
        let mut accepted = 0;
        for id in split.walls.keys() {
            let want = core_merges(&split, *id);
            accepted += want.len();
            assert_eq!(merge_buttons(&ctx, &mut app, *id), want, "{id}");
        }
        assert!(accepted >= 2, "the halves can be merged");
        let half = wall_shape(&app, "W-016");
        assert_eq!(merge_buttons(&ctx, &mut app, half.id), ["W-008"]);
        assert_eq!(merge_buttons(&ctx, &mut app, wall.id), ["W-016"]);

        // Merge with W-016 goes through the review panel.
        assert!(!click_on(&ctx, &mut app, "Merge with W-016"));
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert_eq!(what, "Merge W-008 with W-016");
        let confirmed = review.clone().confirm();
        let command = &confirmed.pending().action["commands"][0];
        assert_eq!(command["kind"], "merge_walls", "{command}");
        assert_eq!(split, document(&app), "nothing commits until Confirm");
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let merged = document(&app);
        assert_eq!(merged.walls, doc.walls);
        assert_eq!(merged.nodes, doc.nodes);
        assert_eq!(merged.constraints, doc.constraints);
        assert_eq!(merged.openings, doc.openings);
    }

    /// T-211 Done when: the app's buttons propose the matching command. A
    /// selected Floor occurrence of the shop shows the three buttons; each
    /// proposes RotateOccurrence for exactly it with 1 (left), 3 (right) or
    /// 2 (180°) counterclockwise quarter turns through the review panel,
    /// and nothing commits until Confirm. A selected wall shows none.
    #[test]
    fn rotate_buttons_propose_the_matching_command() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("rotate-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let rotate_texts = |ctx: &Context, app: &mut App| -> Vec<String> {
            texts(ctx, app)
                .into_iter()
                .map(|(t, _)| t)
                .filter(|t| t.starts_with("Rotate "))
                .collect()
        };
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        assert!(rotate_texts(&ctx, &mut app).is_empty());

        let (id, item) = doc
            .occurrences
            .iter()
            .find(|(_, o)| matches!(o.placement, archviz_core::Placement::Floor { .. }))
            .unwrap_or_else(|| panic!("the shop has floor items"));
        let label = item.label.to_string();
        let start = floor_rotation(&doc, *id).unwrap_or_default();
        app.plan.selected = Some(Entity::Occurrence(*id));
        assert_eq!(
            rotate_texts(&ctx, &mut app),
            ["Rotate 90° left", "Rotate 90° right", "Rotate 180°"]
        );
        for (text, turns) in [
            ("Rotate 90° left", 1),
            ("Rotate 90° right", 3),
            ("Rotate 180°", 2),
        ] {
            app.pending = None;
            assert!(!click_on(&ctx, &mut app, text));
            let (what, review) = app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{text}: {}", app.status()));
            assert_eq!(what, &format!("{text} {label}"));
            let confirmed = review.clone().confirm();
            let command = &confirmed.pending().action["commands"][0];
            assert_eq!(command["kind"], "rotate_occurrence", "{command}");
            assert_eq!(command["args"]["occurrence"], id.to_string(), "{command}");
            assert_eq!(command["args"]["turns"], turns, "{command}");
            assert_eq!(canonical(&app), before, "nothing commits until Confirm");
        }
        // Confirm the last (180°): the item turns, its center stays.
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let after = document(&app);
        assert_eq!(floor_rotation(&after, *id), Some((start + 2) % 4));
        assert_eq!(
            after.occurrences.get(id).map(|o| o.center),
            Some(item.center)
        );
    }

    /// Draws `points` as one run in the wall tool by clicking where each is
    /// drawn, finishes it with Enter, and confirms the proposal. Returns the
    /// review's violations.
    fn draw_run(ctx: &Context, app: &mut App, points: &[(i64, i64)]) -> Vec<String> {
        let _ = texts(ctx, app);
        for &p in points {
            let at = app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
            click_at(ctx, app, at);
        }
        let last = points.last().copied().unwrap_or_default();
        let at = app
            .plan
            .screen_of(last)
            .unwrap_or_else(|| panic!("not drawn"));
        shapes_after(ctx, app, at, vec![key(eframe::egui::Key::Enter)]);
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("no proposal: {}", app.status()));
        assert_eq!(what, "Walls");
        let violations = review.violations.clone();
        confirm_offscreen(app);
        violations
    }

    fn walls_app(tag: &str) -> (Context, App) {
        let ctx = context();
        let mut app = App::new();
        fresh_project(&mut app, tag);
        let _ = texts(&ctx, &mut app);
        app.toggle_walls();
        confirm_offscreen(&mut app);
        assert!(app.plan.walls.is_some());
        (ctx, app)
    }

    const FOOT: i64 = 304_800_000;

    /// A footprint list that ignores ids and labels.
    fn footprints(app: &App) -> Vec<Vec<(i64, i64)>> {
        let scene = crate::scene::Scene::build(&document(app)).unwrap_or_else(|e| panic!("{e}"));
        let mut out: Vec<Vec<(i64, i64)>> =
            scene.walls.iter().map(|w| w.footprint.clone()).collect();
        out.sort();
        out
    }

    /// T-224 Done when: two runs drawn one after the other, the second
    /// starting at the first's end, commit with one shared node and an L
    /// join, with no WallOverlap violation; a rectangle drawn as two
    /// L-shaped runs equals one drawn in a single run apart from ids and
    /// labels.
    #[test]
    fn walls_drawn_separately_share_the_node_where_they_meet() {
        let a = (0, 0);
        let b = (16 * FOOT, 0);
        let c = (16 * FOOT, 12 * FOOT);
        let d = (0, 12 * FOOT);

        let (ctx, mut app) = walls_app("join-two-runs");
        assert!(draw_run(&ctx, &mut app, &[a, b, c]).is_empty());
        let first = document(&app);
        assert_eq!((first.nodes.len(), first.walls.len()), (3, 2));

        // The node under the pointer is highlighted while drawing.
        let _ = texts(&ctx, &mut app);
        let on_c = app.plan.screen_of(c).unwrap_or_else(|| panic!());
        let shapes = shapes_after(&ctx, &mut app, on_c, Vec::new());
        assert!(crate::plan_view::tests::drawn(
            &shapes,
            crate::plan_view::NODE
        ));
        let off = app
            .plan
            .screen_of((8 * FOOT, 6 * FOOT))
            .unwrap_or_else(|| panic!());
        let shapes = shapes_after(&ctx, &mut app, off, Vec::new());
        assert!(!crate::plan_view::tests::drawn(
            &shapes,
            crate::plan_view::NODE
        ));

        // The second run starts at the first's end and ends on its start.
        let violations = draw_run(&ctx, &mut app, &[c, d, a]);
        assert!(violations.is_empty(), "{violations:?}");
        let two = document(&app);
        assert_eq!((two.nodes.len(), two.walls.len()), (4, 4), "no node twice");
        for node in two.nodes.values() {
            assert_eq!(node.join, archviz_core::JoinType::L, "{node:?}");
        }
        let mut joined = std::collections::BTreeMap::new();
        for w in two.walls.values() {
            *joined.entry(w.node_a).or_insert(0) += 1;
            *joined.entry(w.node_b).or_insert(0) += 1;
        }
        assert!(joined.values().all(|n| *n == 2), "{joined:?}");
        let found = archviz_core::validate(&two, archviz_core::MIN_JAMB_DISTANCE)
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(
            !found
                .iter()
                .any(|v| v.key.kind == archviz_core::ViolationKind::WallOverlap),
            "{found:?}"
        );

        // The same rectangle in one run.
        let (ctx, mut one) = walls_app("join-one-run");
        assert!(draw_run(&ctx, &mut one, &[a, b, c, d, a]).is_empty());
        assert_eq!(document(&one).walls.len(), 4);
        assert_eq!(footprints(&app), footprints(&one));
    }

    const INCH: i64 = 25_400_000;

    fn shed() -> [(i64, i64); 5] {
        let (a, b) = ((0, 0), (16 * FOOT, 0));
        let (c, d) = ((16 * FOOT, 12 * FOOT), (0, 12 * FOOT));
        [a, b, c, d, a]
    }

    /// The panel's rows, read from the interview the app last ran.
    fn panel_rows(ctx: &Context, app: &mut App) -> Vec<crate::interview::Row> {
        let _ = texts(ctx, app);
        let Some((_, params, _)) = &app.checked else {
            panic!("the interview ran");
        };
        crate::interview::items(&document(app), params)
    }

    /// A few frames in a window tall enough for the whole panel, with
    /// `events` in the first; the texts of the last.
    fn tall_frames(
        ctx: &Context,
        app: &mut App,
        events: Vec<eframe::egui::Event>,
        pointer: Pos2,
    ) -> Vec<(String, eframe::egui::Rect)> {
        let mut raw = input(pointer);
        raw.screen_rect = Some(eframe::egui::Rect::from_min_size(
            Pos2::ZERO,
            vec2(1600.0, 4000.0),
        ));
        raw.events.extend(events);
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
            o.textures_delta.clear();
            raw.events.truncate(1);
            shapes = o.shapes;
        }
        let mut out = Vec::new();
        for clipped in shapes {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    /// The rows about a wall's thickness: its layers and reference line.
    fn thickness_rows(rows: &[crate::interview::Row]) -> Vec<&crate::interview::Row> {
        rows.iter()
            .filter(|r| r.sentence.contains(" layer ") || r.sentence.contains("reference line"))
            .collect()
    }

    fn param_count(app: &App) -> usize {
        let Some((_, params, _)) = &app.checked else {
            panic!("the interview ran");
        };
        params["parameters"].as_array().map_or(0, Vec::len)
    }

    /// T-227 Done when: drawing the G-5 shed (existing walls) with 6" in the
    /// Thickness box commits four walls whose total thickness is 6"
    /// UserStated, and leaves no row for the total in the panel.
    #[test]
    fn a_typed_thickness_draws_the_walls_at_that_total() {
        let (ctx, mut app) = walls_app("thickness-drawn");
        app.draw_existing = true;
        app.wall_thickness = "6\"".to_string();
        assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
        let doc = document(&app);
        assert_eq!(doc.walls.len(), 4);
        for w in doc.walls.values() {
            let set = doc.layer_sets.get(&w.layer_set).unwrap_or_else(|| panic!());
            let sum: i64 = set
                .layers
                .iter()
                .map(|l| l.thickness.value.nanometers())
                .sum();
            assert_eq!(sum, 6 * INCH);
            let core = set
                .layers
                .iter()
                .find(|l| l.core)
                .unwrap_or_else(|| panic!());
            assert_eq!(core.thickness.value.nanometers(), 5 * INCH);
            assert_eq!(core.thickness.source, archviz_core::Source::UserStated);
            assert_eq!(w.left_extent.value.nanometers(), 3 * INCH);
            assert_eq!(w.function, archviz_core::Function::Existing);
        }
        let rows = panel_rows(&ctx, &mut app);
        assert!(
            rows.iter()
                .all(|r| !r.sentence.contains("(core)") && !r.sentence.contains("reference")),
            "{rows:?}"
        );
        // Q-96 (a): the 1/2" finishes are still the catalog's, still asked.
        assert_eq!(thickness_rows(&rows).len(), 8, "{rows:?}");
        let drawn = texts(&ctx, &mut app);
        assert!(!drawn.iter().any(|(t, _)| t.contains("(core)")));
    }

    /// T-245 done when: drawing the G-5 shed's rectangle (existing walls,
    /// 6" thick) shows its four walls in the proposed color before Confirm
    /// and none in the normal color. Tested on the drawn shapes.
    #[test]
    fn the_shed_drawn_shows_its_four_walls_proposed_before_confirm() {
        use crate::plan_view::tests::{outlines, same_box};
        use crate::plan_view::{DEMOLISHED, EXISTING, PROPOSED};
        let (ctx, mut app) = walls_app("shed-proposed");
        app.draw_existing = true;
        app.wall_thickness = "6\"".to_string();
        let _ = texts(&ctx, &mut app);
        for p in shed() {
            let at = app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
            click_at(&ctx, &mut app, at);
        }
        let at = app
            .plan
            .screen_of(shed()[4])
            .unwrap_or_else(|| panic!("not drawn"));
        shapes_after(&ctx, &mut app, at, vec![key(eframe::egui::Key::Enter)]);
        assert!(app.pending.is_some(), "{}", app.status());
        assert!(document(&app).walls.is_empty(), "not confirmed yet");
        let shapes = shapes_after(&ctx, &mut app, at, Vec::new());

        let proposal = app
            .plan
            .proposal
            .as_ref()
            .unwrap_or_else(|| panic!("no preview"));
        assert_eq!(proposal.after.walls.len(), 4);
        assert_eq!(proposal.added.len(), 4);
        let all = outlines(&shapes);
        let proposed: Vec<_> = all.iter().filter(|(_, _, c)| *c == PROPOSED).collect();
        assert_eq!(proposed.len(), 4, "{all:?}");
        for w in &proposal.after.walls {
            let corners: Vec<Pos2> = w
                .footprint
                .iter()
                .map(|p| app.plan.screen_of(*p).unwrap_or_else(|| panic!("off")))
                .collect();
            assert!(
                proposed.iter().any(|(p, _, _)| same_box(p, &corners)),
                "{} is drawn proposed",
                w.label
            );
        }
        // None in the normal color: existing, new (either theme), demolished.
        for normal in [
            EXISTING,
            DEMOLISHED,
            eframe::egui::Color32::from_gray(30),
            eframe::egui::Color32::from_gray(220),
        ] {
            assert!(
                !all.iter().any(|(_, _, c)| *c == normal),
                "an outline in {normal:?}"
            );
        }
    }

    #[test]
    fn a_thickness_that_does_not_read_draws_nothing() {
        let (ctx, mut app) = walls_app("thickness-bad");
        app.wall_thickness = "thick".to_string();
        let _ = texts(&ctx, &mut app);
        for p in [(0, 0), (4 * FOOT, 0)] {
            let at = app.plan.screen_of(p).unwrap_or_else(|| panic!());
            click_at(&ctx, &mut app, at);
        }
        let at = app
            .plan
            .screen_of((4 * FOOT, 0))
            .unwrap_or_else(|| panic!());
        shapes_after(&ctx, &mut app, at, vec![key(eframe::egui::Key::Enter)]);
        assert!(app.pending.is_none());
        assert!(app.message.starts_with("Thickness:"), "{}", app.message);
    }

    /// T-227 Done when: every row corresponds to one `required_parameters()`
    /// item and stating its value removes it; setting a selected wall's
    /// thickness changes only that wall.
    #[test]
    fn stating_a_walls_thickness_removes_its_rows_and_only_its_own() {
        let (ctx, mut app) = walls_app("thickness-selected");
        assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
        let before = document(&app);
        let rows = panel_rows(&ctx, &mut app);
        assert_eq!(rows.len(), param_count(&app), "one row per item");
        assert_eq!(
            thickness_rows(&rows).len(),
            16,
            "three layers and a reference line, four walls"
        );

        let first = wall_id(&before, "W-001");
        app.plan.selected = Some(Entity::Wall(first));
        app.typed
            .insert(format!("{first}/thickness"), "6\"".to_string());
        assert!(click_on(&ctx, &mut app, "Set thickness") || app.pending.is_some());
        confirm_offscreen(&mut app);

        let after = document(&app);
        let rows_after = panel_rows(&ctx, &mut app);
        assert_eq!(rows_after.len(), param_count(&app));
        assert_eq!(
            thickness_rows(&rows_after).len(),
            14,
            "its core and reference line are stated"
        );
        assert_eq!(rows_after.len() + 2, rows.len());
        assert!(
            !rows_after
                .iter()
                .any(|r| r.sentence.starts_with("W-001") && r.sentence.contains("(core)")),
            "{rows_after:?}"
        );
        for (id, w) in &after.walls {
            let set =
                |d: &archviz_core::Document| d.layer_sets.get(&d.walls[id].layer_set).cloned();
            if *id == first {
                let sum: i64 = set(&after)
                    .unwrap_or_else(|| panic!())
                    .layers
                    .iter()
                    .map(|l| l.thickness.value.nanometers())
                    .sum();
                assert_eq!(sum, 6 * INCH);
            } else {
                assert_eq!(set(&after), set(&before), "{}", w.label);
                assert_eq!(w.left_extent, before.walls[id].left_extent);
            }
        }
    }

    /// T-227 Done when: each row's Select button selects its entity.
    #[test]
    fn each_rows_select_button_selects_its_entity() {
        let (ctx, mut app) = walls_app("thickness-select");
        assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
        let rows = panel_rows(&ctx, &mut app);
        assert!(!rows.is_empty());
        for (i, row) in rows.iter().enumerate() {
            // A storey has no entity on the plan to select.
            let Some(entity) = row.select else {
                assert!(row.sentence.starts_with("storeys"), "{row:?}");
                continue;
            };
            assert!(matches!(entity, Entity::Wall(_)), "{row:?}");
            app.plan.selected = None;
            let drawn = tall_frames(&ctx, &mut app, Vec::new(), Pos2::ZERO);
            let (_, rect) = drawn
                .iter()
                .filter(|(t, _)| t == "Select")
                .nth(i)
                .unwrap_or_else(|| panic!("no Select button {i}"));
            let at = rect.center();
            for pressed in [true, false] {
                let press = eframe::egui::Event::PointerButton {
                    pos: at,
                    button: eframe::egui::PointerButton::Primary,
                    pressed,
                    modifiers: eframe::egui::Modifiers::default(),
                };
                tall_frames(&ctx, &mut app, vec![press], at);
            }
            assert_eq!(app.plan.selected, Some(entity), "row {i}: {}", row.sentence);
        }
    }

    /// A shed of existing walls, drawn and committed.
    fn shed_app(tag: &str) -> (Context, App) {
        let (ctx, mut app) = walls_app(tag);
        app.draw_existing = true;
        assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
        (ctx, app)
    }

    /// How many walls end at each node.
    fn degrees(doc: &archviz_core::Document) -> Vec<usize> {
        doc.nodes
            .keys()
            .map(|n| {
                doc.walls
                    .values()
                    .map(|w| usize::from(w.node_a == *n) + usize::from(w.node_b == *n))
                    .sum()
            })
            .collect()
    }

    fn no_overlap(doc: &archviz_core::Document) {
        let found = archviz_core::validate(doc, archviz_core::MIN_JAMB_DISTANCE)
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(
            !found
                .iter()
                .any(|v| v.key.kind == archviz_core::ViolationKind::WallOverlap),
            "{found:?}"
        );
    }

    /// T-231 Done when: the G-5 interior wall drawn from the north wall's
    /// line to the south wall's line commits with both hosts split and T
    /// joins at both ends, no WallOverlap violation.
    #[test]
    fn an_interior_wall_drawn_between_two_walls_splits_both() {
        let (ctx, mut app) = shed_app("join-interior");
        let before = document(&app);
        assert_eq!((before.nodes.len(), before.walls.len()), (4, 4));
        let x = 6 * FOOT;
        app.draw_existing = false;
        let violations = draw_run(&ctx, &mut app, &[(x, 0), (x, 12 * FOOT)]);
        assert!(violations.is_empty(), "{violations:?}");
        let doc = document(&app);
        // Two hosts split in two, one wall added: 4 + 2 + 1.
        assert_eq!(doc.walls.len(), 7);
        assert_eq!(doc.nodes.len(), 6, "two nodes added, none twice");
        let mut d = degrees(&doc);
        d.sort_unstable();
        assert_eq!(d, [2, 2, 2, 2, 3, 3], "a T at each end of the new wall");
        no_overlap(&doc);
        for n in doc.nodes.values() {
            assert_ne!(n.join, archviz_core::JoinType::Straight, "{n:?}");
        }
    }

    /// T-231 Done when: a crossing gives one X node.
    #[test]
    fn a_wall_drawn_across_a_wall_makes_one_x_node() {
        let (ctx, mut app) = shed_app("join-cross");
        let x = 6 * FOOT;
        app.draw_existing = false;
        let violations = draw_run(&ctx, &mut app, &[(x, 4 * FOOT), (x, 16 * FOOT)]);
        assert!(violations.is_empty(), "{violations:?}");
        let doc = document(&app);
        let mut d = degrees(&doc);
        d.sort_unstable();
        // 4 corners, the cut node on the north wall (4: two halves and two
        // halves of the drawn wall), the start and the far end (1 each).
        assert_eq!(d, [1, 1, 2, 2, 2, 2, 4], "{d:?}");
        assert_eq!(doc.walls.len(), 7);
        no_overlap(&doc);
    }

    /// T-231 Done when: an overlapping collinear segment proposes nothing
    /// and says why.
    #[test]
    fn a_wall_drawn_along_a_wall_is_refused_with_the_reason() {
        let (ctx, mut app) = shed_app("join-overlap");
        let before = document(&app);
        let _ = texts(&ctx, &mut app);
        for p in [(4 * FOOT, 0), (10 * FOOT, 0)] {
            let at = app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
            click_at(&ctx, &mut app, at);
        }
        let at = app
            .plan
            .screen_of((10 * FOOT, 0))
            .unwrap_or_else(|| panic!());
        shapes_after(&ctx, &mut app, at, vec![key(eframe::egui::Key::Enter)]);
        assert!(app.pending.is_none(), "proposed");
        assert!(
            app.message.contains("overlap") && app.message.contains("W-"),
            "{}",
            app.message
        );
        assert_eq!(document(&app), before);
    }
}
