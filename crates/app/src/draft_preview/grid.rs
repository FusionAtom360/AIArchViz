//! The light grid to preview (T-624): the one the operator form would add,
//! else the selected grid with a parameter retyped and not yet entered.

use archviz_core::{Action, Document, Uuid};

use super::Source;
use crate::App;
use crate::scene::Entity;
use crate::session::Session;

const GRID: &str = "ceiling_light_grid";

impl App {
    pub(super) fn grid_source(&self, session: &Session) -> Option<Source> {
        let doc = session.document();
        // A form that cannot be proposed yet says so itself.
        let actions = match self.plan.selected {
            Some(Entity::Feature(id)) => self.retyped_grid(&doc, id)?,
            selected => {
                let draft = self.operators.draft.as_ref()?;
                vec![draft.action(GRID, selected, doc.project.default_unit)?]
            }
        };
        Some(Source {
            version: session.version(),
            what: "grid",
            actions: Ok(actions),
            edited: None,
            width: None,
        })
    }

    /// What Enter in a changed box of the grid `id` would propose.
    fn retyped_grid(&self, doc: &Document, id: Uuid) -> Option<Vec<Action>> {
        let feature = doc.features.get(&id).filter(|f| f.operator == GRID)?;
        let schema = archviz_core::operator_schemas()
            .into_iter()
            .find(|s| s.operator == GRID)?;
        feature.parameters.iter().find_map(|(name, value)| {
            let p = schema.parameters.iter().find(|p| &p.name == name)?;
            let text = self.typed.get(&format!("{id}/{name}"))?;
            if *text == crate::operator_ui::shown(doc, p, value) {
                return None;
            }
            let actions = crate::feature_inspect::edit_actions(doc, id, &schema, name, text);
            (!actions.is_empty()).then_some(actions)
        })
    }
}
