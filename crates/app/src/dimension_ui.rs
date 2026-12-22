//! The Dimension tool and the selected dimension (T-203, T-204d, T-214).

use crate::App;
use crate::dimension;
use crate::widgets::length_input;
use crate::widgets::length_input_with;
use archviz_core::Action;
use archviz_core::Axis;
use archviz_core::RemoveConstraint;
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
            Some((_, Err(e))) => self.refuse(format!("Dimension: {e}")),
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

    /// Proposes removing the dimension `constraint` and holds it for review
    /// (the Delete key, and Delete in the Inspect tab, T-204d, T-333s).
    pub(crate) fn remove_dimension(&mut self, constraint: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let action = Action::RemoveConstraint(RemoveConstraint { constraint });
        match session.propose(action) {
            Ok(pending) => {
                self.hold("Remove dimension", pending);
            }
            Err(e) => {
                let why = crate::deletion::readable(&session.document(), &e);
                self.refuse(format!("Remove dimension: {why}"));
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
                    .add(crate::widgets::choice(on, kind.name()))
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
            Some((_, Err(e))) => self.refuse(format!("Fixed: {e}")),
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
            Some((_, Err(e))) => self.refuse(format!("Retype: {e}")),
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
                Err(e) => self.refuse(format!("{text}: {e}")),
            }
        }
    }
}

#[cfg(test)]
mod tests;
