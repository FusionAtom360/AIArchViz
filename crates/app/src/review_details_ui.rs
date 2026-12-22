//! The details of a pending proposal, in the Assistant tab (T-333d, DEC-57
//! 4; docs/mockups/03). The echo text, Confirm and Discard are in the
//! proposal bar (proposal_bar_ui.rs); this is everything else core lists
//! about the proposal. It is read only except the choices that change the
//! proposal: Accept on a violation, the dimension a move changes, "Make
//! reference" and the alternatives.

use crate::App;
use crate::WARN;
use crate::review::Choice;
use eframe::egui;

impl App {
    /// The details of the proposal under review, with its choices. A choice
    /// makes the same commands again and replaces the review (`choose`).
    pub(crate) fn review_details(&mut self, ui: &mut egui::Ui) {
        if self.pending.is_none() {
            return;
        }
        let mut chosen = None;
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(2.0, crate::plan_view::PROPOSED))
            .show(ui, |ui| self.review_body(ui, &mut chosen));
        if let Some(choice) = chosen {
            self.choose(&choice);
        }
    }

    /// What is inside the details' frame: `chosen` is what the user clicked.
    fn review_body(&self, ui: &mut egui::Ui, chosen: &mut Option<Choice>) {
        let Some((what, review)) = &self.pending else {
            return;
        };
        ui.set_width(ui.available_width());
        ui.strong(format!("Details: {what} (proposed, not yet committed)"));
        // How the plan shows it (T-245).
        match &self.previewed {
            Some((_, _, Some(why))) => {
                ui.label(format!("The plan cannot show this proposal: {why}."));
            }
            Some((_, _, None)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label("On the plan:");
                    ui.colored_label(crate::plan_view::PROPOSED, "proposed");
                    ui.colored_label(crate::plan_view::GHOST, "removed (dashed)");
                    ui.colored_label(crate::plan_view::faded(), "old position (faded)");
                });
            }
            None => {}
        }
        let section = |ui: &mut egui::Ui, title: &str, lines: &[String], warn: bool| {
            if lines.is_empty() {
                return;
            }
            egui::CollapsingHeader::new(format!("{title} ({})", lines.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for line in lines {
                        if warn {
                            ui.colored_label(WARN, line);
                        } else {
                            ui.label(line);
                        }
                    }
                });
        };
        section(ui, "Conflicts", &review.conflicts.lines, true);
        section(ui, "Made reference", &review.demoted, true);
        for s in &review.settle {
            if ui
                .button(format!("Make reference: {}", s.name))
                .on_hover_text(
                    "Keep this dimension as a reference: it shows the measured value \
                     and no longer drives (7.5).",
                )
                .clicked()
            {
                *chosen = Some(Choice::MakeReference {
                    constraint: s.constraint,
                });
            }
        }
        if !review.marks.is_empty() {
            egui::CollapsingHeader::new(format!("Violations ({})", review.marks.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for m in &review.marks {
                        ui.horizontal(|ui| {
                            let mut on = m.accepted;
                            // A door warning does not block, so there is
                            // nothing to accept (DEC-62).
                            if m.key.kind.blocks_commit()
                                && ui
                                    .add_enabled(!m.locked, egui::Checkbox::new(&mut on, "Accept"))
                                    .on_hover_text(
                                        "Accept this violation: the proposal then also records \
                                     that you accepted it.",
                                    )
                                    .changed()
                            {
                                *chosen = Some(Choice::Accept {
                                    key: m.key.clone(),
                                    on,
                                });
                            }
                            ui.colored_label(WARN, &m.line);
                        });
                    }
                });
        }
        section(ui, "Ambiguities", &review.other_ambiguities, true);
        if !review.candidates.is_empty() {
            egui::CollapsingHeader::new("Which dimension does this move change?")
                .default_open(true)
                .show(ui, |ui| {
                    for c in &review.candidates {
                        if ui.radio(c.chosen, &c.label).clicked() && !c.chosen {
                            *chosen = Some(Choice::Pick { edit: c.choice });
                        }
                    }
                });
        }
        section(ui, "Moves as a consequence", &review.consequences, false);
        if !review.policies.is_empty() {
            egui::CollapsingHeader::new(format!("Alternatives ({})", review.policies.len()))
                .default_open(true)
                .show(ui, |ui| {
                    ui.label("Tick one to change it instead, so what lies beyond it holds still.");
                    for p in &review.policies {
                        let mut on = p.chosen;
                        if ui.checkbox(&mut on, &p.label).changed() {
                            *chosen = Some(Choice::Absorb {
                                choice: p.choice,
                                on,
                            });
                        }
                    }
                });
        }
        section(ui, "Proposed values", &review.proposed, false);
        section(ui, "Existing elements changed", &review.existing, false);
        section(ui, "Changes", &review.diff, false);
        if review.provisional {
            ui.label("The result rests on Proposed values.");
        }
    }
}
