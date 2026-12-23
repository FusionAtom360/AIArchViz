//! What the 3D viewer draws, picks and measures (T-206, 13.1): the export
//! crate's exact solids (the same faces the GLB carries), cut by an
//! optional section plane.
//!
//! Every vertex is an exact world point in nanometers. A pick finds the
//! nearest triangle along the pointer's ray in floating point, then snaps to
//! the vertex of that element nearest the pointer on screen, so a measurement
//! is always between two exact vertices and its length is computed in
//! integers: exact when the distance is a whole number of nanometers, and
//! marked `~` when it is not (5.3).

use std::collections::BTreeSet;

use archviz_core::{Direction, Document, Length, Uuid, VariantKind, format_length};

use crate::camera::{Camera, P3, V3, cross, dot};

pub mod meshes;

use meshes::{Drawn, Meshes, OVER_BUDGET, VIEW_TRIANGLES};

/// One element: its triangles and the edges of its faces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: Uuid,
    /// wall, door, window, slab, ceiling, roof or occurrence.
    pub kind: &'static str,
    pub name: String,
    pub triangles: Vec<[P3; 3]>,
    /// Face outlines, each edge once.
    pub edges: Vec<[P3; 2]>,
    /// Where the section plane cuts the element's faces.
    pub cuts: Vec<[P3; 2]>,
    /// The base color of the material on each triangle (sRGB); None draws
    /// the kind's color.
    pub colors: Vec<Option<[u8; 3]>>,
    /// The box around every vertex ([`around`] the triangles).
    pub span: Option<(P3, P3)>,
    /// Why a box stands where a model should, for the status line.
    pub note: Option<&'static str>,
}

impl Item {
    /// The box around every vertex of the element.
    pub fn bounds(&self) -> Option<(P3, P3)> {
        self.span
    }
}

/// The box around every point of `points`.
pub fn around<'a>(mut points: impl Iterator<Item = &'a P3>) -> Option<(P3, P3)> {
    let first = *points.next()?;
    Some(points.fold((first, first), |(mut lo, mut hi), p| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        (lo, hi)
    }))
}

/// The color of each triangle of element `id`: the selected option of its
/// material variant slot on all of it (DEC-50), else its surfaces'
/// materials. A wall face that looks to the left takes the left material,
/// one that looks to the right the right one; its top and ends take the left
/// one, as the Unreal loader colors a whole wall.
fn paint(doc: &Document, id: Uuid, kind: &str, triangles: &[[P3; 3]]) -> Vec<Option<[u8; 3]>> {
    let color = |m: &Uuid| doc.materials.get(m).map(|m| m.proxy.base_color);
    if kind == "covering" {
        let material = doc.coverings.get(&id).and_then(|c| c.material);
        return vec![material.as_ref().and_then(color); triangles.len()];
    }
    let selected = doc
        .variant_slots
        .values()
        .find(|s| s.owner == id && s.kind == VariantKind::Material);
    if let Some(slot) = selected {
        return vec![color(&slot.selected); triangles.len()];
    }
    let slots = archviz_export::material_slots(doc, id, kind);
    let direction = doc.walls.get(&id).map(|w| w.direction);
    let (Some(left), Some(right), Some(direction)) =
        (slots.get("left"), slots.get("right"), direction)
    else {
        let one = slots.values().next().and_then(color);
        return vec![one; triangles.len()];
    };
    // The plan normal 90 degrees counterclockwise from the wall's direction.
    let (nx, ny) = match direction {
        Direction::PosX => (0, 1),
        Direction::PosY => (-1, 0),
        Direction::NegX => (0, -1),
        Direction::NegY => (1, 0),
    };
    triangles
        .iter()
        .map(|[a, b, c]| {
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let x = u[1] * v[2] - u[2] * v[1];
            let y = u[2] * v[0] - u[0] * v[2];
            color(if x * nx + y * ny < 0 { right } else { left })
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    pub items: Vec<Item>,
}

/// An axis-aligned section plane: everything on the far side of `at` on
/// `axis` (0 = X, 1 = Y, 2 = Z) is cut away; `keep_below` keeps the side
/// with smaller coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub axis: usize,
    pub at: i64,
    pub keep_below: bool,
}

impl Section {
    fn side(&self, p: &P3) -> i128 {
        let d = p[self.axis] - i128::from(self.at);
        if self.keep_below { d } else { -d }
    }

    fn keeps(&self, p: &P3) -> bool {
        self.side(p) <= 0
    }

    /// Where segment p-q crosses the plane; the plane's coordinate is
    /// exact, the others are rounded half to even to the nanometer.
    fn crossing(&self, p: &P3, q: &P3) -> P3 {
        let (sp, sq) = (self.side(p), self.side(q));
        let mut out = *p;
        for k in 0..3 {
            out[k] = if k == self.axis {
                i128::from(self.at)
            } else {
                // (p (sp - sq) + (q - p) sp) / (sp - sq), sp and sq of
                // opposite signs; the whole coordinate is rounded, so the
                // crossing is the same from either end.
                let (mut n, mut d) = (p[k] * (sp - sq) + (q[k] - p[k]) * sp, sp - sq);
                if d < 0 {
                    n = -n;
                    d = -d;
                }
                div_round(n, d)
            };
        }
        out
    }
}

/// `n / d` rounded half to even (d > 0).
fn div_round(n: i128, d: i128) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    match (2 * r).cmp(&d) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    }
}

fn edge(a: P3, b: P3) -> [P3; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// Where the pointer's ray meets the model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Index into `Model::items`.
    pub item: usize,
    /// Along the ray from the eye, nanometers.
    pub depth: f64,
}

impl Model {
    /// The model with no project library: fixtures and templates are drawn,
    /// imported models keep their boxes.
    #[cfg(test)]
    pub fn build(doc: &Document) -> Result<Model, String> {
        Model::build_with(doc, &mut Meshes::default())
    }

    /// The model, placed items drawn with their models from `meshes`, up to
    /// [`VIEW_TRIANGLES`] model triangles (T-587, DEC-130).
    pub fn build_with(doc: &Document, meshes: &mut Meshes) -> Result<Model, String> {
        let mut room = VIEW_TRIANGLES;
        let mut solids = archviz_export::solids(doc).map_err(|e| e.to_string())?;
        // Coverings are drawn but not exported yet (Q-137 (b), T-506b).
        solids.extend(archviz_export::covering_solids(doc).map_err(|e| e.to_string())?);
        let items = solids
            .into_iter()
            .map(|s| {
                let mut note = None;
                if s.kind == "occurrence" {
                    match meshes.item(doc, s.id) {
                        Drawn::Model(placed) if placed.triangle_count() <= room => {
                            room -= placed.triangle_count();
                            let triangles = placed.triangles();
                            // A material given to the item covers the model's own.
                            let colors = paint(doc, s.id, s.kind, &triangles)
                                .into_iter()
                                .zip(placed.colors())
                                .map(|(given, own)| given.or(Some(*own)))
                                .collect();
                            return Item {
                                id: s.id,
                                kind: s.kind,
                                name: s.name,
                                span: around(triangles.iter().flatten()),
                                triangles,
                                edges: placed.edges(),
                                cuts: Vec::new(),
                                colors,
                                note: None,
                            };
                        }
                        Drawn::Model(_) => note = Some(OVER_BUDGET),
                        Drawn::Box(why) => note = why,
                    }
                }
                let mut triangles = Vec::new();
                let mut edges = BTreeSet::new();
                for f in &s.faces {
                    for t in &f.triangles {
                        let [a, b, c] = t.map(|i| f.points.get(i).copied().unwrap_or([0; 3]));
                        triangles.push([a, b, c]);
                    }
                    let n = f.points.len();
                    for (i, p) in f.points.iter().enumerate() {
                        if let Some(q) = f.points.get((i + 1) % n)
                            && p != q
                        {
                            edges.insert(edge(*p, *q));
                        }
                    }
                }
                let colors = paint(doc, s.id, s.kind, &triangles);
                Item {
                    id: s.id,
                    kind: s.kind,
                    name: s.name,
                    span: around(triangles.iter().flatten()),
                    triangles,
                    edges: edges.into_iter().collect(),
                    cuts: Vec::new(),
                    colors,
                    note,
                }
            })
            .collect();
        Ok(Model { items })
    }

    /// The box around every vertex.
    pub fn bounds(&self) -> Option<(P3, P3)> {
        around(
            self.items
                .iter()
                .filter_map(|i| i.span.as_ref())
                .flat_map(|(lo, hi)| [lo, hi]),
        )
    }

    /// The model with everything beyond the section plane cut away, and the
    /// lines where the plane cuts each face.
    pub fn cut(&self, section: &Section) -> Model {
        let items = self
            .items
            .iter()
            .map(|item| {
                let mut triangles = Vec::new();
                let mut colors = Vec::new();
                let mut cuts = BTreeSet::new();
                for (index, t) in item.triangles.iter().enumerate() {
                    let color = item.colors.get(index).copied().flatten();
                    let mut poly: Vec<P3> = Vec::with_capacity(4);
                    let mut crossings = Vec::with_capacity(2);
                    for i in 0..3 {
                        let (p, q) = (&t[i], &t[(i + 1) % 3]);
                        if section.keeps(p) {
                            poly.push(*p);
                        }
                        if section.keeps(p) != section.keeps(q) {
                            let x = section.crossing(p, q);
                            poly.push(x);
                            crossings.push(x);
                        }
                    }
                    if let [a, b] = crossings[..]
                        && a != b
                    {
                        cuts.insert(edge(a, b));
                    }
                    // A fan over at most four points keeps the winding.
                    for i in 1..poly.len().saturating_sub(1) {
                        let tri = [poly[0], poly[i], poly[i + 1]];
                        if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
                            triangles.push(tri);
                            colors.push(color);
                        }
                    }
                }
                let edges = item
                    .edges
                    .iter()
                    .filter_map(|[p, q]| match (section.keeps(p), section.keeps(q)) {
                        (true, true) => Some([*p, *q]),
                        (true, false) => Some(edge(*p, section.crossing(p, q))),
                        (false, true) => Some(edge(section.crossing(p, q), *q)),
                        (false, false) => None,
                    })
                    .filter(|[p, q]| p != q)
                    .collect();
                Item {
                    id: item.id,
                    kind: item.kind,
                    name: item.name.clone(),
                    span: around(triangles.iter().flatten()),
                    triangles,
                    edges,
                    cuts: cuts.into_iter().collect(),
                    colors,
                    note: item.note,
                }
            })
            .collect();
        Model { items }
    }

    /// The nearest triangle the ray through pixel `at` meets in front of
    /// the near plane.
    pub fn pick(&self, camera: &Camera, at: [f64; 2], size: [f64; 2]) -> Option<Hit> {
        let d = camera.ray(at, size);
        let near = camera.near();
        let mut best: Option<Hit> = None;
        for (index, item) in self.items.iter().enumerate() {
            // An element whose box the ray misses, or meets only beyond the
            // hit found, is not walked through (T-587).
            let before = best.map_or(f64::INFINITY, |h| h.depth);
            let near_enough = item
                .span
                .is_some_and(|(lo, hi)| meets(d, camera.relative(lo), camera.relative(hi), before));
            if !near_enough {
                continue;
            }
            for t in &item.triangles {
                let [a, b, c] = t.map(|p| camera.relative(p));
                if let Some(depth) = intersect(d, a, b, c)
                    && depth >= near
                    && best.is_none_or(|h| depth < h.depth)
                {
                    best = Some(Hit { item: index, depth });
                }
            }
        }
        best
    }

    /// The vertex of item `index` nearest pixel `at` on screen.
    pub fn snap(&self, camera: &Camera, index: usize, at: [f64; 2], size: [f64; 2]) -> Option<P3> {
        let item = self.items.get(index)?;
        let project = camera.projector(size);
        let distance =
            |p: &P3| project(*p).map(|s| (s[0] - at[0]).powi(2) + (s[1] - at[1]).powi(2));
        item.triangles
            .iter()
            .flatten()
            .filter_map(|p| distance(p).map(|d| (d, *p)))
            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)))
            .map(|(_, p)| p)
    }

    /// The element under pixel `at` and its vertex nearest the pointer.
    pub fn pick_vertex(
        &self,
        camera: &Camera,
        at: [f64; 2],
        size: [f64; 2],
    ) -> Option<(&Item, P3)> {
        let hit = self.pick(camera, at, size)?;
        let p = self.snap(camera, hit.item, at, size)?;
        Some((self.items.get(hit.item)?, p))
    }
}

/// Whether the ray from the origin along `d` meets the box from `lo` to `hi`,
/// grown by 1 mm against rounding, no farther than `before`.
fn meets(d: V3, lo: V3, hi: V3, before: f64) -> bool {
    let (mut near, mut far) = (0.0f64, before);
    for k in 0..3 {
        let a = (lo[k] - 1e6) / d[k];
        let b = (hi[k] + 1e6) / d[k];
        // A ray along a face's plane gives NaN, which min and max pass over.
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    near <= far
}

/// Möller-Trumbore: the distance along unit `d` from the origin to
/// triangle (a, b, c), both faces.
fn intersect(d: V3, a: V3, b: V3, c: V3) -> Option<f64> {
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let s = [-a[0], -a[1], -a[2]];
    let u = dot(s, p) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(dot(e2, q) / det)
}

/// A point-to-point measurement between two exact vertices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measure {
    pub a: P3,
    pub b: P3,
}

/// A length to the nanometer and whether it is exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Distance {
    pub length: Length,
    pub exact: bool,
}

impl Distance {
    /// Feet-inches-fractions at 1/16 in, `~` first unless the value is
    /// exact and on the grid (5.3).
    pub fn text(&self) -> String {
        let t = format_length(self.length);
        if self.exact || t.starts_with('~') {
            t
        } else {
            format!("~{t}")
        }
    }
}

fn length(v: i128) -> Option<Length> {
    i64::try_from(v).ok().map(Length::from_nanometers)
}

impl Measure {
    /// The change on each axis, b less a.
    pub fn delta(&self) -> Option<[Length; 3]> {
        let [x, y, z] = [0, 1, 2].map(|k| length(self.b[k].checked_sub(self.a[k])?));
        Some([x?, y?, z?])
    }

    /// The straight-line distance: the integer square root of the exact sum
    /// of squares, rounded to the nearest nanometer.
    pub fn distance(&self) -> Option<Distance> {
        let mut sum: u128 = 0;
        for k in 0..3 {
            let d = self.b[k].checked_sub(self.a[k])?.unsigned_abs();
            sum = sum.checked_add(d.checked_mul(d)?)?;
        }
        let r = sum.isqrt();
        let rest = sum - r * r;
        // (r + 1/2)^2 = r^2 + r + 1/4, so round up when the rest exceeds r.
        let rounded = if rest > r { r + 1 } else { r };
        Some(Distance {
            length: length(i128::try_from(rounded).ok()?)?,
            exact: rest == 0,
        })
    }

    /// The measurement in words: distance, then each axis's change.
    pub fn text(&self) -> String {
        let (Some(d), Some(delta)) = (self.distance(), self.delta()) else {
            return "too far to measure".to_string();
        };
        format!(
            "{} (X {}, Y {}, Z {})",
            d.text(),
            format_length(delta[0]),
            format_length(delta[1]),
            format_length(delta[2])
        )
    }
}

#[cfg(test)]
mod tests;
