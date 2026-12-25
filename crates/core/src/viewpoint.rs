//! Saved viewpoints and the walk start (T-639; spec 6, 12.6).
//! DeleteEntity deletes a viewpoint, and clears the walk start with it.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::defaults::EYE_HEIGHT;
use crate::document::{CameraBookmark, Document, Millidegrees, Point, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Saves a viewpoint: a new one (`bookmark` is null), or every value of an
/// existing one. A null `eye_height` takes the catalog's as Proposed (12.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCameraBookmark {
    pub bookmark: Option<Uuid>,
    pub name: String,
    pub storey: Uuid,
    pub position: Point,
    pub heading: Millidegrees,
    pub eye_height: Option<Sourced<Length>>,
}

/// Makes a viewpoint the default walk start; null clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetWalkStart {
    pub bookmark: Option<Uuid>,
}

pub(crate) fn set_camera_bookmark(
    doc: &mut Document,
    args: &SetCameraBookmark,
    new_id: Uuid,
) -> Result<(), CommandError> {
    let id = match args.bookmark {
        Some(id) if doc.camera_bookmarks.contains_key(&id) => id,
        Some(id) => return Err(CommandError::UnknownEntity(id)),
        None if doc.camera_bookmarks.contains_key(&new_id) => {
            return Err(CommandError::IdCollision(new_id));
        }
        None => new_id,
    };
    if !doc.storeys.contains_key(&args.storey) {
        return Err(CommandError::UnknownEntity(args.storey));
    }
    if args.name.trim().is_empty() {
        return Err(CommandError::InvalidArguments(
            "a viewpoint needs a name".into(),
        ));
    }
    let eye_height = args.eye_height.clone().unwrap_or(Sourced {
        value: EYE_HEIGHT,
        source: Source::Proposed,
    });
    if eye_height.value.nanometers() <= 0 {
        return Err(CommandError::InvalidArguments(
            "the eye height must be above zero".into(),
        ));
    }
    doc.camera_bookmarks.insert(
        id,
        CameraBookmark {
            name: args.name.clone(),
            storey: args.storey,
            position: args.position,
            eye_height,
            heading: args.heading,
        },
    );
    Ok(())
}

pub(crate) fn set_walk_start(doc: &mut Document, args: &SetWalkStart) -> Result<(), CommandError> {
    if let Some(id) = args.bookmark
        && !doc.camera_bookmarks.contains_key(&id)
    {
        return Err(CommandError::UnknownEntity(id));
    }
    doc.default_walk_start = args.bookmark;
    Ok(())
}

#[cfg(test)]
mod tests;
