//! The echo of T-639's commands: saved viewpoints and the walk start.

use super::*;
use crate::defaults::EYE_HEIGHT;
use crate::document::Microdegrees;
use crate::viewpoint::{SetCameraBookmark, SetWalkStart};

impl<'a> Names<'a> {
    pub(super) fn set_camera_bookmark(&self, a: &SetCameraBookmark) -> String {
        let eye = a.eye_height.as_ref().map_or_else(
            || format!("{}{}", len(EYE_HEIGHT), proposed(Source::Proposed)),
            sourced,
        );
        // Millidegrees are below one turn, so the product fits.
        let heading = i32::try_from(a.heading.value())
            .map_or(Microdegrees(0), |m| Microdegrees(m.saturating_mul(1000)));
        let values = format!(
            "on {} at ({}, {}), facing {}\u{b0}, eye height {eye}",
            self.entity(a.storey, 0),
            len(a.position.x),
            len(a.position.y),
            heading.text()
        );
        match a
            .bookmark
            .and_then(|id| self.before.camera_bookmarks.get(&id))
        {
            None => format!("Create camera bookmark {:?} {values}", a.name),
            Some(old) if old.name == a.name => {
                format!("Change camera bookmark {:?}: {values}", a.name)
            }
            Some(old) => format!(
                "Change camera bookmark {:?}: name {:?}, {values}",
                old.name, a.name
            ),
        }
    }

    pub(super) fn set_walk_start(&self, a: &SetWalkStart) -> String {
        match a.bookmark {
            Some(id) => format!("Set the walk start to {}", self.entity(id, 0)),
            None => "Clear the walk start".to_string(),
        }
    }
}
