//! What "Add a variant" lists (T-588; spec 12.3): every type that could be
//! one, placed before or not. The catalog's fixtures are offered for an item
//! with a light, and the accepted downloads for any item that is not a light
//! fixture. A download's model is converted first; then its type and the
//! slot are proposed together.

use std::collections::BTreeMap;
use std::sync::mpsc::channel;

use archviz_cli::acquire::LibraryEntry;
use archviz_cli::models::{ModelGiven, PreparedModel, prepare_model};
use archviz_converters::ModelConfig;
use archviz_core::{
    Action, AssetKind, Authority, Command, DeclaredDimensions, Document, ElementType, Fixture,
    Occurrence, SetVariantSlot, Uuid, VariantKind, variant_refusal,
};
use eframe::egui;

use super::entries;
use crate::App;
use crate::browser::items;
use crate::material_popup::Entry;
use crate::model_import_ui::Job;

/// A download chosen as a variant of `item`.
#[derive(Debug, Clone)]
pub(crate) struct Variant {
    item: Uuid,
    hash: String,
    download: LibraryEntry,
}

impl Variant {
    fn what(&self, doc: &Document) -> String {
        let label = doc.occurrences.get(&self.item).map(|o| o.label.to_string());
        let label = label.unwrap_or_else(|| "a removed item".to_string());
        format!("Add {} as a variant of {label}", self.download.name)
    }
}

/// The id a download goes by in the popup until the project has its type.
fn listed_id(doc: &Document, hash: &str) -> Uuid {
    Uuid::derive(doc.project.id, "library download", hash)
}

fn declared(e: &LibraryEntry) -> DeclaredDimensions {
    let [width, depth, height] = e.declared;
    DeclaredDimensions {
        width,
        depth,
        height,
        authority: Authority::ManufacturerSpec,
    }
}

/// The accepted model downloads the project has no type for.
fn unmade<'a>(
    doc: &'a Document,
    library: &'a [(String, LibraryEntry)],
) -> impl Iterator<Item = &'a (String, LibraryEntry)> {
    library.iter().filter(|(hash, e)| {
        e.asset.kind == AssetKind::Model
            && !items::converted(doc, hash)
            && doc
                .assets
                .values()
                .all(|a| a.content_hash != e.asset.content_hash)
    })
}

/// What could be a variant of `item`, whose type is `own`; one with another
/// footprint says why it cannot be picked.
pub(crate) fn listed(
    doc: &Document,
    item: &Occurrence,
    own: &ElementType,
    library: &[(String, LibraryEntry)],
    recent: &BTreeMap<String, u64>,
) -> Vec<Entry> {
    let fixture = Fixture::from_element_type(own).is_some();
    let lit = fixture || item.light.is_some();
    let refused = |_, t: &ElementType| variant_refusal(own, t);
    let mut list = entries::types(doc, recent, lit, &refused);
    if !fixture {
        list.extend(unmade(doc, library).map(|(hash, e)| {
            let kind = ElementType {
                name: e.name.clone(),
                declared_dimensions: declared(e),
                fidelity: e.asset.fidelity,
                model: None,
                properties: Default::default(),
                source: String::new(),
                license: e.asset.license.clone(),
            };
            entries::download(
                doc,
                listed_id(doc, hash),
                hash,
                e,
                variant_refusal(own, &kind),
            )
        }));
    }
    list
}

/// The download the popup's id `id` stands for, if it stands for one.
pub(crate) fn download(
    doc: &Document,
    id: Uuid,
    library: &[(String, LibraryEntry)],
) -> Option<(String, LibraryEntry)> {
    unmade(doc, library)
        .find(|(hash, _)| listed_id(doc, hash) == id)
        .cloned()
}

impl App {
    /// Converts the download `hash` in the background, to be proposed as a
    /// variant of `item` when it is ready.
    pub(crate) fn convert_variant(
        &mut self,
        ctx: &egui::Context,
        item: Uuid,
        (hash, download): (String, LibraryEntry),
    ) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let project = session.dir().to_path_buf();
        let variant = Variant {
            item,
            hash,
            download,
        };
        let what = variant.what(&doc);
        if self.refused_by_pending(&what) {
            return;
        }
        if self.conversion_running() || self.import_open() {
            self.refuse(format!("{what}: finish or cancel the open import first."));
            return;
        }
        let file = project
            .join("library")
            .join(format!("{}.step", variant.hash));
        let asset = &variant.download.asset;
        let url = asset
            .source_url
            .as_ref()
            .or(asset.provenance.source_urls.first());
        let source = url.map_or_else(|| "an accepted download".to_string(), String::clone);
        let given = ModelGiven {
            name: variant.download.name.clone(),
            declared_dimensions: declared(&variant.download),
            source: source.clone(),
            fidelity: asset.fidelity,
            license_class: asset.license_class,
            license: asset.license.clone(),
            license_override_note: asset.license_override_note.clone(),
            may_package: asset.may_package,
            source_note: source,
        };
        let config = self
            .model_config
            .clone()
            .unwrap_or_else(ModelConfig::discover);
        let (send, done) = channel();
        let mut job = Job::new(project.clone(), done);
        job.variant = Some(variant);
        self.model_job = Some(job);
        self.message = format!("{what}: converting…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = prepare_model(&project, &file, &given, &config).map_err(|e| e.message);
            // The app may have closed; then there is no one to tell.
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }

    /// Proposes the new type and the slot that offers it, or says why not.
    pub(crate) fn propose_variant(
        &mut self,
        project: &std::path::Path,
        variant: Variant,
        result: Result<PreparedModel, String>,
    ) {
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == project) else {
            self.message = "Add a variant: dropped, its project is no longer open.".to_string();
            return;
        };
        let doc = session.document();
        let what = variant.what(&doc);
        let prepared = match result {
            Ok(p) => p,
            Err(e) => {
                let why = e.strip_prefix("nothing was imported: ").unwrap_or(&e);
                self.message = format!("{what}: {why}");
                return;
            }
        };
        let Some(item) = doc.occurrences.get(&variant.item) else {
            self.message = format!("{what}: dropped, the item is gone.");
            return;
        };
        // The stored model keeps what is known of the download.
        let mut import = prepared.command;
        let from = variant.download.asset;
        let mut log = from.converter_log;
        log.append(&mut import.asset.converter_log);
        log.push(items::made_from(&variant.hash));
        import.asset.converter_log = log;
        import.asset.source_url = from.source_url;
        import.asset.provenance = from.provenance;
        let command = |action| {
            let (id, idempotency_key) = session.ids();
            Command {
                id,
                idempotency_key,
                action,
            }
        };
        let import = command(Action::ImportModel(Box::new(import)));
        let added = Uuid::derive(import.idempotency_key, "command", "0");
        let slot = doc
            .variant_slots
            .iter()
            .find(|(_, s)| s.kind == VariantKind::Model && s.owner == variant.item);
        let mut options = slot.map_or_else(|| vec![item.element_type], |(_, s)| s.options.clone());
        options.push(added);
        let offer = command(Action::SetVariantSlot(SetVariantSlot {
            slot: slot.map(|(id, _)| *id),
            kind: VariantKind::Model,
            owner: variant.item,
            options,
            selected: Some(slot.map_or(item.element_type, |(_, s)| s.selected)),
        }));
        self.message.clear();
        self.propose(&what, vec![import, offer]);
    }
}
