//! The popup listing element types (T-573). There is no 3D preview and no
//! footer; an entry may be refused.

use std::collections::BTreeMap;

use archviz_core::Uuid;
use eframe::egui;

use super::{Entry, Field, Picked, SWATCH, State, paint};

impl State {
    /// The small picture of a type in a list.
    pub(crate) fn type_thumbnail(&mut self, ui: &mut egui::Ui, entry: &Entry) {
        let side = egui::Vec2::splat(20.0);
        let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        if let Some(pictures) = &mut self.pictures {
            paint(ui, rect, entry, SWATCH, pictures);
        }
    }

    /// The field reading `name` and, when it is open, the popup of the types
    /// `list` gives from the last commit that named each id.
    pub(crate) fn type_field(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        current: Option<Uuid>,
        (name, blank): (Option<&str>, &str),
        list: &dyn Fn(&BTreeMap<String, u64>) -> Vec<Entry>,
    ) -> Option<Uuid> {
        let field = Field {
            salt,
            current,
            blank,
            none: None,
            project_only: false,
            footer: false,
        };
        let picked = self.opened(ui, &field, name.unwrap_or(blank), |this, ui, id| {
            let list = list(&this.recent);
            this.content(ui, &field, id, &list, None)
        });
        match picked {
            Some(Picked::Choice(chosen)) => chosen,
            _ => None,
        }
    }
}
