//! Export adapters: DXF, glTF and Scene Package writers.

pub mod dxf;
pub mod gltf;
pub mod ifc;
pub mod model_glb;
pub mod scene;
mod type_model;

pub use dxf::{DxfError, inches, parse_inches, write_dxf};
pub use gltf::{
    Face, GltfError, Solid, covering_solids, opening_items, solids, wall_face, write_glb,
};
pub use ifc::{IfcError, write_ifc};
pub use model_glb::{
    MeshAlpha, MeshPrimitive, ModelFile, read_model_glb, read_model_mesh, write_model_glb,
};
pub use scene::{
    Checked, MANIFEST_FILE, ModelFileProblem, PackageFiles, SCENE_FILE, Scene, SceneError,
    TextureFileProblem, TextureSource, build_scene_package, manifest_text, material_slots, scene,
    scene_schema_json, sha256_hex, write_package_dir, write_scene_package, write_scene_package_dir,
    write_scene_package_dir_with, write_scene_package_with,
};
pub use type_model::type_model_glb;

#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod nonsense_tests;
