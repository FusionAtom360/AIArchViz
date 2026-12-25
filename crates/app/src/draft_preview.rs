//! The opening being edited, drawn on the plan before it is proposed
//! (T-252, Q-101 (6), Q-104, spec 3.1, 8.3, P2), and a ceiling light grid
//! the same way (T-624, module `grid`).
//!
//! The commands the form would send are proposed through the command API,
//! which stores nothing, and drawn as a pending proposal is (T-245): core's
//! apply on a copy of the document. The app computes no geometry.

use archviz_core::{Action, Uuid, format_length};

use crate::App;
use crate::dimension::parse_signed;
use crate::opening;
use crate::opening_inspect::size_keys;
use crate::preview::{self, Proposed};
use crate::scene::Entity;

mod grid;

/// What the preview is made from.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    version: u64,
    /// What is previewed, as the note names it: an opening or a grid.
    what: &'static str,
    /// The commands the form would send, or why it cannot send them.
    actions: Result<Vec<Action>, String>,
    /// The selected opening they edit, drawn as proposed even when its
    /// rectangle does not change.
    edited: Option<Uuid>,
    /// Between two clicks, the width to draw.
    width: Option<String>,
}

/// The preview last made, and why there is none when there is none.
pub(crate) struct DraftPreview {
    from: Source,
    why: Option<String>,
}

impl DraftPreview {
    /// The panel's line when the plan cannot show what is being edited.
    pub(crate) fn note(&self) -> Option<String> {
        let what = self.from.what;
        self.why
            .as_ref()
            .map(|why| format!("The plan cannot show this {what}: {why}."))
    }
}

impl App {
    pub(crate) fn preview_note(&self) -> Option<String> {
        self.draft_preview.as_ref().and_then(DraftPreview::note)
    }

    /// What to preview now: the opening being placed (to the pointer between
    /// its clicks), else the selected opening whose boxes hold a change, else
    /// a light grid. Nothing while a proposal waits: the plan draws that.
    fn draft_source(&self) -> Option<Source> {
        let session = self.session.as_ref()?;
        if self.pending.is_some() {
            return None;
        }
        let edits =
            self.opening.is_some() || matches!(self.plan.selected, Some(Entity::Opening(_)));
        if !edits {
            return self.grid_source(session);
        }
        let doc = session.document();
        let unit = doc.project.default_unit;
        let version = session.version();
        if let Some(draft) = &self.opening {
            let mut shown = draft.clone();
            let mut width = None;
            if let (None, Some(hover), Some((_, Ok(scene)))) =
                (draft.second(), self.plan.opening_hover, &self.scene)
                && hover.host == draft.site.host
                && hover.at != draft.site.at
            {
                shown.set_second(&doc, scene, hover.at);
                width = Some(shown.width.clone());
            }
            return Some(Source {
                version,
                what: "opening",
                actions: shown.action(unit).map(|a| vec![a]),
                edited: None,
                width,
            });
        }
        let Some(Entity::Opening(id)) = self.plan.selected else {
            return None;
        };
        let o = doc.openings.get(&id)?;
        let changes = || -> Result<Vec<Action>, String> {
            let mut actions = Vec::new();
            if let Some(text) = self.typed.get(&format!("{id}/offset"))
                && *text != format_length(o.offset.value)
            {
                let typed = parse_signed(text, unit).map_err(|e| format!("offset: {e}"))?;
                if typed != o.offset.value {
                    actions.push(opening::retype_action(&doc, id, typed)?);
                }
            }
            let sizes = size_keys(id).map(|k| self.typed.get(&k).cloned().unwrap_or_default());
            actions.extend(opening::resize_action(id, &sizes, unit)?);
            Ok(actions)
        };
        let actions = changes();
        if actions.as_ref().is_ok_and(Vec::is_empty) {
            return None;
        }
        Some(Source {
            version,
            what: "opening",
            actions,
            edited: Some(id),
            width: None,
        })
    }

    fn make_preview(&self, from: &Source) -> Result<Proposed, String> {
        let (Some(session), Some((_, Ok(before)))) = (&self.session, &self.scene) else {
            return Err("the plan is not built".to_string());
        };
        // A catalog fixture's type is made with the grid that first uses it.
        let commands = self.commands_with_types(from.actions.clone()?);
        let doc = session.document();
        let readable = |e: String| crate::deletion::readable(&doc, &e);
        let pending = session.propose_commands(commands).map_err(readable)?;
        if pending.result["resolved"]["commands"]
            .as_array()
            .is_some_and(Vec::is_empty)
        {
            return Err("the change is blocked or ambiguous; Propose shows why".to_string());
        }
        let mut made =
            preview::build(&doc, &session.baseline(), before, &pending).map_err(readable)?;
        if let Some(id) = from.edited {
            let _ = made.changed.insert(id);
        }
        Ok(made)
    }

    /// Gives the plan the preview of the opening being edited, or takes it
    /// away; made again only when what it is made from changes. True if it
    /// did.
    pub(crate) fn refresh_draft_preview(&mut self) -> bool {
        let source = self.draft_source();
        if source.as_ref() == self.draft_preview.as_ref().map(|d| &d.from) {
            return false;
        }
        let made = source.as_ref().map(|from| self.make_preview(from));
        self.plan.draft = None;
        self.plan.draft_width = None;
        self.draft_preview = source.zip(made).map(|(from, made)| {
            let why = match made {
                Ok(proposed) => {
                    self.plan.draft = Some(proposed);
                    self.plan.draft_width.clone_from(&from.width);
                    None
                }
                Err(why) => Some(why),
            };
            DraftPreview { from, why }
        });
        true
    }
}

#[cfg(test)]
mod tests;
