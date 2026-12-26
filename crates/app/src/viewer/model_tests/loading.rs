//! T-674: model files are read behind the view, which opens at once with a
//! box for each model still being read.

use super::*;
use crate::model3d::meshes::LOADING;

/// A project of one imported wedge, and the wedge's occurrence.
fn wedge_project(tag: &str) -> (Document, PathBuf, Uuid) {
    let (mut doc, library) = folder(tag);
    let hash = keep(&library, &glb(&wedge(), [500_000; 3], None), "glb");
    let t = add_import(&mut doc, 1, hash, [40 * IN, 20 * IN, 40 * IN]);
    let id = place(&mut doc, 1, t);
    (doc, library, id)
}

#[test]
fn the_view_opens_before_the_models_are_read() {
    let (doc, library, id) = wedge_project("viewer-loading");
    let mut v = Viewer::new();
    v.set_library(&library);
    v.refresh(1, || doc.clone());
    let first = item(&v, id);
    assert_eq!((first.triangles.len(), first.note), (12, Some(LOADING)));
    assert_eq!(v.loading_text().as_deref(), Some("Loading models: 0 of 1"));
    v.settle(1, &doc);
    let drawn = item(&v, id);
    assert_eq!((drawn.triangles.len(), drawn.note), (8, None));
    assert_eq!(v.loading_text(), None);
    // What has been read is drawn at once after a change.
    v.refresh(2, || doc);
    assert_eq!(item(&v, id).note, None);
    assert_eq!(v.loading_text(), None);
}

#[test]
fn a_model_file_that_cannot_be_read_is_boxed_once_loading_ends() {
    let (mut doc, library) = folder("viewer-loading-gone");
    let gone = ContentHash::parse(&format!("sha256:{}", "0".repeat(64))).expect("a hash");
    let t = add_import(&mut doc, 1, gone, [IN, IN, IN]);
    let id = place(&mut doc, 1, t);
    let mut v = Viewer::new();
    v.set_library(&library);
    v.refresh(1, || doc.clone());
    v.settle(1, &doc);
    assert_eq!(item(&v, id).note, Some(NO_FILE));
    assert_eq!(v.loading_text(), None);
}

#[test]
fn another_project_drops_what_is_being_read() {
    let (doc, library, _) = wedge_project("viewer-loading-left");
    let mut v = Viewer::new();
    v.set_library(&library);
    v.refresh(1, || doc);
    v.set_library(&library.join("elsewhere"));
    assert_eq!(v.loading_text(), None);
}
