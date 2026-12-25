//! The model files of the Scene Package (spec 11.3, 12.3; Q-146).
//!
//! An occurrence is drawn from a stored model file when its type has a model
//! that may be packaged, when its type is a template or a light fixture
//! (T-560), or when a model variant
//! slot covers it (then a type with neither draws a plain box file). Such a
//! file has its origin at the center of the footprint on the floor, and the
//! element is placed by translation and rotation. Every other occurrence
//! keeps its own GLB. Files are named by content hash, so types and
//! occurrences with the same model share one.

use std::collections::BTreeMap;

use archviz_core::{
    ContentHash, Document, ElementType, Fixture, Length, OpeningModel, OpeningMotion, OpeningParts,
    PackageForm, Template, TemplateError, Uuid, VariantKind, footprint, format_length,
    height_range, model_offset, package_form, quarter_turns, template_model,
};

use super::checked::{self, Checked, ModelFacts, PackageFiles};
use super::element::point3;
use super::{
    SceneDoor, SceneDoorLeaf, SceneDoorMotion, SceneError, TextureSource, sha256_hex, texture_file,
};
use crate::gltf::{GltfError, PlacedOpening};
use crate::model_glb::{read_model_glb, shift_model_glb, write_model_glb, write_named_model_glb};

/// Why a model file cannot go into the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelFileProblem {
    /// The project library has no file for the asset's hash.
    Missing,
    /// The file's bytes do not hash to the name the document records.
    HashMismatch,
    /// The file is not a stored model.
    NotAModel,
    /// The file's size on an axis differs from the type's declared size by
    /// more than the tolerance (10.2).
    Size {
        axis: &'static str,
        declared: Length,
        file: Length,
    },
    /// The type's parameters do not make a mesh.
    Template(TemplateError),
}

impl std::fmt::Display for ModelFileProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModelFileProblem::Missing => f.write_str("is not in the project library"),
            ModelFileProblem::HashMismatch => f.write_str("does not hash to its name"),
            ModelFileProblem::NotAModel => f.write_str("is not a stored model"),
            ModelFileProblem::Size {
                axis,
                declared,
                file,
            } => write!(
                f,
                "has a {axis} of {} where the type declares {}, beyond {}%",
                format_length(*file),
                format_length(*declared),
                archviz_core::TOLERANCE_PERCENT
            ),
            ModelFileProblem::Template(e) => write!(f, "cannot be built: {e}"),
        }
    }
}

/// How an element drawn from a model file is placed.
pub(super) struct Placed {
    /// None for a door that is all leaf.
    pub path: Option<String>,
    /// Only for a door that opens (T-626).
    pub door: Option<SceneDoor>,
    pub translation: [Length; 3],
    /// Quarter turns counterclockwise.
    pub rotation: u8,
}

/// The model and texture files gathered while the scene is built.
pub(super) struct Models<'a> {
    doc: &'a Document,
    source: TextureSource<'a>,
    /// Package files, by path.
    pub files: PackageFiles,
    pub checked: &'a mut Checked,
    /// The file of each element type already looked at.
    drawn: BTreeMap<Uuid, Option<String>>,
}

fn fail(t: &ElementType, problem: ModelFileProblem) -> SceneError {
    SceneError::ModelFile {
        element_type: t.name.clone(),
        file: None,
        problem,
    }
}

/// `e` with the library file it is about.
fn named_file(e: SceneError, hash: &ContentHash) -> SceneError {
    match e {
        SceneError::ModelFile {
            element_type,
            file: None,
            problem,
        } => SceneError::ModelFile {
            element_type,
            file: Some(hash.clone()),
            problem,
        },
        other => other,
    }
}

/// The file's size against the declared one: a model may be smaller than its
/// box (DEC-396), and no more than the tolerance larger.
fn check_size(t: &ElementType, extents: [f64; 3]) -> Result<(), SceneError> {
    let d = &t.declared_dimensions;
    for ((axis, declared), meters) in [("width", d.width), ("depth", d.depth), ("height", d.height)]
        .into_iter()
        .zip(extents)
    {
        let file = (meters * 1e9).round();
        let want = declared.nanometers() as f64;
        let allowed = want * f64::from(archviz_core::TOLERANCE_PERCENT) / 100.0;
        if file - want > allowed {
            return Err(fail(
                t,
                ModelFileProblem::Size {
                    axis,
                    declared,
                    file: Length::from_nanometers(file as i64),
                },
            ));
        }
    }
    Ok(())
}

impl<'a> Models<'a> {
    pub(super) fn new(
        doc: &'a Document,
        source: TextureSource<'a>,
        checked: &'a mut Checked,
    ) -> Self {
        Models {
            doc,
            source,
            files: PackageFiles::new(),
            checked,
            drawn: BTreeMap::new(),
        }
    }

    /// Adds a built model, named by its hash.
    fn add(&mut self, bytes: Vec<u8>) -> String {
        let path = format!("assets/{}.glb", sha256_hex(&bytes));
        self.files.insert(path.clone(), Some(bytes));
        path
    }

    /// Where a styled door or window is drawn from its procedural model:
    /// openings with the same parameters name one file.
    pub(super) fn opening(&mut self, placed: &PlacedOpening) -> Result<Placed, SceneError> {
        let (path, door) = match &placed.parts {
            None => (Some(self.styled(&placed.model)?), None),
            Some(parts) => {
                let fixed = &parts.fixed;
                let path = (!fixed.slots.is_empty())
                    .then(|| self.styled(fixed))
                    .transpose()?;
                (path, Some(self.door(parts)?))
            }
        };
        Ok(Placed {
            path,
            door,
            translation: point3(placed.at)?,
            rotation: placed.turns,
        })
    }

    fn styled(&mut self, model: &OpeningModel) -> Result<String, SceneError> {
        let bytes = write_named_model_glb(&model.stored(), &model.slot_names())?;
        Ok(self.add(bytes))
    }

    fn door(&mut self, parts: &OpeningParts) -> Result<SceneDoor, SceneError> {
        let motion = match parts.motion {
            OpeningMotion::Swing { pivot, degrees } => SceneDoorMotion::Swing { pivot, degrees },
            OpeningMotion::Slide { by } => SceneDoorMotion::Slide { by },
            OpeningMotion::Overhead {
                toward,
                top,
                radius,
            } => SceneDoorMotion::Overhead {
                toward,
                top,
                radius,
            },
        };
        let leaves = parts
            .leaves
            .iter()
            .map(|leaf| {
                Ok(SceneDoorLeaf {
                    mesh: self.styled(&leaf.model)?,
                    min: leaf.min,
                    max: leaf.max,
                })
            })
            .collect::<Result<_, SceneError>>()?;
        Ok(SceneDoor { motion, leaves })
    }

    fn template(&mut self, t: &ElementType, template: &Template) -> Result<String, SceneError> {
        let mesh = template
            .mesh()
            .map_err(|e| fail(t, ModelFileProblem::Template(e)))?;
        Ok(self.add(write_model_glb(&template_model(&mesh))?))
    }

    fn fixture(&mut self, t: &ElementType, fixture: &Fixture) -> Result<String, SceneError> {
        let model = fixture
            .model()
            .map_err(|e| fail(t, ModelFileProblem::Template(e)))?;
        let bytes = write_named_model_glb(&model.stored(), &model.slot_names())?;
        Ok(self.add(bytes))
    }

    /// What the library's file for `hash` holds. It is read and checked
    /// once; its bytes come back only then.
    fn facts(
        &mut self,
        t: &ElementType,
        hash: &ContentHash,
    ) -> Result<(ModelFacts, Option<Vec<u8>>), SceneError> {
        if let Some(facts) = self.checked.models.get(hash.as_str()) {
            return Ok((facts.clone(), None));
        }
        let bytes = (self.source)(hash).ok_or_else(|| fail(t, ModelFileProblem::Missing))?;
        let hex = sha256_hex(&bytes);
        if hash.as_str().strip_prefix("sha256:") != Some(hex.as_str()) {
            return Err(fail(t, ModelFileProblem::HashMismatch));
        }
        let file = read_model_glb(&bytes).ok_or_else(|| fail(t, ModelFileProblem::NotAModel))?;
        let facts = ModelFacts {
            extents: file.extents,
            textures: file.textures,
        };
        let key = hash.as_str().to_string();
        self.checked.models.insert(key, facts.clone());
        Ok((facts, Some(bytes)))
    }

    /// The library model of `t`, checked, with its textures.
    fn library(&mut self, t: &ElementType, hash: &ContentHash) -> Result<String, SceneError> {
        let (file, bytes) = self.facts(t, hash)?;
        check_size(t, file.extents)?;
        for texture in &file.textures {
            let texture = ContentHash::parse(&format!("sha256:{texture}"))
                .ok_or_else(|| fail(t, ModelFileProblem::NotAModel))?;
            let (path, png) = texture_file(&t.name, &texture, self.source, self.checked)?;
            checked::add(&mut self.files, path, png);
        }
        let hex = hash.as_str().strip_prefix("sha256:");
        let path = format!("assets/{}.glb", hex.unwrap_or(hash.as_str()));
        checked::add(&mut self.files, path.clone(), bytes);
        Ok(path)
    }

    /// The file a type draws of its own: its packaged model or its template.
    fn file_of(&mut self, id: Uuid) -> Result<Option<String>, SceneError> {
        if let Some(found) = self.drawn.get(&id) {
            return Ok(found.clone());
        }
        let doc = self.doc;
        let path = match doc.element_types.get(&id) {
            None => None,
            Some(t) => match t.model.and_then(|m| doc.assets.get(&m)) {
                Some(a) if package_form(Some(a)) == PackageForm::Model => Some(
                    self.library(t, &a.content_hash)
                        .map_err(|e| named_file(e, &a.content_hash))?,
                ),
                _ => match (
                    Template::from_element_type(t),
                    Fixture::from_element_type(t),
                ) {
                    (Some(template), _) => Some(self.template(t, &template)?),
                    (None, Some(fixture)) => Some(self.fixture(t, &fixture)?),
                    (None, None) => None,
                },
            },
        };
        self.drawn.insert(id, path.clone());
        Ok(path)
    }

    /// The file a type draws in a model variant slot: a plain box when it has
    /// no file of its own.
    fn file_or_box(&mut self, id: Uuid) -> Result<Option<String>, SceneError> {
        if let Some(path) = self.file_of(id)? {
            return Ok(Some(path));
        }
        let doc = self.doc;
        let Some(t) = doc.element_types.get(&id) else {
            return Ok(None);
        };
        let d = &t.declared_dimensions;
        let plain = Template::MachineBox {
            width: d.width,
            depth: d.depth,
            height: d.height,
            label: "box".to_string(),
        };
        self.template(t, &plain).map(Some)
    }

    /// `path`, the file of type `drawn`, as occurrence `item` draws it: a
    /// library model that is not the size of its box is moved to the wall or
    /// the ceiling of the item (DEC-396). The model keeps its size.
    fn seated(&mut self, item: Uuid, drawn: Uuid, path: String) -> Result<String, SceneError> {
        let doc = self.doc;
        let Some(o) = doc.occurrences.get(&item) else {
            return Ok(path);
        };
        let (Some(item_type), Some(t)) = (
            doc.element_types.get(&o.element_type),
            doc.element_types.get(&drawn),
        ) else {
            return Ok(path);
        };
        let Some(asset) = t.model.and_then(|m| doc.assets.get(&m)) else {
            return Ok(path);
        };
        let Some(facts) = self.checked.models.get(asset.content_hash.as_str()) else {
            return Ok(path);
        };
        if package_form(Some(asset)) != PackageForm::Model {
            return Ok(path);
        }
        let size = facts
            .extents
            .map(|m| Length::from_nanometers((m * 1e9).round() as i64));
        let by = model_offset(
            &o.placement,
            &item_type.declared_dimensions,
            &t.declared_dimensions,
            size,
        );
        if by.iter().all(|l| l.nanometers() == 0) {
            return Ok(path);
        }
        let hash = asset.content_hash.clone();
        let bytes = (self.source)(&hash)
            .ok_or_else(|| named_file(fail(t, ModelFileProblem::Missing), &hash))?;
        let moved = shift_model_glb(&bytes, by)
            .ok_or_else(|| named_file(fail(t, ModelFileProblem::NotAModel), &hash))?;
        Ok(self.add(moved))
    }

    /// Where occurrence `id` is drawn from a file; None when it keeps its own
    /// GLB.
    pub(super) fn occurrence(&mut self, id: Uuid) -> Result<Option<Placed>, SceneError> {
        let doc = self.doc;
        let Some(o) = doc.occurrences.get(&id) else {
            return Ok(None);
        };
        let slotted = doc
            .variant_slots
            .values()
            .any(|s| s.kind == VariantKind::Model && (s.owner == id || s.owner == o.element_type));
        let path = if slotted {
            self.file_or_box(o.element_type)?
        } else {
            self.file_of(o.element_type)?
        };
        let Some(path) = path else {
            return Ok(None);
        };
        let path = self.seated(id, o.element_type, path)?;
        // The footprint's center is the stored one.
        footprint(doc, id).map_err(GltfError::Geometry)?;
        let (z0, _) = height_range(doc, id).map_err(GltfError::Geometry)?;
        Ok(Some(Placed {
            path: Some(path),
            door: None,
            translation: [o.center.x, o.center.y, z0],
            rotation: quarter_turns(doc, id).map_err(GltfError::Geometry)?,
        }))
    }

    /// The file of each option of a model variant slot; empty for other slots.
    pub(super) fn options(
        &mut self,
        kind: VariantKind,
        owner: Uuid,
        options: &[Uuid],
    ) -> Result<BTreeMap<Uuid, String>, SceneError> {
        let mut out = BTreeMap::new();
        if kind == VariantKind::Model {
            // A type's slot is seated as its first item is.
            let doc = self.doc;
            let item = doc
                .occurrences
                .contains_key(&owner)
                .then_some(owner)
                .or_else(|| {
                    let mut all = doc.occurrences.iter();
                    all.find(|(_, o)| o.element_type == owner)
                        .map(|(id, _)| *id)
                });
            for &option in options {
                if let Some(mut path) = self.file_or_box(option)? {
                    if let Some(item) = item {
                        path = self.seated(item, option, path)?;
                    }
                    out.insert(option, path);
                }
            }
        }
        Ok(out)
    }
}
