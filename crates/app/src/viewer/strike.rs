//! The face of the drawn model under a point of the canvas (T-592).

use super::*;
use crate::model3d::strike::Strike;

impl Viewer {
    /// What lies under `at` of the model as drawn, cut if the section is on.
    pub(crate) fn strike(&self, unit: ProjectUnit, at: Pos2) -> Option<Strike> {
        let rect = self.rect?;
        let model = match self.section(unit) {
            Some(Ok(_)) => self.cut.as_ref().map(|(_, _, m)| m),
            _ => self.model(),
        }?;
        model.strike(
            &self.camera,
            [f64::from(at.x - rect.min.x), f64::from(at.y - rect.min.y)],
            [f64::from(rect.width()), f64::from(rect.height())],
        )
    }
}
