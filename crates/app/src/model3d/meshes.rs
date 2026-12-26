//! The models of placed items in the 3D view (T-587, spec 11.1, DEC-130):
//! the library file, light fixture or template the Scene Package draws for the
//! type shown, the model variant's choice included. An item with none of
//! these keeps its box.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use archviz_core::{
    ContentHash, Document, Fixture, Length, Occurrence, StoredModel, Template, Uuid, VariantKind,
    height_range, model_offset, quarter_turns, template_model,
};
use archviz_export::{read_model_mesh, sha256_hex};

use crate::camera::P3;

mod finish;
mod load;
use load::{Loading, hex};

/// The note on an item drawn as a box for want of its file.
pub const NO_FILE: &str = "shown as a box: its model file cannot be read";
/// The note on an item drawn as a box while its file is being read.
pub const LOADING: &str = "shown as a box: its model is still loading";

/// A face turns enough for its edge to be drawn past 30 degrees.
const CREASE: f64 = 0.866;

/// A point in element-local nanometers: x width, y depth, z up, from the
/// center of the footprint on the model's floor.
type Local = [i64; 3];

/// One model, ready to be placed.
#[derive(Debug, PartialEq, Eq)]
pub struct Mesh {
    pub triangles: Vec<[Local; 3]>,
    /// The sRGB color of each triangle.
    pub colors: Vec<[u8; 3]>,
    pub edges: Vec<[Local; 2]>,
    /// Width, depth and height, what is not drawn included.
    size: Option<[Length; 3]>,
}

/// A model where an item stands.
pub struct Placed {
    mesh: Arc<Mesh>,
    at: [i128; 3],
    /// Quarter turns counterclockwise.
    turns: u8,
}

impl Placed {
    pub fn colors(&self) -> &[[u8; 3]] {
        &self.mesh.colors
    }

    fn world(&self, p: &Local) -> P3 {
        let [x, y, z] = p.map(i128::from);
        let (x, y) = match self.turns % 4 {
            0 => (x, y),
            1 => (-y, x),
            2 => (-x, -y),
            _ => (y, -x),
        };
        [self.at[0] + x, self.at[1] + y, self.at[2] + z]
    }

    pub fn triangles(&self) -> Vec<[P3; 3]> {
        self.mesh
            .triangles
            .iter()
            .map(|t| t.map(|p| self.world(&p)))
            .collect()
    }

    pub fn edges(&self) -> Vec<[P3; 2]> {
        self.mesh
            .edges
            .iter()
            .map(|e| e.map(|p| self.world(&p)))
            .collect()
    }
}

/// Reads models, keeping each library file once it is read.
#[derive(Default)]
pub struct Meshes {
    /// The project's library folder; None draws no imported model.
    library: Option<PathBuf>,
    /// By content hash.
    files: BTreeMap<String, Arc<Mesh>>,
    /// The files being read on other threads.
    loading: Option<Loading>,
    /// The files that could not be read when last tried there.
    failed: BTreeSet<String>,
}

/// What an item is drawn as.
pub enum Drawn {
    Model(Placed),
    /// Its box, with why when it has a model that is not shown.
    Box(Option<&'static str>),
}

impl Meshes {
    pub fn set_library(&mut self, library: &Path) {
        if self.library.as_deref() != Some(library) {
            self.library = Some(library.to_path_buf());
            self.files.clear();
            self.loading = None;
            self.failed.clear();
        }
    }

    pub fn library(&self) -> Option<&Path> {
        self.library.as_deref()
    }

    /// Starts reading, on other threads, the models `doc` shows that have
    /// not been read. While some are being read it starts nothing more.
    pub fn request(&mut self, doc: &Document) {
        let Some(library) = &self.library else {
            return;
        };
        if self.loading.is_some() {
            return;
        }
        let wanted: BTreeSet<String> = doc
            .occurrences
            .keys()
            .filter_map(|id| {
                let (_, shown) = shown(doc, *id)?;
                let t = doc.element_types.get(&shown)?;
                let asset = doc.assets.get(&t.model?)?;
                Some(asset.content_hash.as_str().to_string())
            })
            .filter(|hash| !self.files.contains_key(hash) && !self.failed.contains(hash))
            .collect();
        if !wanted.is_empty() {
            self.loading = Some(Loading::start(library, wanted));
        }
    }

    /// Keeps what the other threads have read; true when the last of them
    /// has just arrived.
    pub fn receive(&mut self) -> bool {
        let Some(loading) = &mut self.loading else {
            return false;
        };
        let mut read = load::Read::new();
        let done = loading.receive(&mut read);
        for (hash, mesh) in read {
            match mesh {
                Some(mesh) => {
                    self.files.insert(hash, mesh);
                }
                None => {
                    self.failed.insert(hash);
                }
            }
        }
        if done {
            self.loading = None;
        }
        done
    }

    /// How many files have been read, of how many, while some are being read.
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.loading.as_ref().map(Loading::progress)
    }

    /// Lets a file that could not be read be tried again.
    pub fn retry(&mut self) {
        self.failed.clear();
    }

    /// The model of item `id`, of the type its model variant slot shows.
    pub fn item(&mut self, doc: &Document, id: Uuid) -> Drawn {
        let Some((o, shown)) = shown(doc, id) else {
            return Drawn::Box(None);
        };
        let Some(t) = doc.element_types.get(&shown) else {
            return Drawn::Box(None);
        };
        let mesh = if let Some(asset) = t.model.and_then(|m| doc.assets.get(&m)) {
            match self.file(&asset.content_hash) {
                Some(mesh) => Some(mesh),
                None if self.awaits(&asset.content_hash) => return Drawn::Box(Some(LOADING)),
                None => return Drawn::Box(Some(NO_FILE)),
            }
        } else if let Some(fixture) = Fixture::from_element_type(t) {
            fixture.model().ok().map(|m| stored(&m.stored()))
        } else if let Some(template) = Template::from_element_type(t) {
            template.mesh().ok().map(|m| stored(&template_model(&m)))
        } else if shown != o.element_type {
            // A plain variant is a box of its own size, as in the package.
            let d = &t.declared_dimensions;
            let plain = Template::MachineBox {
                width: d.width,
                depth: d.depth,
                height: d.height,
                label: "box".to_string(),
            };
            plain.mesh().ok().map(|m| stored(&template_model(&m)))
        } else {
            None
        };
        // The box stands where the item's own type does, and so does a
        // variant (the Scene Package places both alike).
        match (mesh, height_range(doc, id), quarter_turns(doc, id)) {
            (Some(mesh), Ok((z0, _)), Ok(turns)) => {
                let mut at = [o.center.x, o.center.y, z0].map(|l| i128::from(l.nanometers()));
                // A smaller model goes to its wall or ceiling (DEC-396).
                if let (Some(_), Some(item), Some(size)) =
                    (t.model, doc.element_types.get(&o.element_type), mesh.size)
                {
                    let by = model_offset(
                        &o.placement,
                        &item.declared_dimensions,
                        &t.declared_dimensions,
                        size,
                    );
                    let [x, y, z] = by.map(|l| i128::from(l.nanometers()));
                    let (x, y) = match turns % 4 {
                        0 => (x, y),
                        1 => (-y, x),
                        2 => (-x, -y),
                        _ => (y, -x),
                    };
                    for (at, by) in at.iter_mut().zip([x, y, z]) {
                        *at += by;
                    }
                }
                Drawn::Model(Placed { mesh, at, turns })
            }
            _ => Drawn::Box(None),
        }
    }

    fn awaits(&self, hash: &ContentHash) -> bool {
        self.loading
            .as_ref()
            .is_some_and(|l| l.wants(hash.as_str()))
    }

    /// The library model of `hash`: kept, or read now unless it is being
    /// read elsewhere or has failed there.
    fn file(&mut self, hash: &ContentHash) -> Option<Arc<Mesh>> {
        if let Some(found) = self.files.get(hash.as_str()) {
            return Some(found.clone());
        }
        if self.awaits(hash) || self.failed.contains(hash.as_str()) {
            return None;
        }
        let mesh = Arc::new(read(self.library.as_deref()?, hex(hash.as_str()))?);
        self.files.insert(hash.as_str().to_string(), mesh.clone());
        Some(mesh)
    }
}

/// Item `id` and the element type it shows.
fn shown(doc: &Document, id: Uuid) -> Option<(&Occurrence, Uuid)> {
    let o = doc.occurrences.get(&id)?;
    let shown = doc
        .variant_slots
        .values()
        .find(|s| s.kind == VariantKind::Model && s.owner == id)
        .map_or(o.element_type, |s| s.selected);
    Some((o, shown))
}

/// The model in `library` named `hex`, if the file is there, is the one its
/// name says and reads as a stored model.
fn read(library: &Path, hex: &str) -> Option<Mesh> {
    let bytes = std::fs::read(library.join(format!("{hex}.glb"))).ok()?;
    if sha256_hex(&bytes) != hex {
        return None;
    }
    let mut textures = BTreeMap::new();
    let mut triangles = Vec::new();
    let mut hidden = Vec::new();
    let mut colors = Vec::new();
    for p in read_model_mesh(&bytes)? {
        for name in [&p.base_color_texture, &p.emissive_texture]
            .into_iter()
            .flatten()
        {
            textures.entry(name.clone()).or_insert_with(|| {
                let path = library.join(format!("{name}.png"));
                image::open(path).ok().map(|i| i.to_rgba8())
            });
        }
        let map = |name: &Option<String>| textures.get(name.as_ref()?)?.as_ref();
        let (base, glow) = (map(&p.base_color_texture), map(&p.emissive_texture));
        let shows = finish::shows(&p, base);
        for corners in p.indices.as_chunks::<3>().0 {
            let at = corners.map(|i| usize::try_from(i).unwrap_or(usize::MAX));
            let points = at.map(|i| p.positions.get(i).copied().unwrap_or([0.0; 3]));
            // glTF meters (x, up, -depth) to local nanometers.
            let triangle =
                points.map(|[x, y, z]| [x, -z, y].map(|v| (f64::from(v) * 1e9).round() as i64));
            if !shows {
                hidden.push(triangle);
                continue;
            }
            triangles.push(triangle);
            let uv = at.map(|i| p.uvs.get(i).copied().unwrap_or([0.0; 2]));
            colors.push(finish::color(&p, uv, base, glow));
        }
    }
    Some(Mesh {
        edges: creases(&triangles),
        size: size_of(triangles.iter().chain(&hidden)),
        triangles,
        colors,
    })
}

/// The width, depth and height of a mesh's triangles.
fn size_of<'a>(triangles: impl Iterator<Item = &'a [Local; 3]>) -> Option<[Length; 3]> {
    let mut points = triangles.flatten();
    let first = *points.next()?;
    let (low, high) = points.fold((first, first), |(mut low, mut high), p| {
        for ((low, high), v) in low.iter_mut().zip(&mut high).zip(p) {
            *low = (*low).min(*v);
            *high = (*high).max(*v);
        }
        (low, high)
    });
    Some(std::array::from_fn(|k| {
        Length::from_nanometers(high[k].saturating_sub(low[k]))
    }))
}

/// A linear value as an sRGB byte.
fn srgb(color: [f32; 3]) -> [u8; 3] {
    color.map(|l| {
        let s = if l <= 0.003_130_8 {
            12.92 * l
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        (s.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

fn linear(byte: u8) -> f32 {
    let s = f32::from(byte) / 255.0;
    if s <= 0.040_45 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// The mesh of a fixture's or template's model, in its exact nanometers.
fn stored(model: &StoredModel) -> Arc<Mesh> {
    let mut triangles = Vec::new();
    let mut colors = Vec::new();
    for p in &model.primitives {
        let color = srgb(p.material.base_color.map(|v| v as f32 / 1e6));
        for corners in p.indices.as_chunks::<3>().0 {
            triangles.push(corners.map(|i| {
                usize::try_from(i)
                    .ok()
                    .and_then(|i| p.positions.get(i))
                    .map_or([0; 3], |p| p.map(|l| l.nanometers()))
            }));
            colors.push(color);
        }
    }
    Arc::new(Mesh {
        edges: creases(&triangles),
        size: size_of(triangles.iter()),
        triangles,
        colors,
    })
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The edges where the surface turns more than 30 degrees, or ends.
fn creases(triangles: &[[Local; 3]]) -> Vec<[Local; 2]> {
    // Every edge with its triangle's normal, sorted so that an edge's are
    // side by side: several times faster than a map of edges (T-674).
    let mut normals = Vec::with_capacity(triangles.len());
    let mut at: Vec<([Local; 2], u32)> = Vec::with_capacity(triangles.len() * 3);
    for t in triangles {
        let side = |p: Local| [0, 1, 2].map(|k| (p[k] - t[0][k]) as f64);
        let n = crate::camera::cross(side(t[1]), side(t[2]));
        let length = dot(n, n).sqrt();
        if length == 0.0 {
            continue;
        }
        let index = u32::try_from(normals.len()).unwrap_or(u32::MAX);
        normals.push(n.map(|v| v / length));
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            at.push((if a <= b { [a, b] } else { [b, a] }, index));
        }
    }
    at.sort_unstable();
    let mut found = Vec::new();
    let mut shared = Vec::new();
    for run in at.chunk_by(|a, b| a.0 == b.0) {
        shared.clear();
        shared.extend(
            run.iter()
                .filter_map(|(_, i)| normals.get(*i as usize).copied()),
        );
        if turns(&shared) {
            found.extend(run.first().map(|(edge, _)| *edge));
        }
    }
    found
}

fn turns(normals: &[[f64; 3]]) -> bool {
    // Two faces back to back are where solids of a model touch: inside it.
    let mut outer: Vec<[f64; 3]> = Vec::new();
    for n in normals {
        match outer.iter().position(|m| dot(*m, *n) < -0.999_999) {
            Some(i) => {
                outer.swap_remove(i);
            }
            None => outer.push(*n),
        }
    }
    match outer.as_slice() {
        [] => false,
        [_] => true,
        [first, rest @ ..] => rest.iter().any(|n| dot(*first, *n) < CREASE),
    }
}
