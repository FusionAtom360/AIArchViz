//! Models from a CC0 library (T-574; spec 10.2 to 10.4): the agent's side
//! searches and fetches through `search_assets` and `fetch_asset`; the user
//! reviews a download, and the T-516 converter turns it into the project
//! library's stored form. The command it gives still needs the user's commit.

use std::fs;
use std::path::PathBuf;

use archviz_converters::ModelConfig;
use archviz_core::{
    Authority, ContentHash, DeclaredDimensions, Fidelity, Length, LicenseClass, Uuid, format_length,
};
use serde_json::{Value, json};

use super::register::quarantine;
use super::waiting::{changed, files_of};
use super::{Plan, not_found, untrusted};
use crate::access;
use crate::fit::fit;
use crate::host::Shared;
use crate::models::{ModelGiven, PreparedModel, prepare_model};
use crate::sources::{
    Found, Media, Net, PolyHaven, Published, SourceAdapter, SourceError, query_of,
};
use crate::{CliError, bad};

const LICENSE: &str = "CC0 1.0";
const MAX_NAME_CHARS: usize = 80;
/// Models a tool's search lists, as `search_assets` lists STEP files.
const MAX_CANDIDATES: usize = 10;

/// A downloaded model waiting for the user's review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingModel {
    pub id: u32,
    pub source: String,
    pub source_label: String,
    pub credit: Option<&'static str>,
    pub slug: String,
    /// The source's name. Untrusted.
    pub name: String,
    pub source_url: String,
    /// The model file in its quarantine folder.
    pub file: String,
    pub bytes: usize,
    /// Width, depth and height as the library publishes them.
    pub published: Option<[Length; 3]>,
}

/// What the user decides about a downloaded model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelReview {
    pub name: String,
    /// The size the user states; None takes the published one.
    pub size: Option<[Length; 3]>,
}

fn size_json(size: Option<[Length; 3]>) -> Value {
    size.map_or(Value::Null, |[w, d, h]| {
        json!({
            "width": format_length(w),
            "depth": format_length(d),
            "height": format_length(h),
        })
    })
}

/// The address `search_assets` gives for a library model and `fetch_asset`
/// takes back.
fn model_url(slug: &str) -> String {
    format!("https://{}/files/{slug}", super::LIBRARY_API)
}

/// `search_assets` on the library's domain.
pub(crate) fn search_models(query: &str) -> Result<Plan, CliError> {
    let query = query_of(query)?;
    Ok(Plan::search(move |transport, approvals, web| {
        let mut net = Net::new(transport, approvals, web);
        let found = PolyHaven.search(&mut net, Media::Model, &query, 0, MAX_CANDIDATES);
        Box::new(move |_| Ok(models_json(found)))
    }))
}

fn models_json(found: Result<Found, SourceError>) -> Value {
    let note = "Nothing is downloaded until fetch_asset, and nothing enters the library until the user reviews it in the app.";
    let mut out = match found {
        Ok(found) => json!({
            "candidates": found.hits.iter().map(|h| json!({
                "url": untrusted(&model_url(&h.id)),
                "file_type": "gltf",
                "license": h.license,
                "name": untrusted(&h.name),
                "size": size_json(match h.size {
                    Published::Model(size) => size,
                    Published::Tile(_) => None,
                }),
            })).collect::<Vec<_>>(),
            "credit": super::CREDIT,
            "note": note,
        }),
        Err(e) => json!({
            "candidates": [],
            "unavailable": [{"source": PolyHaven.label(), "why": e.to_string()}],
            "note": note,
        }),
    };
    fit(
        &mut out,
        &["/candidates"],
        "Search with more specific words to see the rest.",
    );
    out
}

/// `fetch_asset` on the library's domain: into quarantine only.
pub(crate) fn fetch_model(shared: &mut Shared, url: &str) -> Result<Plan, CliError> {
    let slug = url
        .strip_prefix(&model_url(""))
        .ok_or_else(|| bad("give the url search_assets gave".to_string()))?;
    shared.plan_download(
        Box::new(PolyHaven),
        Media::Model,
        slug.to_string(),
        |shared, e| access::blocked(shared, Some(super::LIBRARY_API), e),
        pending_json,
    )
}

fn pending_json(shared: &mut Shared, id: u32) -> Result<Value, CliError> {
    let m = shared.pending_model(id)?;
    Ok(json!({
        "status": "pending_confirmation",
        "model_id": m.id,
        "license": LICENSE,
        "name": untrusted(&m.name),
        "source": untrusted(&m.source_url),
        "bytes": m.bytes,
        "size": size_json(m.published),
        "credit": super::CREDIT,
        "note": "The model waits in quarantine. The user reviews its source and size in the app before it enters the library.",
    }))
}

impl Shared {
    /// Library models waiting for review, oldest first.
    pub fn pending_models(&self) -> Vec<PendingModel> {
        self.acquisitions.models.values().cloned().collect()
    }

    fn pending_model(&self, id: u32) -> Result<&PendingModel, CliError> {
        self.acquisitions
            .models
            .get(&id)
            .ok_or_else(|| not_found("downloaded model"))
    }

    /// Throws a downloaded model away.
    pub fn reject_model(&mut self, id: u32) -> Result<(), CliError> {
        let m = self.pending_model(id)?;
        let folder = quarantine(self.project.dir(), &m.source, &m.slug);
        let _ = fs::remove_dir_all(folder);
        self.acquisitions.models.remove(&id);
        self.acquisitions.model_files.remove(&id);
        let _ = self.keep_waiting();
        Ok(())
    }

    /// The project's element type whose model has `hash`, if there is one:
    /// the same model is not added again (T-574).
    pub fn type_with_model(&self, hash: &ContentHash) -> Option<(Uuid, String)> {
        let doc = self.project.history.document();
        doc.element_types.iter().find_map(|(id, t)| {
            let asset = t.model.and_then(|a| doc.assets.get(&a))?;
            (&asset.content_hash == hash).then(|| (*id, t.name.clone()))
        })
    }

    /// Refuses a model whose files are not the ones that arrived (T-658).
    fn check_model(&self, id: u32) -> Result<(), CliError> {
        let m = self.pending_model(id)?;
        let folder = quarantine(self.project.dir(), &m.source, &m.slug);
        match (files_of(&folder), self.acquisitions.model_files.get(&id)) {
            (Ok(now), Some(arrived)) if &now == arrived => Ok(()),
            _ => Err(changed()),
        }
    }

    /// The file to convert and what to import it as. A size nobody published
    /// needs the user's word.
    pub fn model_job(
        &self,
        id: u32,
        review: &ModelReview,
    ) -> Result<(PathBuf, ModelGiven), CliError> {
        let m = self.pending_model(id)?;
        let name = review.name.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(bad(format!(
                "the name must be 1 to {MAX_NAME_CHARS} characters on one line"
            )));
        }
        let (size, authority, source) = match (review.size, m.published) {
            (Some(size), _) => (
                size,
                Authority::UserStatedExact,
                "stated by the user".to_string(),
            ),
            // A library-published size ranks as measured (D-11).
            (None, Some(size)) => (
                size,
                Authority::MeasuredWithTolerance,
                format!("published by {}, {}", m.source_label, m.source_url),
            ),
            (None, None) => {
                return Err(bad(
                    "the library publishes no size for this model; give its size".to_string(),
                ));
            }
        };
        let [width, depth, height] = size;
        let given = ModelGiven {
            name: name.to_string(),
            declared_dimensions: DeclaredDimensions {
                width,
                depth,
                height,
                authority,
            },
            source,
            fidelity: Fidelity::Library,
            license_class: LicenseClass::PublicDomainCc0,
            license: LICENSE.to_string(),
            license_override_note: None,
            may_package: Some(true),
            source_note: format!("{}, {}", m.source_label, m.source_url),
        };
        self.check_model(id)?;
        let folder = quarantine(self.project.dir(), &m.source, &m.slug);
        Ok((folder.join(&m.file), given))
    }

    /// Records the source on the converted model and drops the download.
    pub fn finish_model(
        &mut self,
        id: u32,
        prepared: Result<PreparedModel, CliError>,
    ) -> Result<PreparedModel, CliError> {
        let url = self.pending_model(id)?.source_url.clone();
        let mut prepared = prepared?;
        self.check_model(id)?;
        prepared.command.asset.source_url = Some(url.clone());
        prepared.command.asset.provenance.source_urls = vec![url];
        self.reject_model(id)?;
        Ok(prepared)
    }

    /// [`model_job`](Self::model_job), the converter and
    /// [`finish_model`](Self::finish_model) in one.
    pub fn accept_model(
        &mut self,
        id: u32,
        review: &ModelReview,
        config: &ModelConfig,
    ) -> Result<PreparedModel, CliError> {
        let (file, given) = self.model_job(id, review)?;
        let prepared = prepare_model(self.project.dir(), &file, &given, config, None);
        self.finish_model(id, prepared)
    }
}
