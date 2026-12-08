//! The Dimension tool and the selected dimension (T-203, T-204d, T-214).

use crate::App;
use crate::Built;
use crate::dimension;
use crate::widgets::length_input;
use crate::widgets::length_input_with;
use archviz_core::Axis;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Turns dimension mode on or off.
    pub(crate) fn toggle_dimensions(&mut self) {
        if self.plan.dimensions.take().is_some() {
            return;
        }
        self.plan.walls = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.leave_split();
        self.plan.dimensions = Some(dimension::DimensionTool::default());
    }

    /// The dimension box: the two references, the typed value with its
    /// parser echo (5.2), and Propose once the value parses.
    pub(crate) fn dimension_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((pair, text))) = (&self.session, &mut self.dimension) else {
            return;
        };
        let transcribed = &mut self.transcribed;
        ui.separator();
        let axis = match pair.axis {
            Axis::X => "X",
            Axis::Y => "Y",
        };
        ui.strong(format!(
            "Dimension from {} to {} along {axis}",
            pair.a.name, pair.b.name
        ));
        let doc = session.document();
        if doc.underlays.is_empty() {
            *transcribed = false;
        } else {
            ui.checkbox(transcribed, "Transcribed from the underlay")
                .on_hover_text("Read off the paper plan: source Measured, provenance Transcribed.");
        }
        let transcribed = *transcribed;
        let value = length_input(ui, text, doc.project.default_unit, "Propose");
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, dimension::distance_action(&doc, pair, v, transcribed)));
        if cancel {
            self.dimension = None;
        }
        match action {
            Some((v, Ok(action))) => {
                let what = format!("Dimension {}", format_length(v));
                if !self.refused_by_pending(&what) {
                    self.dimension = None;
                    self.propose_actions(&what, vec![action]);
                }
            }
            Some((_, Err(e))) => self.message = format!("Dimension: {e}"),
            None => {}
        }
    }

    /// What a pick in dimension mode did (T-214): the first of a pair is
    /// held by the tool; a pair is typed for; Align and Equal propose at once,
    /// as they have no value; Fixed asks for its value.
    pub(crate) fn picked(&mut self, pick: dimension::Pick) {
        match pick {
            dimension::Pick::First => {}
            dimension::Pick::Ready(pair) => self.dimension = Some((pair, String::new())),
            dimension::Pick::Align(pair) => {
                let what = format!("Align {} with {}", pair.a.name, pair.b.name);
                if self.refused_by_pending(&what) {
                    // The first pick is held again (T-250).
                    if let Some(tool) = &mut self.plan.dimensions {
                        tool.click(Some(pair.a));
                    }
                    return;
                }
                self.propose_actions(&what, vec![dimension::align_action(&pair)]);
            }
            dimension::Pick::Equal([first, second]) => {
                if self.refused_by_pending("Equal dimensions") {
                    if let Some(tool) = &mut self.plan.dimensions {
                        tool.click_dimension(first, true);
                    }
                    return;
                }
                self.propose_actions(
                    "Equal dimensions",
                    vec![dimension::equal_action(first, second)],
                );
            }
            dimension::Pick::Fixed(picked) => self.fixed = Some((picked, String::new())),
            dimension::Pick::Diagonal(pair) => self.diagonal = Some((pair, String::new())),
            dimension::Pick::Refused(why) => self.message = format!("Not picked: {why}."),
        }
    }

    /// Opens the value of the dimension `id` for retyping, as the plan shows
    /// it (a double-click, T-214).
    pub(crate) fn edit_dimension(&mut self, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        match dimension::shown_value(&session.document(), id) {
            Some(value) => {
                self.editing = Some((id, format_length(value)));
                self.fixed = None;
                self.dimension = None;
            }
            None => {
                self.message = "Retype: only a distance or fixed dimension has a value".to_string();
            }
        }
    }

    /// In dimension mode, the kind of dimension to make (T-214).
    pub(crate) fn dimension_kinds(&mut self, ui: &mut egui::Ui) {
        let Some(tool) = &mut self.plan.dimensions else {
            self.fixed = None;
            self.diagonal = None;
            return;
        };
        let mut chosen = None;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Dimension kind:");
            for kind in dimension::Kind::ALL {
                let on = tool.kind() == kind;
                if ui
                    .add(egui::Button::selectable(on, kind.name()))
                    .on_hover_text(match kind {
                        dimension::Kind::Distance => "Two references and a typed value",
                        dimension::Kind::Align => "Two references held to one coordinate",
                        dimension::Kind::Equal => {
                            "Pick two distance dimensions: the second \
                                                   takes the first's value"
                        }
                        dimension::Kind::Fixed => {
                            "One reference and a typed value from the origin datum"
                        }
                        dimension::Kind::Diagonal => {
                            "Pick two points and type the straight length between them: a check \
                             that moves nothing"
                        }
                    })
                    .clicked()
                {
                    chosen = Some(kind);
                }
            }
        });
        if let Some(kind) = chosen {
            tool.set_kind(kind);
            self.dimension = None;
            self.fixed = None;
            self.diagonal = None;
        }
    }

    /// The Fixed box: the reference, its value from the origin datum with
    /// the parser echo (5.2), and Propose once it parses (T-214).
    pub(crate) fn fixed_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((picked, text))) = (&self.session, &mut self.fixed) else {
            return;
        };
        ui.separator();
        ui.strong(format!(
            "Fix {} at a value from the origin datum",
            picked.name
        ));
        let doc = session.document();
        let value = length_input_with(
            ui,
            text,
            doc.project.default_unit,
            "Propose",
            dimension::parse_signed,
        );
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, dimension::fixed_action(&doc, picked, v)));
        let name = picked.name.clone();
        if cancel {
            self.fixed = None;
        }
        match action {
            Some((v, Ok(action))) => {
                let what = format!("Fix {name} at {}", format_length(v));
                if !self.refused_by_pending(&what) {
                    self.fixed = None;
                    self.propose_actions(&what, vec![action]);
                }
            }
            Some((_, Err(e))) => self.message = format!("Fixed: {e}"),
            None => {}
        }
    }

    /// The retype box of a double-clicked dimension: its value with the
    /// parser echo (5.2), and Propose once it parses (T-214).
    pub(crate) fn edit_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((id, text))) = (&self.session, &mut self.editing) else {
            return;
        };
        let id = *id;
        let doc = session.document();
        let Some(constraint) = doc.constraints.get(&id) else {
            self.editing = None;
            return;
        };
        let fixed = matches!(constraint.kind, archviz_core::ConstraintKind::Fixed { .. });
        ui.separator();
        ui.strong(format!(
            "Retype {}",
            archviz_core::describe_constraint(&doc, &constraint.kind)
        ));
        let value = length_input_with(
            ui,
            text,
            doc.project.default_unit,
            "Propose",
            if fixed {
                dimension::parse_signed
            } else {
                dimension::parse_value
            },
        );
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, dimension::set_value_action(&doc, id, v)));
        if cancel {
            self.editing = None;
        }
        match action {
            Some((v, Ok(action))) => {
                let what = format!("Retype dimension to {}", format_length(v));
                if !self.refused_by_pending(&what) {
                    self.editing = None;
                    self.propose_actions(&what, vec![action]);
                }
            }
            Some((_, Err(e))) => self.message = format!("Retype: {e}"),
            None => {}
        }
    }

    /// For a selected dimension with a value: "Make reference" while it is
    /// driving and "Make driving" while it is a reference (7.2, T-214).
    pub(crate) fn dimension_status(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(id)) = (&self.session, self.plan.selected_dimension) else {
            return;
        };
        let doc = session.document();
        let Some(c) = doc.constraints.get(&id) else {
            return;
        };
        if dimension::shown_value(&doc, id).is_none() {
            return;
        }
        let (text, to) = match c.status {
            archviz_core::ConstraintStatus::Driving => {
                ("Make reference", archviz_core::ConstraintStatus::Reference)
            }
            archviz_core::ConstraintStatus::Reference => {
                ("Make driving", archviz_core::ConstraintStatus::Driving)
            }
        };
        if ui
            .button(text)
            .on_hover_text("Reference shows the measured value and constrains nothing")
            .clicked()
        {
            match dimension::set_status_action(&doc, id, to) {
                Ok(action) => self.propose_actions(text, vec![action]),
                Err(e) => self.message = format!("{text}: {e}"),
            }
        }
    }
}

/// A selected dimension in words: the constraint and its value.
pub(crate) fn describe_dimension(scene: &Built, id: Uuid) -> String {
    let Some((_, Ok(s))) = scene else {
        return "nothing".to_string();
    };
    s.dimensions
        .iter()
        .find(|d| d.constraint == id)
        .map_or_else(
            || "nothing".to_string(),
            |d| {
                format!(
                    "dimension {} = {} (double-click retypes it, Delete removes it)",
                    d.name, d.text
                )
            },
        )
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::dimension;
    use crate::scene::Scene;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use crate::top_bar_ui::TOP_TEXT_BOXES;
    use archviz_core::Action;
    use archviz_core::Length;
    use archviz_core::Source;
    use archviz_core::Uuid;
    use eframe::egui;
    use eframe::egui::Pos2;
    use eframe::egui::Shape;

    /// Done when: the first pick's highlight clears on Propose, Cancel and
    /// Esc. It stays while the second reference is picked and while the
    /// value is typed.
    #[test]
    fn the_first_pick_highlight_clears_on_propose_cancel_and_esc() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("first-pick");
        app.opened(Session::open(&dir, Box::new(|| {})));
        app.toggle_dimensions();
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
        let other = scene
            .walls
            .iter()
            .find(|w| w.id != wall.id && w.across == wall.across)
            .unwrap_or_else(|| panic!("a parallel wall"));
        let center = |w: &crate::scene::WallShape| dimension::Picked {
            reference: archviz_core::Reference::WallCenter { wall: w.id },
            axis: Some(w.across),
            name: format!("{} center", w.label),
        };
        // Both picks, as the plan reports them to the app.
        let pick_both = |app: &mut App| {
            let tool = app.plan.dimensions.as_mut().unwrap_or_else(|| panic!());
            assert_eq!(tool.click(Some(center(wall))), dimension::Pick::First);
            let dimension::Pick::Ready(pair) = tool.click(Some(center(other))) else {
                panic!("a pair")
            };
            app.dimension = Some((pair, String::new()));
        };
        assert!(!first_pick_drawn(&ctx, &mut app, Vec::new()), "nothing yet");

        // Esc while the second reference is picked.
        let tool = app.plan.dimensions.as_mut().unwrap_or_else(|| panic!());
        tool.click(Some(center(wall)));
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert!(!first_pick_drawn(&ctx, &mut app, escape_press()));
        assert!(app.plan.first_pick().is_none());

        // Esc while the value is typed.
        pick_both(&mut app);
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert_eq!(app.plan.first_pick(), Some(&center(wall)));
        assert!(!first_pick_drawn(&ctx, &mut app, escape_press()));
        assert!(app.dimension.is_none() && app.plan.first_pick().is_none());

        // Cancel.
        pick_both(&mut app);
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert!(!click_on(&ctx, &mut app, "Cancel"));
        assert!(app.dimension.is_none() && app.plan.first_pick().is_none());

        // Propose: the proposal goes to review and the highlight clears.
        pick_both(&mut app);
        if let Some((_, text)) = &mut app.dimension {
            *text = "10'".to_string();
        }
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert!(!click_on(&ctx, &mut app, "Propose"));
        assert!(app.pending.is_some(), "{}", app.message);
        assert!(app.dimension.is_none() && app.plan.first_pick().is_none());
    }

    /// Done when: the T-203 room shows its four dimensions with the values
    /// typed; selecting one and pressing Delete opens a review whose echo
    /// names the constraint, and Confirm removes it and leaves its wall
    /// underconstrained (orange).
    #[test]
    fn the_t203_room_shows_its_dimensions_and_delete_removes_one() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimensions-on-plan");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);

        let drawn = plan_texts(&ctx, &mut app);
        assert_eq!(
            values(&drawn),
            ["0'-0\"", "0'-0\"", "11'-3\"", "14'-6 1/2\""],
            "{drawn:?}"
        );
        assert!(
            app.plan.free.is_empty(),
            "the room starts fully constrained"
        );

        // Click the 14'-6 1/2" dimension: it is selected, nothing else is.
        let (id, kind) = doc
            .constraints
            .iter()
            .find(|(_, c)| {
                matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == (14 * 12 + 6) * 25_400_000 + 12_700_000)
            })
            .map(|(id, c)| (*id, c.kind.clone()))
            .unwrap_or_else(|| panic!("the 14'-6 1/2\" constraint"));
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(app.plan.selected_dimension, Some(id));
        assert_eq!(app.plan.selected, None);
        let at = drawn
            .iter()
            .find(|(t, _)| t == "14'-6 1/2\"")
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("drawn"));
        let shapes = shapes_after(&ctx, &mut app, at, Vec::new());
        assert!(crate::plan_view::tests::drawn(
            &shapes,
            crate::plan_view::SELECTED
        ));

        // Delete opens a review whose echo names the constraint.
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Remove dimension");
        assert_eq!(
            review.echo,
            ["Remove the distance from W-004 right face to W-002 right face along X (14'-6 1/2\")"]
        );
        assert_eq!(
            review.echo,
            [format!(
                "Remove {} (14'-6 1/2\")",
                archviz_core::describe_constraint(&doc, &kind)
            )]
        );
        let version = app.session.as_ref().map(Session::version);
        assert!(
            app.session
                .as_ref()
                .is_some_and(|s| s.document().constraints.contains_key(&id)),
            "nothing is removed before Confirm"
        );

        // Confirm removes it; W-002 (the east wall) is underconstrained and
        // drawn orange; the other three dimensions remain.
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        assert_eq!(Some(session.version()), version.map(|v| v + 1));
        let after = session.document();
        assert!(!after.constraints.contains_key(&id));
        assert_eq!(after.constraints.len(), doc.constraints.len() - 1);
        let east = after
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-002")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("W-002"));
        let drawn = plan_texts(&ctx, &mut app);
        assert_eq!(values(&drawn), ["0'-0\"", "0'-0\"", "11'-3\""], "{drawn:?}");
        assert!(app.plan.free.contains(&east), "{:?}", app.plan.free);
        assert_eq!(app.plan.selected_dimension, None, "its dimension is gone");
        let orange = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new())
            .iter()
            .any(|c| match &c.shape {
                Shape::Path(p) => {
                    p.stroke.color
                        == egui::epaint::ColorMode::Solid(egui::Color32::from_rgb(240, 150, 0))
                }
                _ => false,
            });
        assert!(orange, "an underconstrained wall is drawn orange");
    }

    /// T-223 done when: a selected underconstrained wall's stroke is the
    /// selection color (tested on the drawn shapes), its state stays as a
    /// thin orange halo under it, and the selection panel says it in words.
    #[test]
    fn a_selected_underconstrained_wall_is_drawn_in_the_selection_color() {
        use crate::plan_view::tests::{outlines, same_box};
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("selected-free");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        // The 14'-6 1/2" dimension goes, leaving W-002 underconstrained.
        let drawn = plan_texts(&ctx, &mut app);
        let at = drawn
            .iter()
            .find(|(t, _)| t == "14'-6 1/2\"")
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("drawn"));
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        let east = doc
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-002")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("W-002"));
        let pointer = Pos2::new(1200.0, 600.0);
        let orange = egui::Color32::from_rgb(240, 150, 0);
        let selected = crate::plan_view::SELECTED;
        let footprint = |app: &App| -> Vec<Pos2> {
            let wall = crate::test_support::wall_shape(app, "W-002");
            wall.footprint
                .iter()
                .map(|p| {
                    app.plan
                        .screen_of(*p)
                        .unwrap_or_else(|| panic!("not drawn"))
                })
                .collect()
        };
        shapes_after(&ctx, &mut app, pointer, Vec::new());
        assert!(app.plan.free.contains(&east), "{:?}", app.plan.free);

        // Unselected: orange, as before.
        let shapes = shapes_after(&ctx, &mut app, pointer, Vec::new());
        let want = footprint(&app);
        let mine: Vec<_> = outlines(&shapes)
            .into_iter()
            .filter(|(p, _, _)| same_box(p, &want))
            .collect();
        assert_eq!(mine.len(), 1, "{mine:?}");
        assert_eq!(mine[0].2, orange);

        // Selected: the selection color on top of a thin orange halo.
        app.plan.selected = Some(crate::scene::Entity::Wall(east));
        let shapes = shapes_after(&ctx, &mut app, pointer, Vec::new());
        let mine: Vec<_> = outlines(&shapes)
            .into_iter()
            .filter(|(p, _, _)| same_box(p, &want))
            .collect();
        assert_eq!(mine.len(), 2, "{mine:?}");
        assert_eq!((mine[1].2, mine[1].1), (selected, 2.5), "{mine:?}");
        assert_eq!(mine[0].2, orange, "{mine:?}");
        assert!(mine[0].1 > 2.5 && mine[0].1 <= 6.5, "{mine:?}");

        // The panel names the state in words.
        let panel = texts(&ctx, &mut app);
        assert!(
            panel
                .iter()
                .any(|(t, _)| t.starts_with("State: underconstrained")),
            "{panel:?}"
        );
        // A wall with no state says nothing of the kind.
        let other = crate::test_support::wall_id(&doc, "W-004");
        app.plan.selected = Some(crate::scene::Entity::Wall(other));
        let panel = texts(&ctx, &mut app);
        assert!(
            !panel.iter().any(|(t, _)| t.starts_with("State:")),
            "{panel:?}"
        );
    }

    /// A proposal that conflicts with a dimension draws that dimension red
    /// until it is discarded; Delete while a text box has focus removes
    /// nothing.
    #[test]
    fn a_conflicting_dimension_is_red_and_delete_in_a_text_box_does_nothing() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimensions-conflict");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let (id, kind) = doc
            .constraints
            .iter()
            .find(|(_, c)| {
                matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == 135 * 25_400_000)
            })
            .map(|(id, c)| (*id, c.kind.clone()))
            .unwrap_or_else(|| panic!("the 11'-3\" constraint"));
        let pointer = Pos2::new(1200.0, 600.0);
        let red = |shapes: &[egui::epaint::ClippedShape]| {
            crate::plan_view::tests::drawn(shapes, crate::plan_view::CONFLICT)
        };
        assert!(!red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));
        let archviz_core::ConstraintKind::Distance { a, b, axis, .. } = kind else {
            panic!("a distance")
        };
        app.propose_actions(
            "Dimension 12'-0\"",
            vec![Action::AddConstraint(archviz_core::AddConstraint {
                kind: archviz_core::ConstraintKind::Distance {
                    a,
                    b,
                    axis,
                    value: Length::from_nanometers(144 * 25_400_000),
                    tolerance: None,
                },
                status: None,
                source: Source::UserStated,
                provenance: None,
            })],
        );
        assert!(app.pending.is_some(), "{}", app.message);
        assert!(app.plan.conflicting_dimensions.contains(&id));
        assert!(red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));
        // The review now lists a "Make reference" button for each of the
        // two conflicting constraints, so its Discard is below the test
        // window; drop the review as Discard does.
        app.release();
        assert!(app.plan.conflicting_dimensions.is_empty());
        assert!(!red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));

        // Select the 11'-3" dimension, then focus the project folder box
        // and press Delete: no proposal.
        click_on(&ctx, &mut app, "11'-3\"");
        assert_eq!(app.plan.selected_dimension, Some(id));
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
        shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
        assert!(
            app.pending.is_none(),
            "Delete in a text box proposes nothing"
        );
    }

    /// Done when: double-clicking a dimension opens its value with the
    /// parser echo; Propose opens a review and nothing commits until
    /// Confirm; the committed value is the typed one.
    #[test]
    fn double_clicking_a_dimension_opens_its_value_and_proposes_the_retype() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimension-retype");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);

        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(app.plan.selected_dimension, Some(width));
        assert!(app.editing.is_none(), "one click only selects");
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(
            app.editing,
            Some((width, "14'-6 1/2\"".to_string())),
            "{}",
            app.message
        );

        // The parser echoes what is typed; an off-grid value is refused.
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "reads as 15'-0\""),
            "{drawn:?}"
        );
        if let Some((_, text)) = &mut app.editing {
            *text = "15' 1/32\"".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn
                .iter()
                .any(|(t, _)| t.starts_with("finer than 1/16 in")),
            "{drawn:?}"
        );
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }

        click_on(&ctx, &mut app, "Propose");
        assert!(app.editing.is_none());
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Retype dimension to 15'-0\"");
        assert!(
            review.echo.iter().any(|e| e.contains("15'-0\"")),
            "{:?}",
            review.echo
        );
        assert_eq!(
            distance_value(&doc_of(&app), 14 * FT + 6 * INCH + INCH / 2),
            width,
            "nothing commits before Confirm"
        );
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        distance_value(&doc_of(&app), 15 * FT);
    }

    /// A selected dimension gets "Make reference", then "Make driving";
    /// each goes through review, and the second restores the document.
    #[test]
    fn a_selected_dimension_is_made_reference_and_driving() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimension-status");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
        let json = archviz_core::to_canonical_json(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));

        let drawn = texts(&ctx, &mut app);
        assert!(
            !drawn.iter().any(|(t, _)| t == "Make reference"),
            "nothing selected"
        );
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        click_on(&ctx, &mut app, "Make reference");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Make reference");
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(
            doc_of(&app).constraints[&width].status,
            archviz_core::ConstraintStatus::Reference
        );
        let drawn = plan_texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "(14'-6 1/2\")"),
            "a reference shows its measured value in parentheses: {drawn:?}"
        );

        click_on(&ctx, &mut app, "Make driving");
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(
            archviz_core::to_canonical_json(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}")),
            json
        );
    }

    /// Done when: each kind can be created, drawn, selected and removed with
    /// Delete. Align and Fixed are made from the Dimension tool's kind
    /// selector and Equal from two drawn dimensions.
    #[test]
    fn each_kind_is_created_drawn_selected_and_removed_with_delete() {
        use crate::dimension::{Pair, Picked};
        use archviz_core::{
            Axis, ConstraintKind, CreateDatum, DatumGeometry, Direction, Reference, WallSide,
        };
        let ctx = context();
        let mut app = App::new();
        let dir = crate::session::dimension_tests::bare_room("kinds-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let doc = doc_of(&app);
        let wall = |d: Direction| {
            doc.walls
                .iter()
                .find(|(_, w)| w.direction == d)
                .map(|(id, _)| *id)
                .unwrap_or_else(|| panic!("a {d:?} wall"))
        };
        let face = |w: Uuid, axis: Axis| Picked {
            reference: Reference::WallFace {
                wall: w,
                side: WallSide::Right,
                boundary: 0,
            },
            axis: Some(axis),
            name: format!("{w} right face"),
        };
        let commit = |app: &App, action: Action| {
            let s = app.session.as_ref().unwrap_or_else(|| panic!("a project"));
            let pending = s.propose(action).unwrap_or_else(|e| panic!("{e}"));
            s.commit(&crate::session::confirmed(s, pending))
                .unwrap_or_else(|e| panic!("{e}"));
        };
        let kind_of = |app: &App, f: fn(&ConstraintKind) -> bool| {
            doc_of(app)
                .constraints
                .iter()
                .find(|(_, c)| f(&c.kind))
                .map(|(id, _)| *id)
        };
        // Selects the dimension drawn as `marker`, deletes it and confirms.
        let remove = |app: &mut App, id: Uuid, marker: &str| {
            // Dimensions are selected in select mode.
            if app.plan.dimensions.is_some() {
                app.toggle_dimensions();
            }
            click_on(&ctx, app, marker);
            assert_eq!(app.plan.selected_dimension, Some(id), "{marker} selected");
            let at = texts(&ctx, app)
                .iter()
                .find(|(t, _)| t == marker)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("{marker} drawn"));
            shapes_after(&ctx, app, at, vec![key(egui::Key::Delete)]);
            let (what, _) = app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{}", app.message));
            assert_eq!(what, "Remove dimension");
            click_on(&ctx, app, "Confirm");
            assert!(app.pending.is_none(), "{}", app.message);
            assert!(!doc_of(app).constraints.contains_key(&id));
            assert_eq!(app.plan.selected_dimension, None);
        };

        // Fixed: pick the face, type -2' from the origin datum.
        app.toggle_dimensions();
        click_on(&ctx, &mut app, "Fixed");
        let east = wall(Direction::PosX);
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert_eq!(tool.kind(), crate::dimension::Kind::Fixed);
        let pick = tool.click(Some(face(east, Axis::Y)));
        app.picked(pick);
        assert!(app.fixed.is_some(), "{}", app.message);
        if let Some((_, text)) = &mut app.fixed {
            *text = "-2'".to_string();
        }
        click_on(&ctx, &mut app, "Propose");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert!(what.ends_with("at -2'-0\""), "{what}");
        click_on(&ctx, &mut app, "Confirm");
        let fixed = kind_of(&app, |k| matches!(k, ConstraintKind::Fixed { .. }))
            .unwrap_or_else(|| panic!("a Fixed"));
        // The plan is fitted to its dimensions with Fit, as for any dimension
        // added after the last fit.
        click_on(&ctx, &mut app, "Fit");
        let drawn = plan_texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "-2'-0\""), "{drawn:?}");
        remove(&mut app, fixed, "-2'-0\"");

        // Align: a datum line and the opposite wall's face.
        commit(
            &app,
            Action::CreateDatum(CreateDatum {
                name: "Grid 1".into(),
                geometry: DatumGeometry::YLine {
                    y: Length::from_nanometers(3 * FT),
                },
            }),
        );
        let doc = doc_of(&app);
        let line = doc
            .datums
            .iter()
            .find(|(_, d)| d.name == "Grid 1")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the datum"));
        let grid = Picked {
            reference: Reference::Datum { datum: line },
            axis: Some(Axis::Y),
            name: "datum \"Grid 1\"".into(),
        };
        app.toggle_dimensions();
        click_on(&ctx, &mut app, "Align");
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert_eq!(tool.kind(), crate::dimension::Kind::Align);
        let first = tool.click(Some(grid));
        let second = tool.click(Some(face(wall(Direction::NegX), Axis::Y)));
        app.picked(first);
        app.picked(second);
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert!(what.starts_with("Align datum \"Grid 1\" with "), "{what}");
        click_on(&ctx, &mut app, "Confirm");
        let align = kind_of(&app, |k| matches!(k, ConstraintKind::Align { .. }))
            .unwrap_or_else(|| panic!("an Align"));
        click_on(&ctx, &mut app, "Fit");
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "ALIGN"), "{drawn:?}");
        remove(&mut app, align, "ALIGN");

        // Equal: two distances from the origin datum, picked on the plan.
        let origin = doc_of(&app)
            .datums
            .iter()
            .find(|(_, d)| d.name == "Origin")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the origin"));
        let from_origin = |axis: Axis, w: Uuid| Pair {
            a: Picked {
                reference: Reference::Datum { datum: origin },
                axis: None,
                name: "datum \"Origin\"".into(),
            },
            b: face(w, axis),
            axis,
        };
        let zero = Length::from_nanometers(0);
        for pair in [
            from_origin(Axis::Y, east),
            from_origin(Axis::X, wall(Direction::NegY)),
        ] {
            let action = crate::dimension::distance_action(&doc_of(&app), &pair, zero, false)
                .unwrap_or_else(|e| panic!("{e}"));
            commit(&app, action);
        }
        let ids: Vec<Uuid> = doc_of(&app).constraints.keys().copied().collect();
        assert_eq!(ids.len(), 2);
        app.toggle_dimensions();
        click_on(&ctx, &mut app, "Equal");
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert_eq!(tool.kind(), crate::dimension::Kind::Equal);
        let first = tool.click_dimension(ids[0], true);
        let second = tool.click_dimension(ids[1], true);
        app.picked(first);
        app.picked(second);
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Equal dimensions");
        click_on(&ctx, &mut app, "Confirm");
        let equal = kind_of(&app, |k| matches!(k, ConstraintKind::Equal { .. }))
            .unwrap_or_else(|| panic!("an Equal"));
        click_on(&ctx, &mut app, "Fit");
        let drawn = plan_texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "="), "{drawn:?}");
        remove(&mut app, equal, "=");
        assert_eq!(doc_of(&app).constraints.len(), 2, "the distances remain");
    }
}
