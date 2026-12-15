//! Export adapters: DXF, glTF and Scene Package writers.

pub mod dxf;
pub mod gltf;
pub mod ifc;
pub mod scene;

pub use dxf::{DxfError, inches, parse_inches, write_dxf};
pub use gltf::{Face, GltfError, Solid, solids, write_glb};
pub use ifc::{IfcError, write_ifc};
pub use scene::{
    MANIFEST_FILE, Scene, SceneError, TextureFileProblem, TextureSource, material_slots, scene,
    scene_schema_json, sha256_hex, write_scene_package, write_scene_package_dir,
    write_scene_package_dir_with, write_scene_package_with,
};

#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod nonsense_tests;
