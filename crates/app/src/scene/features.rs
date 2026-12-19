//! Features and their coverings, as the plan draws and picks them (T-506b).

use super::*;
use archviz_core::{CoveringHost, CoveringKind, WallSide};

/// A covering the plan draws: a strip on a wall face or a layer over a slab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoveringShape {
    pub id: Uuid,
    pub feature: Uuid,
    pub kind: CoveringKind,
    pub outline: Vec<World>,
    /// The box around the outline, min and max.
    pub rect: (World, World),
    /// A click picks it: a strip on a wall face. A floor finish lies over its
    /// slab, so a click there still selects the slab.
    pub pickable: bool,
}

/// A feature: its operator and the children it owns (8.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureShape {
    pub id: Uuid,
    pub operator: String,
    /// What it targets, by label or name.
    pub targets: Vec<String>,
    pub children: Vec<Uuid>,
}

/// A wall's label, a space's name, or "slab".
pub(crate) fn target_name(doc: &Document, id: Uuid) -> String {
    if let Some(w) = doc.walls.get(&id) {
        w.label.to_string()
    } else if let Some(s) = doc.spaces.get(&id) {
        s.name.clone()
    } else {
        "slab".to_string()
    }
}

impl Scene {
    pub(super) fn read_features(&mut self, doc: &Document) {
        for (id, c) in &doc.coverings {
            let outline: Vec<World> = match c.host {
                CoveringHost::Wall {
                    wall,
                    side,
                    face,
                    start,
                    end,
                } => {
                    let Some(w) = doc.walls.get(&wall) else {
                        continue;
                    };
                    let left_is_high = left_is_positive(w.direction);
                    let outward: i64 = if left_is_high == (side == WallSide::Left) {
                        1
                    } else {
                        -1
                    };
                    let face = face.nanometers();
                    let Some(far) = outward
                        .checked_mul(c.thickness.nanometers())
                        .and_then(|t| face.checked_add(t))
                    else {
                        continue;
                    };
                    let (a, b) = (face.min(far), face.max(far));
                    let (s, e) = (start.nanometers(), end.nanometers());
                    match along(w.direction) {
                        Axis::X => vec![(s, a), (e, a), (e, b), (s, b)],
                        Axis::Y => vec![(a, s), (b, s), (b, e), (a, e)],
                    }
                }
                CoveringHost::Slab { slab } => match self.slabs.iter().find(|s| s.id == slab) {
                    Some(s) => s.outline.clone(),
                    None => continue,
                },
            };
            let (Some((x0, x1)), Some((y0, y1))) =
                (extent(&outline, Axis::X), extent(&outline, Axis::Y))
            else {
                continue;
            };
            self.coverings.push(CoveringShape {
                id: *id,
                feature: c.feature,
                kind: c.kind,
                outline,
                rect: ((x0, y0), (x1, y1)),
                pickable: matches!(c.host, CoveringHost::Wall { .. }),
            });
        }
        self.features = doc
            .features
            .iter()
            .map(|(id, f)| FeatureShape {
                id: *id,
                operator: f.operator.clone(),
                targets: f.targets.iter().map(|t| target_name(doc, *t)).collect(),
                children: f.children.clone(),
            })
            .collect();
    }

    /// The feature that owns `child`, a covering or a light.
    pub fn feature_of(&self, child: Uuid) -> Option<Uuid> {
        self.features
            .iter()
            .find(|f| f.children.contains(&child))
            .map(|f| f.id)
    }

    /// The box around everything `feature` owns.
    pub(super) fn feature_extent(&self, feature: Uuid) -> Option<(World, World)> {
        let f = self.features.iter().find(|f| f.id == feature)?;
        let boxes = f.children.iter().filter_map(|c| {
            self.coverings
                .iter()
                .find(|s| s.id == *c)
                .map(|s| s.rect)
                .or_else(|| self.occurrences.iter().find(|o| o.id == *c).map(|o| o.rect))
        });
        boxes.fold(None, |acc, ((x0, y0), (x1, y1))| {
            Some(match acc {
                None => ((x0, y0), (x1, y1)),
                Some(((a, b), (c, d))) => ((a.min(x0), b.min(y0)), (c.max(x1), d.max(y1))),
            })
        })
    }
}
