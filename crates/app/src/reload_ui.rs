//! "Reload from file" on an imported model or texture set (T-620; spec 10.2 to
//! 10.4; DEC-451 to DEC-454): the source file is converted again in the
//! background and the asset replaced in one proposal. License, packaging
//! permission and boxes are what they were; a model now larger than its box
//! is asked about, as at import (DEC-396).

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use archviz_cli::materials::{NormalMap, TextureFolder, prepare_material};
use archviz_cli::models::{LargerModel, ModelGiven, OnLarger, prepare_model};
use archviz_converters::{ModelConfig, TextureConfig};
use archviz_core::{
    Action, Asset, AssetKind, Authority, Command, DeclaredDimensions, Document, Length,
    ReplaceAsset, Uuid, exceeds_box, grown_box,
};
use eframe::egui;

use crate::App;
use crate::model_import_ui::larger::{self, Answer};

pub(crate) mod record;
use record::Source;

const WHAT: &str = "Reload from file";

/// Whether `asset` was imported from a file of the user's: a download or a
/// generated asset has no file of theirs to read again.
pub(crate) fn from_a_file(asset: &Asset) -> bool {
    asset.source_url.is_none()
        && asset.provenance.source_urls.is_empty()
        && asset.provenance.generator.is_none()
        && !asset
            .converter_log
            .iter()
            .any(|l| l.starts_with(&crate::browser::items::made_from("")))
}

/// What the converter is to make again.
#[derive(Debug, Clone)]
enum Again {
    Model(Box<ModelGiven>),
    Textures(Box<TextureFolder>),
}

/// The converter's answer.
#[derive(Debug)]
struct Converted {
    asset: Asset,
    /// A texture set's mean color.
    base_color: Option<[u8; 3]>,
    /// A model that does not fit the tightest box of the types using it.
    larger: Option<LargerModel>,
}

/// A conversion running in the background, or its answer while it waits.
#[derive(Debug)]
pub(crate) struct Job {
    /// The project it writes into.
    project: PathBuf,
    asset: Uuid,
    source: Source,
    again: Again,
    done: Receiver<Result<Converted, String>>,
    ready: Option<Result<Converted, String>>,
    /// The user chose "Grow the box".
    grow: bool,
}

impl Job {
    /// The sizes to ask about.
    pub(crate) fn larger(&self) -> Option<LargerModel> {
        if self.grow {
            return None;
        }
        self.ready.as_ref()?.as_ref().ok()?.larger
    }
}

struct Tools {
    model: ModelConfig,
    textures: TextureConfig,
}

/// Runs the converter on a thread.
fn run(
    ctx: &egui::Context,
    project: PathBuf,
    asset: Uuid,
    source: Source,
    again: Again,
    tools: Tools,
    on_larger: Option<OnLarger>,
) -> Job {
    let (send, done) = channel();
    let job = Job {
        project: project.clone(),
        asset,
        source: source.clone(),
        again: again.clone(),
        done,
        ready: None,
        grow: false,
    };
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = match &again {
            Again::Model(given) => {
                prepare_model(&project, &source.path, given, &tools.model, on_larger).map(|p| {
                    Converted {
                        asset: p.command.asset,
                        base_color: None,
                        larger: p.larger,
                    }
                })
            }
            Again::Textures(given) => {
                prepare_material(&project, &source.path, given, &tools.textures).map(|p| {
                    Converted {
                        asset: p.command.asset,
                        base_color: Some(p.command.base_color),
                        larger: None,
                    }
                })
            }
        };
        // The app may have closed; then there is no one to tell.
        let _ = send.send(result.map_err(|e| e.message));
        ctx.request_repaint();
    });
    job
}

/// The note given at import, from the converter's log.
fn source_note(asset: &Asset) -> String {
    let note = asset
        .converter_log
        .iter()
        .find_map(|l| l.strip_prefix("source note: "));
    note.unwrap_or_default().to_string()
}

/// The smallest side of the boxes of the types that use the model `asset`, on
/// each axis, and the first one's name; None when no type uses it.
fn tightest_box(doc: &Document, asset: Uuid) -> Option<(String, DeclaredDimensions)> {
    let mut users = doc
        .element_types
        .values()
        .filter(|t| t.model == Some(asset));
    let first = users.next()?;
    let mut boxed = first.declared_dimensions.clone();
    for t in users {
        let d = &t.declared_dimensions;
        boxed.width = boxed.width.min(d.width);
        boxed.depth = boxed.depth.min(d.depth);
        boxed.height = boxed.height.min(d.height);
    }
    Some((first.name.clone(), boxed))
}

/// The new boxes of the types the model of size `model` exceeds.
fn grown(doc: &Document, asset: Uuid, model: [Length; 3]) -> Vec<(Uuid, DeclaredDimensions)> {
    let users = doc
        .element_types
        .iter()
        .filter(|(_, t)| t.model == Some(asset));
    users
        .filter_map(|(id, t)| {
            let d = &t.declared_dimensions;
            let boxed = [d.width, d.depth, d.height];
            exceeds_box(model, boxed).then(|| {
                let [width, depth, height] = grown_box(model, boxed);
                let authority = Authority::CadDerived;
                let d = DeclaredDimensions {
                    width,
                    depth,
                    height,
                    authority,
                };
                (*id, d)
            })
        })
        .collect()
}

/// What to make again for the asset `id`, or why it cannot be reloaded.
fn plan(doc: &Document, id: Uuid, directx: bool) -> Result<(String, Again), String> {
    let asset = doc.assets.get(&id).ok_or("it is gone")?;
    if !from_a_file(asset) {
        return Err("it was not imported from a file of yours".to_string());
    }
    match asset.kind {
        AssetKind::Model => {
            let (name, boxed) = tightest_box(doc, id).ok_or("nothing uses the model")?;
            let given = ModelGiven {
                name: name.clone(),
                declared_dimensions: boxed,
                source: String::new(),
                fidelity: asset.fidelity,
                license_class: asset.license_class,
                license: asset.license.clone(),
                license_override_note: asset.license_override_note.clone(),
                may_package: asset.may_package,
                source_note: source_note(asset),
            };
            Ok((name, Again::Model(Box::new(given))))
        }
        AssetKind::TextureSet => {
            let (material, tile_size) = doc
                .materials
                .values()
                .filter(|m| m.asset == Some(id))
                .find_map(|m| Some((m, m.tile_size?)))
                .ok_or("no material with a tile size uses these textures")?;
            let given = TextureFolder {
                name: material.name.clone(),
                tile_size,
                license_class: asset.license_class,
                license: asset.license.clone(),
                license_override_note: asset.license_override_note.clone(),
                may_package: asset.may_package,
                source_note: source_note(asset),
                normal_map: if directx {
                    NormalMap::Directx
                } else {
                    NormalMap::Opengl
                },
                category: None,
            };
            Ok((material.name.clone(), Again::Textures(Box::new(given))))
        }
        AssetKind::LightProfile => Err("a light profile is imported again".to_string()),
    }
}

impl App {
    fn reload_tools(&self) -> Tools {
        Tools {
            model: self
                .model_config
                .clone()
                .unwrap_or_else(ModelConfig::discover),
            textures: self
                .texture_config
                .clone()
                .unwrap_or_else(TextureConfig::discover),
        }
    }

    /// Records where the asset with `hash` came from, on this computer.
    pub(crate) fn remember_source(&mut self, hash: &str, source: &Source) {
        if let Some(file) = &self.sources_file
            && let Err(e) = record::remember(file, hash, source)
        {
            self.message = format!("Where the file is could not be remembered: {e}");
        }
    }

    /// The remembered file of the asset with `hash`, if it is still there.
    fn remembered(&self, hash: &str, kind: AssetKind) -> Option<Source> {
        let source = record::lookup(self.sources_file.as_ref()?, hash)?;
        let there = match kind {
            AssetKind::Model => source.path.is_file(),
            AssetKind::TextureSet => source.path.is_dir(),
            AssetKind::LightProfile => false,
        };
        there.then_some(source)
    }

    /// "Reload from file" on `asset`: converts its remembered file again, or
    /// the one the user picks when this computer does not know it.
    pub(crate) fn reload_asset(&mut self, ctx: &egui::Context, asset: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(old) = doc.assets.get(&asset) else {
            return;
        };
        if self.reload_refused() {
            return;
        }
        let source = self
            .remembered(old.content_hash.as_str(), old.kind)
            .or_else(|| {
                let dialog = rfd::FileDialog::new();
                let picked = match old.kind {
                    AssetKind::Model => dialog
                        .set_title("Reload the model from")
                        .add_filter("Models", &["glb", "gltf", "step", "stp"])
                        .pick_file(),
                    AssetKind::TextureSet => {
                        dialog.set_title("Reload the textures from").pick_folder()
                    }
                    AssetKind::LightProfile => None,
                };
                picked.map(|path| Source {
                    path,
                    directx: false,
                })
            });
        if let Some(source) = source {
            self.reload_from(ctx, asset, source);
        }
    }

    fn reload_refused(&mut self) -> bool {
        if self.refused_by_pending(WHAT) {
            return true;
        }
        if self.conversion_running() || self.import_open() {
            self.refuse(format!("{WHAT}: finish or cancel the open import first."));
            return true;
        }
        false
    }

    /// Converts `source` in the background, to replace `asset` with it.
    pub(crate) fn reload_from(&mut self, ctx: &egui::Context, asset: Uuid, source: Source) {
        if self.reload_refused() {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let (name, again) = match plan(&session.document(), asset, source.directx) {
            Ok(plan) => plan,
            Err(why) => {
                self.refuse(format!("{WHAT}: {why}"));
                return;
            }
        };
        let project = session.dir().to_path_buf();
        let tools = self.reload_tools();
        self.reload = Some(run(ctx, project, asset, source, again, tools, None));
        self.import_ui.library.open = false;
        self.message = format!("{WHAT}: converting {name}…");
    }

    /// The question for a model larger than its box.
    pub(crate) fn reload_window(&mut self, ctx: &egui::Context) {
        let Some(sizes) = self.reload.as_ref().and_then(Job::larger) else {
            return;
        };
        let mut answer = None;
        egui::Window::new(WHAT)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| answer = larger::body(ui, &sizes, None));
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        match answer {
            Some(Answer::Grow) => {
                if let Some(job) = &mut self.reload {
                    job.grow = true;
                }
                ctx.request_repaint();
            }
            Some(Answer::ScaleDown) => {
                let tools = self.reload_tools();
                if let Some(job) = self.reload.take() {
                    let on_larger = Some(OnLarger::ScaleModelDown);
                    self.reload = Some(run(
                        ctx,
                        job.project,
                        job.asset,
                        job.source,
                        job.again,
                        tools,
                        on_larger,
                    ));
                }
            }
            Some(Answer::Cancel) => self.reload = None,
            None if esc => self.reload = None,
            None => {}
        }
    }

    /// Takes the answer of the conversion and proposes the replacement. It
    /// waits while another proposal is under review.
    pub(crate) fn poll_reload(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.reload else {
            return;
        };
        if job.ready.is_none() {
            job.ready = Some(match job.done.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200));
                    return;
                }
                Err(TryRecvError::Disconnected) => Err("the converter stopped".to_string()),
            });
        }
        if job.larger().is_some() || self.pending.is_some() {
            return;
        }
        let Some(job) = self.reload.take() else {
            return;
        };
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == job.project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            return;
        };
        let doc = session.document();
        let converted = match job.ready {
            Some(Ok(converted)) => converted,
            Some(Err(e)) => {
                let why = e.strip_prefix("nothing was imported: ").unwrap_or(&e);
                self.refuse(format!("{WHAT}: {why}"));
                return;
            }
            None => return,
        };
        let Some(old) = doc.assets.get(&job.asset) else {
            self.message = format!("{WHAT}: dropped, what it replaces is gone.");
            return;
        };
        let hash = converted.asset.content_hash.as_str().to_string();
        let changed = old.content_hash != converted.asset.content_hash;
        let mut replacement = converted.asset;
        replacement.source_url.clone_from(&old.source_url);
        replacement.provenance = old.provenance.clone();
        let boxes = match converted.larger {
            Some(sizes) if job.grow => grown(&doc, job.asset, sizes.model),
            _ => Vec::new(),
        };
        let (id, idempotency_key) = session.ids();
        self.remember_source(&hash, &job.source);
        if !changed {
            self.message = format!("{WHAT}: the file has not changed.");
            return;
        }
        let command = Command {
            id,
            idempotency_key,
            action: Action::ReplaceAsset(Box::new(ReplaceAsset {
                asset: job.asset,
                replacement,
                grown: boxes.into_iter().collect(),
                base_color: converted.base_color,
            })),
        };
        self.message.clear();
        self.propose(WHAT, vec![command]);
    }
}

#[cfg(test)]
mod tests;
