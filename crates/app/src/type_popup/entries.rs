//! The element types as the popup lists them: the project's, and the
//! catalog's light fixtures it has no type for.

use std::collections::BTreeMap;
use std::sync::Arc;

use archviz_cli::acquire::LibraryEntry;
use archviz_cli::thumbs::{Subject, ThumbnailRequest, model_request};
use archviz_core::{Document, ElementType, Fixture, Uuid};
use archviz_export::type_model_glb;

use super::catalog;
use crate::browser::items::{self, Item, Key, Section, Size, Users};
use crate::material_popup::Entry;

/// The category chips of the types.
const FIXTURES: &str = "Light fixtures";
const EQUIPMENT: &str = "Equipment";

/// The library model of the type, else the shape its size and parameters
/// make.
fn thumbnail(doc: &Document, t: &ElementType) -> ThumbnailRequest {
    match t.model.and_then(|m| doc.assets.get(&m)) {
        Some(asset) => ThumbnailRequest {
            fidelity: t.fidelity,
            ..model_request(asset, 0)
        },
        None => ThumbnailRequest {
            subject: Subject::Shape(Arc::from(type_model_glb(t).unwrap_or_default())),
            fidelity: t.fidelity,
            license: None,
            size: 0,
        },
    }
}

fn item(doc: &Document, id: Uuid, t: &ElementType) -> Item {
    let thumb = thumbnail(doc, t);
    let mut item = items::blank(Key::Model(id), Section::Models, &t.name, thumb);
    match t.model.and_then(|m| doc.assets.get(&m)) {
        Some(asset) => items::with_asset(&mut item, asset),
        None => item.license = Some(t.license.clone()),
    }
    item.size = Some(Size::Declared(t.declared_dimensions.clone()));
    let lit = Fixture::from_element_type(t).is_some();
    item.category = Some(if lit { FIXTURES } else { EQUIPMENT }.to_string());
    item
}

/// An accepted download the project has no type for (T-588), under the id
/// the popup hands back.
pub(crate) fn download(
    doc: &Document,
    id: Uuid,
    hash: &str,
    e: &LibraryEntry,
    refused: Option<String>,
) -> Entry {
    let mut item = items::download_item(hash, e);
    item.category = Some(EQUIPMENT.to_string());
    item.users = Users::of(doc).list(&[id]);
    Entry { id, item, refused }
}

/// The light fixtures alone, the project's and the catalog's (DEC-110).
pub(crate) fn light_fixtures(doc: &Document, recent: &BTreeMap<String, u64>) -> Vec<Entry> {
    let mut list = types(doc, recent, true, &|_, _| None);
    list.retain(|e| e.item.category.as_deref() == Some(FIXTURES));
    list
}

/// Every type of the project, by name; `fixtures` adds the catalog's. `recent` is the last
/// commit that named each id. `refused` says why a type cannot be picked.
pub(crate) fn types(
    doc: &Document,
    recent: &BTreeMap<String, u64>,
    fixtures: bool,
    refused: &dyn Fn(Uuid, &ElementType) -> Option<String>,
) -> Vec<Entry> {
    let users = Users::of(doc);
    let unmade = if fixtures {
        catalog::unmade(doc)
    } else {
        Vec::new()
    };
    // The project's types by name, then the catalog's in its own order.
    let mut own: Vec<(Uuid, &ElementType)> =
        doc.element_types.iter().map(|(id, t)| (*id, t)).collect();
    own.sort_by(|a, b| (&a.1.name, a.0).cmp(&(&b.1.name, b.0)));
    own.into_iter()
        .chain(unmade.iter().map(|(id, t)| (*id, t)))
        .map(|(id, t)| {
            let mut item = item(doc, id, t);
            item.users = users.list(&[id]);
            item.recent = recent.get(&id.to_string()).copied().unwrap_or(0);
            Entry {
                id,
                item,
                refused: refused(id, t),
            }
        })
        .collect()
}
