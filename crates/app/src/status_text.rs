use crate::info_ui::wall_label;
use crate::session::package::PackageState;
use crate::{App, names, opening, status};
use archviz_core::{Length, format_length};

impl App {
    /// What the app asks of the user now: open a project, review a
    /// proposal, type a dimension's value, or the plan tool's instruction.
    pub(crate) fn instruction(&self) -> String {
        if self.session.is_none() {
            return "Open a project folder, or create one".to_string();
        }
        if let Some((what, _)) = &self.pending {
            return format!("Review {what} in the bar above: Confirm or Discard");
        }
        if let Some((picked, _)) = &self.fixed {
            return format!(
                "Type the value of {} from the origin datum in the panel at the right, then Propose",
                picked.name
            );
        }
        if self.editing.is_some() {
            return "Type the new value of the dimension in the panel at the right, then Propose"
                .to_string();
        }
        if let Some((pair, _)) = &self.dimension {
            return format!(
                "Type the dimension from {} to {} in the panel at the right, then Propose",
                pair.a.name, pair.b.name
            );
        }
        if let Some((pair, _)) = &self.diagonal {
            return format!(
                "Type the diagonal from {} to {} in the panel at the right, then Propose",
                pair.a.name, pair.b.name
            );
        }
        if let Some(c) = &self.calibration {
            return c.instruction();
        }
        if let Some(apply) = self.apply_instruction() {
            return apply;
        }
        if let (Some(d), false) = (&self.opening, self.view3d) {
            let next = if d.second().is_some() {
                "Propose at the right, or click a wall to start again"
            } else {
                "click the other side, or Propose at the right"
            };
            return format!(
                "{} in {}: {next}; Esc to cancel",
                opening::kind_name(d.kind),
                d.host_label
            );
        }
        if self.view3d {
            return self.viewer.instruction();
        }
        if let Some(wall) = self.plan.split {
            let label = wall_label(&self.scene, wall);
            return match &self.split {
                Some((p, _)) => format!(
                    "Split {label} at {} from node at ({}, {}): Propose in the panel at the \
                     right, or click another point; Esc to cancel",
                    format_length(p.offset),
                    format_length(Length::from_nanometers(p.end.0)),
                    format_length(Length::from_nanometers(p.end.1))
                ),
                None => format!(
                    "Split {label}: click the point on the wall to split it at; Esc to cancel"
                ),
            };
        }
        let mut s = self.plan.instruction();
        let select = self.plan.walls.is_none()
            && self.plan.dimensions.is_none()
            && self.plan.openings.is_none()
            && !self.plan.equipment
            && !self.plan.room
            && self.plan.measure.is_none()
            && self.plan.split.is_none();
        if let (true, Some((version, entity, text)), Some(session)) =
            (select, &self.delete_preview, &self.session)
            && *version == session.version()
            && Some(*entity) == self.plan.selected
        {
            s.push_str("; ");
            s.push_str(text);
        }
        s
    }

    /// How the project's scene package stands, while it is kept up to date
    /// (T-666): the words of the status row, and those shown on hover.
    pub(crate) fn package_text(&self) -> Option<(String, String)> {
        let folder = |s: &str| (s.to_string(), format!("Scene package: {s}"));
        match self.session.as_ref()?.package_state() {
            PackageState::Off => None,
            PackageState::Updating => Some(folder("Package updating…")),
            PackageState::Current(_) => Some(folder(status::PACKAGE_CURRENT)),
            PackageState::Failed(why) => Some((
                "Package out of date".to_string(),
                format!("Scene package out of date: {why}"),
            )),
        }
    }

    /// The last message, and why the plan cannot be drawn if it cannot.
    fn last_message(&self) -> String {
        let message = self.plan_message();
        // A package that cannot be written says why (T-666).
        let failed = self.session.as_ref().map(|s| s.package_state());
        match failed {
            Some(PackageState::Failed(why)) if message.is_empty() => {
                format!("Scene package out of date: {why}")
            }
            Some(PackageState::Failed(why)) => {
                format!("{message}; scene package out of date: {why}")
            }
            _ => message,
        }
    }

    fn plan_message(&self) -> String {
        match (&self.scene, &self.session) {
            (Some((_, Err(e))), Some(_)) if self.message.is_empty() => {
                format!("The plan cannot be drawn: {e}")
            }
            (Some((_, Err(e))), Some(_)) => {
                format!("{}; the plan cannot be drawn: {e}", self.message)
            }
            _ => self.message.clone(),
        }
    }

    /// The status row's two texts (T-235): the instruction then the last
    /// message, and the pointer coordinates.
    pub(crate) fn status_parts(&self) -> (String, String) {
        // In 3D the right slot holds the camera's pose, where the plan holds
        // the pointer, and what the pointer is over goes to the left text
        // (T-333p, DEC-60 1).
        let (readout, coordinates) = if self.session.is_some() && self.view3d {
            (
                self.viewer.readout(),
                self.view3d_line().unwrap_or_default(),
            )
        } else if self.session.is_some() {
            (String::new(), self.plan.coordinates())
        } else {
            (String::new(), String::new())
        };
        // Items go by name and label wherever the line names them (T-251).
        let items = names::items_of(&self.scene);
        let text = status::line(&readout, &self.instruction(), &self.last_message());
        (
            names::name_items(items, &text),
            names::name_items(items, &coordinates),
        )
    }

    /// The whole status line (Q-81 (a)): the two texts of the row, in order.
    #[cfg(test)]
    pub(crate) fn status(&self) -> String {
        let (text, coordinates) = self.status_parts();
        status::line(&text, "", &coordinates)
    }
}
