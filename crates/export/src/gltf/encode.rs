//! The GLB encoding and the public entry points.

use super::*;
use archviz_core::{OPENING_GENERATORS, OpeningGenerator};

/// World nanometers to glTF meters: (x, z, -y).
fn to_gltf(p: P3) -> Result<[f64; 3], GltfError> {
    let f = |v: i128| {
        i64::try_from(v)
            .map(|v| v as f64 / NM_PER_M)
            .map_err(|_| GltfError::Overflow)
    };
    Ok([f(p[0])?, f(p[2])?, f(-p[1])?])
}

/// Appends `bytes` as a buffer view; returns its index.
fn view(bin: &mut Vec<u8>, views: &mut Vec<Value>, bytes: &[u8], target: u32) -> usize {
    views.push(json!({
        "buffer": 0,
        "byteOffset": bin.len(),
        "byteLength": bytes.len(),
        "target": target,
    }));
    bin.extend_from_slice(bytes);
    views.len() - 1
}

/// Every element of `document` in node order (see the module docs).
/// A planar face triangulated in the plane it projects onto best; the
/// triangles index `face` and keep its winding.
fn face_triangles(face: &[P3]) -> Option<Vec<[usize; 3]>> {
    let n = newell(face);
    let k = (0..3)
        .max_by_key(|&k| (n[k].abs(), std::cmp::Reverse(k)))
        .unwrap_or(2);
    let (u, v) = ((k + 1) % 3, (k + 2) % 3);
    let flat: Vec<P2> = face.iter().map(|p| (p[u], p[v])).collect();
    triangulate(&flat)
}

/// One planar face of a [`Solid`]: its outline in world nanometers, wound
/// counterclockwise seen from outside, and the triangles that cover it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    pub points: Vec<[i128; 3]>,
    /// Indices into `points`, each with the face's winding.
    pub triangles: Vec<[usize; 3]>,
}

/// An element's mesh in exact world nanometers, as the GLB carries it:
/// for the app's 3D viewer (T-206), which measures on these vertices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Solid {
    pub id: Uuid,
    /// wall, door, window, slab, ceiling, roof or occurrence.
    pub kind: &'static str,
    pub name: String,
    pub faces: Vec<Face>,
    /// The opening model slot of each face; empty for an element with no
    /// opening model.
    pub slots: Vec<&'static str>,
}

/// Every element with a mesh, in GLB node order; datums have none.
pub fn solids(document: &Document) -> Result<Vec<Solid>, GltfError> {
    to_solids(elements(document)?)
}

/// The meshes of `elements` as exact solids; elements with no faces have
/// none.
pub(super) fn to_solids(elements: Vec<Element>) -> Result<Vec<Solid>, GltfError> {
    let mut out = Vec::new();
    for e in elements {
        if e.faces.is_empty() {
            continue;
        }
        let faces = e
            .faces
            .into_iter()
            .map(|points| {
                let triangles = face_triangles(&points).ok_or(GltfError::Triangulation(e.id))?;
                Ok(Face { points, triangles })
            })
            .collect::<Result<Vec<Face>, GltfError>>()?;
        // The faces of an opening model are its slots' in order.
        let slots = e.opening.map_or_else(Vec::new, |o| {
            o.model
                .slots
                .iter()
                .flat_map(|s| s.solids.iter().flatten().map(|_| s.name))
                .collect()
        });
        out.push(Solid {
            slots,
            id: e.id,
            kind: e.kind,
            name: e.name,
            faces,
        });
    }
    Ok(out)
}

pub(crate) fn elements(document: &Document) -> Result<Vec<Element>, GltfError> {
    elements_with(document, OPENING_GENERATORS)
}

/// [`elements`] with the generators of styled openings.
pub(crate) fn elements_with(
    document: &Document,
    generators: &[OpeningGenerator],
) -> Result<Vec<Element>, GltfError> {
    check_document_limit(document).map_err(GltfError::Limit)?;
    let mut elements = fiducials(document);
    let (walls, openings) = walls_and_openings(document, generators)?;
    elements.extend(walls);
    elements.extend(openings);
    elements.extend(slabs_and_ceilings(document)?);
    elements.extend(roofs(document)?);
    elements.extend(equipment(document)?);
    Ok(elements)
}

/// The GLB bytes for `document`. The same document gives the same bytes.
pub fn write_glb(document: &Document) -> Result<Vec<u8>, GltfError> {
    let mut proposed = proposed_items(document).map_err(GltfError::Canonical)?;
    let elements = elements(document)?;
    proposed.extend(openings::opening_notes(&elements));
    let extras = if proposed.is_empty() {
        None
    } else {
        let list = serde_json::to_value(&proposed)
            .map_err(|e| GltfError::Canonical(CanonicalError::Json(e.to_string())))?;
        Some(json!({ "proposed_items": list }))
    };
    encode(&elements.iter().collect::<Vec<_>>(), true, extras)
}

/// A GLB holding only `element`'s mesh in element-local coordinates, with
/// no node translation: the Scene Package places it (11.3, Q-57).
pub(crate) fn element_glb(element: &Element) -> Result<Vec<u8>, GltfError> {
    encode(&[element], false, None)
}

/// Encodes `elements` as one GLB; `place` sets each node's translation to
/// the element's origin, and `extras`, when given, is the root's extras.
fn encode(elements: &[&Element], place: bool, extras: Option<Value>) -> Result<Vec<u8>, GltfError> {
    let (mut bin, mut views, mut accessors, mut meshes, mut nodes) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for e in elements {
        let mut extras = e.extras.clone();
        extras.insert("id".into(), json!(e.id.to_string()));
        extras.insert("kind".into(), json!(e.kind));
        let mut node = json!({ "name": e.name, "extras": extras });
        let origin = e.origin();
        if place {
            node["translation"] = json!(to_gltf(origin)?);
        }
        if !e.faces.is_empty() {
            // One vertex per distinct position (Q-70), in order of first use.
            let mut index: std::collections::BTreeMap<P3, u32> = std::collections::BTreeMap::new();
            let mut positions = Vec::<[f32; 3]>::new();
            // A wall of a Scene Package has a primitive for each face, and
            // one for the rest of it (T-584); anything else has one.
            let sides: &[Option<WallSide>] = match e.runs {
                Some(_) if !place => &[Some(WallSide::Left), Some(WallSide::Right), None],
                _ => &[None],
            };
            let mut groups = vec![Vec::<u32>::new(); sides.len()];
            for face in &e.faces {
                let side = e.runs.and_then(|d| wall_face(d, face));
                let group = sides.iter().position(|s| *s == side).unwrap_or(0);
                let indices = &mut groups[group];
                let tris = face_triangles(face).ok_or(GltfError::Triangulation(e.id))?;
                for t in tris {
                    let mut tri = [0u32; 3];
                    for (slot, i) in tri.iter_mut().zip(t) {
                        let p = face[i];
                        *slot = match index.get(&p) {
                            Some(&i) => i,
                            None => {
                                let i = u32::try_from(positions.len())
                                    .map_err(|_| GltfError::Overflow)?;
                                let local = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
                                positions.push(to_gltf(local)?.map(|c| c as f32));
                                index.insert(p, i);
                                i
                            }
                        };
                    }
                    if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
                        indices.extend(tri);
                    }
                }
            }
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for p in &positions {
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
            let bytes3 = |v: &[[f32; 3]]| -> Vec<u8> {
                v.iter().flatten().flat_map(|c| c.to_le_bytes()).collect()
            };
            let pv = view(&mut bin, &mut views, &bytes3(&positions), 34962);
            let a = accessors.len();
            accessors.push(json!({
                "bufferView": pv, "componentType": 5126, "count": positions.len(), "type": "VEC3",
                "min": min.map(f64::from), "max": max.map(f64::from),
            }));
            let mut primitives = Vec::new();
            for (side, indices) in sides.iter().zip(groups) {
                if indices.is_empty() && sides.len() > 1 {
                    continue;
                }
                let bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let iv = view(&mut bin, &mut views, &bytes, 34963);
                let at = accessors.len();
                accessors.push(json!({
                    "bufferView": iv, "componentType": 5125, "count": indices.len(),
                    "type": "SCALAR",
                }));
                let mut primitive = json!({ "attributes": { "POSITION": a }, "indices": at });
                if let Some(side) = side {
                    primitive["extras"] = json!({ "face": side });
                }
                primitives.push(primitive);
            }
            node["mesh"] = json!(meshes.len());
            meshes.push(json!({ "name": e.name, "primitives": primitives }));
        }
        nodes.push(node);
    }
    let mut root = json!({
        "asset": { "version": "2.0", "generator": "archviz-export" },
        "scene": 0,
        "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
        "nodes": nodes,
    });
    if !meshes.is_empty() {
        root["meshes"] = json!(meshes);
        root["accessors"] = json!(accessors);
        root["bufferViews"] = json!(views);
        root["buffers"] = json!([{ "byteLength": bin.len() }]);
    }
    if let Some(extras) = extras {
        root["extras"] = extras;
    }
    let mut text = serde_json::to_vec(&root).map_err(|_| GltfError::Overflow)?;
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let chunk = |len: usize| u32::try_from(len).map_err(|_| GltfError::Overflow);
    let total = 12 + 8 + text.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&chunk(total)?.to_le_bytes());
    out.extend_from_slice(&chunk(text.len())?.to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    if !bin.is_empty() {
        out.extend_from_slice(&chunk(bin.len())?.to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
    }
    Ok(out)
}
