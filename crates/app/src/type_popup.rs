//! Element types in the popup of T-572 (T-573; spec 10, 12.3;
//! docs/mockups/19-type-popup.svg): for placing and changing equipment, for
//! model variants and for an operator's light fixture. A catalog fixture the
//! project has no type for gets one with the command that first uses it.

use archviz_core::{Action, Command, Document, PropertyValue, Uuid};

use crate::App;

pub(crate) mod catalog;
pub(crate) mod entries;
pub(crate) mod variants;

/// Every element type id an action names, to be changed in place.
fn each_type(action: &mut Action, with: &mut dyn FnMut(Uuid) -> Uuid) {
    match action {
        Action::PlaceOccurrence(a) => a.element_type = with(a.element_type),
        Action::SetOccurrenceType(a) => a.element_type = with(a.element_type),
        Action::SetVariantSlot(a) => {
            for id in a.options.iter_mut().chain(a.selected.as_mut()) {
                *id = with(*id);
            }
        }
        Action::ApplyOperator(a) => {
            for value in a.parameters.values_mut() {
                if let PropertyValue::String(text) = value
                    && let Some(id) = parse_id(text)
                {
                    *text = with(id).to_string();
                }
            }
        }
        _ => {}
    }
}

/// The id `text` spells, if it spells one.
pub(crate) fn parse_id(text: &str) -> Option<Uuid> {
    serde_json::from_value(serde_json::Value::String(text.to_string())).ok()
}

/// The name of the type or catalog fixture `id` names.
pub(crate) fn name(doc: &Document, id: Uuid) -> Option<String> {
    catalog::lookup(doc, id).map(|c| c.kind.name)
}

impl App {
    /// Proposes `actions`, making first the type of each catalog fixture
    /// they name that the project has none for. False as `propose` is.
    pub(crate) fn propose_with_types(&mut self, what: &str, actions: Vec<Action>) -> bool {
        let commands = self.commands_with_types(actions);
        !commands.is_empty() && self.propose(what, commands)
    }

    /// The commands of `actions` as [`Self::propose_with_types`] proposes
    /// them; none without a project.
    pub(crate) fn commands_with_types(&self, mut actions: Vec<Action>) -> Vec<Command> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let doc = session.document();
        let command = |action| {
            let (id, idempotency_key) = session.ids();
            Command {
                id,
                idempotency_key,
                action,
            }
        };
        let mut commands = Vec::new();
        let mut made: Vec<(Uuid, Uuid)> = Vec::new();
        for action in &mut actions {
            each_type(action, &mut |id| match catalog::lookup(&doc, id) {
                Some(c) if c.unmade => {
                    if let Some((_, real)) = made.iter().find(|(from, _)| *from == id) {
                        return *real;
                    }
                    let create = command(catalog::create(&c.kind));
                    let real = Uuid::derive(create.idempotency_key, "command", "0");
                    commands.push(create);
                    made.push((id, real));
                    real
                }
                Some(c) => c.id,
                None => id,
            });
        }
        commands.extend(actions.into_iter().map(command));
        commands
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod variant_tests;
