//! What the library browser lists (T-571): the materials, models and texture
//! sets of the document, and the accepted downloads that are not in it yet,
//! each with what uses it. Pure; nothing here draws.

use std::collections::{BTreeMap, BTreeSet};

use archviz_cli::acquire::LibraryEntry;
use archviz_cli::thumbs::{ThumbnailRequest, material_request, model_request};
use archviz_core::{
    Asset, AssetKind, ContentHash, DeclaredDimensions, Document, Fidelity, LicenseClass, Material,
    PropertyValue, TileSize, Uuid, material_category,
};

use crate::scene::Entity;

/// The tab an item is listed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Materials,
    Models,
    Textures,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Material(Uuid),
    /// An element type with a model.
    Model(Uuid),
    /// A texture-set asset.
    Texture(Uuid),
    /// An accepted download the document does not hold, by its hash.
    Download(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Packaging {
    Yes,
    No,
    Unknown,
}

impl Packaging {
    fn of(asset: Option<&Asset>) -> Packaging {
        match asset.map(|a| a.may_package) {
            // A material with no asset is a Proxy and always packages (10.4).
            None | Some(Some(true)) => Packaging::Yes,
            Some(Some(false)) => Packaging::No,
            Some(None) => Packaging::Unknown,
        }
    }

    pub(crate) fn words(self) -> &'static str {
        match self {
            Packaging::Yes => "yes",
            Packaging::No => "no: exports as Proxy",
            Packaging::Unknown => "unknown: exports as Proxy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Size {
    /// A material's or texture set's tile.
    Tile(TileSize),
    /// A model's declared dimensions, and where they are from.
    Declared(DeclaredDimensions),
}

impl Size {
    /// The measure the size sort orders by: the tile's area or the model's
    /// bounding volume.
    pub(super) fn measure(&self) -> i128 {
        match self {
            Size::Tile(t) => i128::from(t.width.nanometers()) * i128::from(t.height.nanometers()),
            Size::Declared(d) => (i128::from(d.width.nanometers())
                * i128::from(d.depth.nanometers()))
            .saturating_mul(i128::from(d.height.nanometers())),
        }
    }
}

/// Something in the model that uses an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct User {
    pub(crate) label: String,
    pub(crate) entity: Option<Entity>,
}

/// One row or cell of the browser.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) key: Key,
    pub(crate) section: Section,
    pub(crate) name: String,
    pub(crate) fidelity: Fidelity,
    /// None for a material with no asset.
    pub(crate) class: Option<LicenseClass>,
    pub(crate) license: Option<String>,
    pub(crate) packaging: Packaging,
    pub(crate) size: Option<Size>,
    /// Where a model's declared size came from, as the user wrote it.
    pub(crate) size_source: Option<String>,
    pub(crate) source_url: Option<String>,
    pub(crate) provenance: Vec<String>,
    pub(crate) category: Option<String>,
    pub(crate) users: Vec<User>,
    /// What DeleteEntity removes; None when the item is used, or is not in
    /// the document.
    pub(crate) remove: Option<BTreeSet<Uuid>>,
    /// The sequence of the last commit that named it, 0 for none.
    pub(crate) recent: u64,
    /// The thumbnail to draw; its size is set by the view.
    pub(crate) thumb: ThumbnailRequest,
    pub(crate) note: Option<&'static str>,
}

impl Item {
    pub(crate) fn used(&self) -> bool {
        !self.users.is_empty()
    }
}

/// For each material, element type and model asset id, what uses it.
pub(crate) struct Users<'a> {
    doc: &'a Document,
    by_id: BTreeMap<Uuid, BTreeSet<(String, Option<u8>, Uuid)>>,
}

fn entity_of(kind: u8, id: Uuid) -> Entity {
    match kind {
        0 => Entity::Wall(id),
        1 => Entity::Space(id),
        2 => Entity::Roof(id),
        3 => Entity::Occurrence(id),
        4 => Entity::Slab(id),
        5 => Entity::Ceiling(id),
        6 => Entity::Opening(id),
        _ => Entity::Feature(id),
    }
}

impl<'a> Users<'a> {
    /// The words for `id` and its kind, if it is something of the model.
    fn name(doc: &Document, id: Uuid) -> (String, Option<u8>) {
        let storey = |s: &Uuid| doc.storeys.get(s).map_or("?", |s| s.name.as_str());
        if let Some(w) = doc.walls.get(&id) {
            return (w.label.to_string(), Some(0));
        }
        if let Some(s) = doc.spaces.get(&id) {
            return (format!("space {:?}", s.name), Some(1));
        }
        if let Some(r) = doc.roofs.get(&id) {
            return (format!("roof on storey {:?}", storey(&r.storey)), Some(2));
        }
        if let Some(o) = doc.occurrences.get(&id) {
            let kind = doc.element_types.get(&o.element_type);
            let name = kind.map_or("item", |t| t.name.as_str());
            return (format!("{name} ({})", o.label), Some(3));
        }
        if let Some(s) = doc.slabs.get(&id) {
            return (format!("slab on storey {:?}", storey(&s.storey)), Some(4));
        }
        if let Some(c) = doc.ceilings.get(&id) {
            return (
                format!("ceiling on storey {:?}", storey(&c.storey)),
                Some(5),
            );
        }
        if doc.openings.contains_key(&id) {
            return ("an opening".to_string(), Some(6));
        }
        if let Some(f) = doc.features.get(&id) {
            return (format!("operator {}", f.operator), Some(7));
        }
        ("something else".to_string(), None)
    }

    fn add(&mut self, used: Uuid, user: Uuid) {
        let (label, kind) = Self::name(self.doc, user);
        self.by_id
            .entry(used)
            .or_default()
            .insert((label, kind, user));
    }

    pub(crate) fn of(doc: &'a Document) -> Users<'a> {
        let mut users = Users {
            doc,
            by_id: BTreeMap::new(),
        };
        for (id, w) in &doc.walls {
            if let Some(set) = doc.layer_sets.get(&w.layer_set) {
                for layer in &set.layers {
                    users.add(layer.material, *id);
                }
            }
        }
        for (id, s) in &doc.spaces {
            let f = &s.finishes;
            for m in [f.floor, f.walls, f.ceiling].into_iter().flatten() {
                users.add(m, *id);
            }
        }
        for (id, r) in &doc.roofs {
            for m in r.material_slots.values() {
                users.add(*m, *id);
            }
        }
        let slabs = doc.slabs.iter().map(|(id, s)| (id, s.material));
        let ceilings = doc.ceilings.iter().map(|(id, c)| (id, c.material));
        for (id, m) in slabs.chain(ceilings) {
            if let Some(m) = m {
                users.add(m, *id);
            }
        }
        for c in doc.coverings.values() {
            if let Some(m) = c.material {
                users.add(m, c.feature);
            }
        }
        for (id, f) in &doc.features {
            for value in f.parameters.values() {
                if let PropertyValue::String(text) = value
                    && let Some(named) = named_entity(doc, text)
                {
                    users.add(named, *id);
                }
            }
        }
        for slot in doc.variant_slots.values() {
            for option in &slot.options {
                users.add(*option, slot.owner);
            }
        }
        for (id, o) in &doc.occurrences {
            users.add(o.element_type, *id);
        }
        users
    }

    /// What uses any of `ids`, sorted by its words.
    pub(crate) fn list(&self, ids: &[Uuid]) -> Vec<User> {
        let all: BTreeSet<_> = ids
            .iter()
            .filter_map(|id| self.by_id.get(id))
            .flatten()
            .cloned()
            .collect();
        all.into_iter()
            .map(|(label, kind, id)| User {
                label,
                entity: kind.map(|k| entity_of(k, id)),
            })
            .collect()
    }
}

/// The material or element type a parameter's text names.
fn named_entity(doc: &Document, text: &str) -> Option<Uuid> {
    doc.materials
        .keys()
        .chain(doc.element_types.keys())
        .find(|id| id.to_string() == text)
        .copied()
}

/// The layer sets no wall has that hold one of `materials`; core would
/// refuse to delete the material without them.
fn unused_layer_sets(doc: &Document, materials: &BTreeSet<Uuid>) -> Vec<Uuid> {
    doc.layer_sets
        .iter()
        .filter(|(id, set)| {
            set.layers.iter().any(|l| materials.contains(&l.material))
                && doc.walls.values().all(|w| w.layer_set != **id)
        })
        .map(|(id, _)| *id)
        .collect()
}

fn hex(hash: &ContentHash) -> &str {
    hash.as_str().trim_start_matches("sha256:")
}

/// The last commit that named any of `names`.
fn recent_of(recent: &BTreeMap<String, u64>, names: &[String]) -> u64 {
    names
        .iter()
        .filter_map(|n| recent.get(n))
        .copied()
        .max()
        .unwrap_or(0)
}

fn provenance(asset: &Asset) -> Vec<String> {
    let p = &asset.provenance;
    let mut lines: Vec<String> = p
        .source_urls
        .iter()
        .map(|u| format!("Downloaded from {u}"))
        .collect();
    if let Some(g) = &p.generator {
        lines.push(format!("Generated by {g}"));
    }
    lines.extend(asset.converter_log.iter().cloned());
    lines
}

/// What is common to an item with an asset.
pub(crate) fn with_asset(item: &mut Item, asset: &Asset) {
    item.class = Some(asset.license_class);
    item.license = Some(asset.license.clone());
    item.packaging = Packaging::of(Some(asset));
    item.source_url = asset
        .source_url
        .clone()
        .or_else(|| asset.provenance.source_urls.first().cloned());
    item.provenance = provenance(asset);
}

pub(crate) fn blank(key: Key, section: Section, name: &str, thumb: ThumbnailRequest) -> Item {
    Item {
        key,
        section,
        name: name.to_string(),
        fidelity: thumb.fidelity,
        class: None,
        license: None,
        packaging: Packaging::Yes,
        size: None,
        size_source: None,
        source_url: None,
        provenance: Vec::new(),
        category: None,
        users: Vec::new(),
        remove: None,
        recent: 0,
        thumb,
        note: None,
    }
}

/// Every item of the document and of the accepted downloads, `recent` being
/// the last commit that named each id or hash.
pub(crate) fn items(
    doc: &Document,
    library: &[(String, LibraryEntry)],
    recent: &BTreeMap<String, u64>,
) -> Vec<Item> {
    let users = Users::of(doc);
    let mut out = Vec::new();
    let sharers = |asset: Uuid| -> Vec<(&Uuid, &Material)> {
        doc.materials
            .iter()
            .filter(|(_, m)| m.asset == Some(asset))
            .collect()
    };
    let asset_names = |id: Option<Uuid>| -> Vec<String> {
        id.and_then(|id| doc.assets.get(&id))
            .map(|a| a.content_hash.as_str().to_string())
            .into_iter()
            .chain(id.map(|id| id.to_string()))
            .collect()
    };

    for (id, m) in &doc.materials {
        let asset = m.asset.and_then(|a| doc.assets.get(&a));
        let thumb = material_request(m, asset, 0);
        let mut item = blank(Key::Material(*id), Section::Materials, &m.name, thumb);
        if let Some(a) = asset {
            with_asset(&mut item, a);
        }
        item.size = m.tile_size.map(Size::Tile);
        item.category = material_category(m).map(String::from);
        item.users = users.list(&[*id]);
        let mut names = asset_names(m.asset);
        names.push(id.to_string());
        item.recent = recent_of(recent, &names);
        if !item.used() {
            let mut remove = BTreeSet::from([*id]);
            remove.extend(unused_layer_sets(doc, &remove));
            if let Some(a) = m.asset
                && sharers(a).len() == 1
                && doc.element_types.values().all(|t| t.model != Some(a))
            {
                remove.insert(a);
            }
            item.remove = Some(remove);
        }
        out.push(item);
    }

    for (id, a) in &doc.assets {
        if a.kind != AssetKind::TextureSet {
            continue;
        }
        let materials = sharers(*id);
        let ids: Vec<Uuid> = materials.iter().map(|(m, _)| **m).collect();
        let first = materials.first().map(|(_, m)| *m);
        let name = first.map_or_else(
            || format!("Texture set {}", &hex(&a.content_hash)[..8]),
            |m| m.name.clone(),
        );
        // Shown from its maps, whatever a material has downgraded to.
        let shown = Material {
            name: String::new(),
            asset: Some(*id),
            tile_size: first.and_then(|m| m.tile_size),
            fidelity: a.fidelity,
            proxy: first.map(|m| m.proxy).unwrap_or_default(),
            transparency: None,
            properties: Default::default(),
        };
        let thumb = material_request(&shown, Some(a), 0);
        let mut item = blank(Key::Texture(*id), Section::Textures, &name, thumb);
        with_asset(&mut item, a);
        item.size = shown.tile_size.map(Size::Tile);
        item.category = first.and_then(material_category).map(String::from);
        item.users = users.list(&ids);
        let mut names = asset_names(Some(*id));
        names.extend(ids.iter().map(Uuid::to_string));
        item.recent = recent_of(recent, &names);
        if !item.used() {
            let mut remove: BTreeSet<Uuid> = ids.iter().copied().collect();
            remove.extend(unused_layer_sets(doc, &remove));
            remove.insert(*id);
            item.remove = Some(remove);
        }
        out.push(item);
    }

    let mut modelled = BTreeSet::new();
    for (id, t) in &doc.element_types {
        let Some((asset_id, a)) = t.model.and_then(|m| Some((m, doc.assets.get(&m)?))) else {
            continue;
        };
        modelled.insert(a.content_hash.as_str());
        let mut thumb = model_request(a, 0);
        thumb.fidelity = t.fidelity;
        let mut item = blank(Key::Model(*id), Section::Models, &t.name, thumb);
        with_asset(&mut item, a);
        item.size = Some(Size::Declared(t.declared_dimensions.clone()));
        item.size_source = Some(t.source.clone()).filter(|s| !s.is_empty());
        item.users = users.list(&[*id, asset_id]);
        let mut names = asset_names(Some(asset_id));
        names.push(id.to_string());
        item.recent = recent_of(recent, &names);
        if !item.used() {
            let mut remove = BTreeSet::from([*id]);
            let shared = doc
                .element_types
                .iter()
                .any(|(o, x)| o != id && x.model == Some(asset_id));
            if !shared && sharers(asset_id).is_empty() {
                remove.insert(asset_id);
            }
            item.remove = Some(remove);
        }
        out.push(item);
    }

    for (hash, e) in library {
        if e.asset.kind != AssetKind::Model
            || modelled.contains(e.asset.content_hash.as_str())
            || converted(doc, hash)
        {
            continue;
        }
        let mut item = download_item(hash, e);
        item.note = Some(
            "An accepted download, kept as STEP, with no preview until it is in the project. \
             Place converts it and proposes adding it.",
        );
        out.push(item);
    }
    out
}

/// The line of a model's converter log that names the download it was made
/// from (T-588): the stored model has another hash than the STEP file.
pub(crate) fn made_from(hash: &str) -> String {
    format!("converted from the accepted download {hash}")
}

/// Whether the project already has the model of download `hash`.
pub(crate) fn converted(doc: &Document, hash: &str) -> bool {
    let line = made_from(hash);
    doc.assets.values().any(|a| a.converter_log.contains(&line))
}

/// An accepted model download, without a note.
pub(crate) fn download_item(hash: &str, e: &LibraryEntry) -> Item {
    let thumb = model_request(&e.asset, 0);
    let key = Key::Download(hash.to_string());
    let mut item = blank(key, Section::Models, &e.name, thumb);
    with_asset(&mut item, &e.asset);
    let [width, depth, height] = e.declared;
    item.size = Some(Size::Declared(DeclaredDimensions {
        width,
        depth,
        height,
        authority: archviz_core::Authority::ManufacturerSpec,
    }));
    item
}
