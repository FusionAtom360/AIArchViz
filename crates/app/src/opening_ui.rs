//! The Opening tool and the selected opening (T-215, T-215b).

use crate::App;
use crate::WARN;
use crate::dimension;
use crate::info_ui::wall_label;
use crate::opening;
use crate::scene::Entity;
use crate::widgets::length_input_with;
use crate::widgets::length_text;
use crate::widgets::length_text_inline;
use archviz_core::OpeningEdge;
use archviz_core::OpeningKind;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Turns opening mode on or off (T-215).
    pub(crate) fn toggle_openings(&mut self) {
        if self.plan.openings.is_some() {
            self.leave_opening();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_split();
        self.leave_equipment();
        self.leave_room();
        self.plan.openings = Some(OpeningKind::Door);
    }

    /// Leaves opening mode, dropping an opening being placed (T-215).
    pub(crate) fn leave_opening(&mut self) {
        self.plan.openings = None;
        self.plan.opening_along = None;
        self.plan.opening_awaiting = None;
        self.opening = None;
    }

    /// A click on a wall in opening mode: a new draft there (T-215); the
    /// other side of the draft, on its wall while one is awaited; else the
    /// draft starts again there (T-252).
    pub(crate) fn opening_site(&mut self, site: opening::Site) {
        let (Some(session), Some((_, Ok(scene)))) = (&self.session, &self.scene) else {
            return;
        };
        let doc = session.document();
        if let Some(draft) = &mut self.opening {
            if draft.second().is_some() || site.host != draft.site.host {
                draft.move_to(&doc, scene, site);
            } else if site.at == draft.site.at {
                self.message = "Opening: click the other side at another point.".to_string();
            } else {
                draft.set_second(&doc, scene, site.at);
            }
            return;
        }
        let kind = self.plan.openings.unwrap_or(OpeningKind::Door);
        self.opening = opening::Draft::new(kind, &doc, scene, site);
        if self.opening.is_none() {
            self.message =
                "Opening not placed: the wall has no reference to measure from.".to_string();
        }
    }

    /// Drops the second side of the opening being placed (T-252).
    pub(crate) fn drop_opening_side(&mut self) {
        let (Some(session), Some((_, Ok(scene))), Some(draft)) =
            (&self.session, &self.scene, &mut self.opening)
        else {
            return;
        };
        draft.drop_second(&session.document(), scene);
    }

    /// A click on another reference along the host: the opening is measured
    /// from it (T-215).
    pub(crate) fn opening_reference(&mut self, picked: dimension::Picked) {
        let (Some(session), Some(draft)) = (&self.session, &mut self.opening) else {
            return;
        };
        if let Err(why) = draft.set_reference(&session.document(), picked) {
            self.message = format!("Not picked: {why}.");
        }
    }

    /// In opening mode, the kind to place: Door, Window or Opening (T-215).
    pub(crate) fn opening_kinds(&mut self, ui: &mut egui::Ui) {
        let Some(current) = self.plan.openings else {
            return;
        };
        ui.separator();
        let mut chosen = current;
        ui.horizontal(|ui| {
            for kind in opening::KINDS {
                if ui
                    .add(egui::Button::selectable(
                        current == kind,
                        opening::kind_name(kind),
                    ))
                    .clicked()
                {
                    chosen = kind;
                }
            }
        });
        if chosen != current {
            self.plan.openings = Some(chosen);
            if let Some(d) = &mut self.opening {
                d.kind = chosen;
            }
        }
    }

    /// The opening being placed: its host, reference, anchor and offset
    /// with parser echo (5.2), the sizes (blank for catalog defaults), and
    /// Propose once everything parses (T-215).
    pub(crate) fn opening_box(&mut self, ui: &mut egui::Ui) {
        let note = self.preview_note();
        let (Some(session), Some(draft)) = (&self.session, &mut self.opening) else {
            return;
        };
        let unit = session.document().project.default_unit;
        ui.separator();
        ui.strong(format!(
            "{} in {}",
            opening::kind_name(draft.kind),
            draft.host_label
        ));
        let change = if draft.second().is_some() {
            "click another reference on the plan to change"
        } else {
            "after both sides, click another reference to change"
        };
        ui.label(format!("Measured from {} ({change})", draft.reference.name));
        let mut anchor = None;
        ui.horizontal(|ui| {
            ui.label("Offset to its");
            for edge in [OpeningEdge::Start, OpeningEdge::Center, OpeningEdge::End] {
                if ui
                    .add(egui::Button::selectable(
                        draft.anchor == edge,
                        opening::edge_name(edge),
                    ))
                    .clicked()
                {
                    anchor = Some(edge);
                }
            }
        });
        if let Some(edge) = anchor {
            draft.set_anchor(edge);
        }
        ui.label("Offset, positive toward the wall's far end:");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut draft.offset).desired_width(90.0));
            match dimension::parse_signed(&draft.offset, unit) {
                Ok(v) => ui.label(format!("reads as {}", format_length(v))),
                Err(e) => ui.colored_label(WARN, e),
            };
        });
        let sill = opening::has_sill(draft.kind).then_some(("Sill", &mut draft.sill));
        for (name, text) in [("Width", &mut draft.width), ("Height", &mut draft.height)]
            .into_iter()
            .chain(sill)
        {
            ui.label(format!("{name} (blank for the catalog default):"));
            length_text(ui, text, unit);
        }
        draft.unit = unit;
        draft.follow();
        let action = draft.action(unit);
        if let Some(note) = note {
            ui.label(note);
        }
        let (propose, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.add_enabled(action.is_ok(), egui::Button::new("Propose"))
                        .clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        let what = format!("{} in {}", opening::kind_name(draft.kind), draft.host_label);
        if cancel {
            self.opening = None;
            self.message = "Opening: cancelled.".to_string();
        } else if propose
            && let Ok(action) = action
            && !self.refused_by_pending(&what)
        {
            self.opening = None;
            self.propose_actions(&what, vec![action]);
        }
    }

    /// For a selected opening: its fields, the offset retypable through
    /// MoveOpening and the sizes through SetOpeningSize, a blank size box
    /// leaving that size as it is (T-215, T-215b, Q-87).
    pub(crate) fn opening_fields(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Opening(id))) = (&self.session, self.plan.selected) else {
            self.opening_edit = None;
            self.opening_sizes = None;
            return;
        };
        let doc = session.document();
        let Some(o) = doc.openings.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong(format!(
            "{} in {}",
            opening::kind_name(o.kind),
            wall_label(&self.scene, o.host)
        ));
        ui.label(format!(
            "Offset from {} to its {}:",
            opening::reference_name(&doc, &o.reference),
            opening::edge_name(o.anchor)
        ));
        // The box is filled again when the opening has moved since.
        let moved = self
            .opening_edit_from
            .is_some_and(|(e, v)| e == id && v != o.offset.value);
        if moved || self.opening_edit.as_ref().is_none_or(|(e, _)| *e != id) {
            self.opening_edit = Some((id, format_length(o.offset.value)));
        }
        self.opening_edit_from = Some((id, o.offset.value));
        let Some((_, text)) = &mut self.opening_edit else {
            return;
        };
        let typed = length_input_with(ui, text, unit, "Move", dimension::parse_signed);
        let sill = opening::has_sill(o.kind).then_some(("Sill", &o.sill));
        let current = [("Width", &o.width), ("Height", &o.height)]
            .into_iter()
            .chain(sill);
        if self.opening_sizes.as_ref().is_none_or(|(e, _)| *e != id) {
            self.opening_sizes = Some((id, Default::default()));
        }
        let Some((_, sizes)) = &mut self.opening_sizes else {
            return;
        };
        for ((name, v), text) in current.zip(sizes.iter_mut()) {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{name} {} ({:?}); new:",
                    format_length(v.value),
                    v.source
                ));
                length_text_inline(ui, text, unit);
            });
        }
        let resize = opening::resize_action(id, sizes, unit);
        if let Some(note) = self.draft_preview.as_ref().and_then(|d| d.note()) {
            ui.label(note);
        }
        if let Err(e) = &resize {
            ui.colored_label(WARN, e);
        }
        let resize_clicked = ui
            .add_enabled(matches!(resize, Ok(Some(_))), egui::Button::new("Resize"))
            .clicked();
        if let Some(typed) = typed {
            match opening::retype_action(&doc, id, typed) {
                Ok(action) => self.propose_actions("Move opening", vec![action]),
                Err(e) => self.message = format!("Move opening: {e}"),
            }
        } else if resize_clicked
            && let Ok(Some(action)) = resize
            && !self.refused_by_pending("Resize opening")
        {
            self.opening_sizes = None;
            self.propose_actions("Resize opening", vec![action]);
        }
    }
}

#[cfg(test)]
mod tests;
