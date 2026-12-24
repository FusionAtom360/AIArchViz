//! The Online tab's searches, previews and downloads (T-574), each on its own
//! thread with its own transport: the project is not held while the web
//! answers. They go through the same source adapters, rate limit and cache as
//! the assistant's tools, and only to domains the user approved.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use archviz_cli::acquire::{Part, Stoppable, Transport, UreqTransport, download};
use archviz_cli::sources::{Media, Net, SearchPage};
use archviz_cli::thumbs::{MAX_PREVIEW_BYTES, Subject, Thumbnail, ThumbnailRequest, Thumbnails};
use archviz_converters::TextureConfig;
use archviz_core::Fidelity;
use eframe::egui;

use crate::session::sources::Access;

/// The side of a preview picture, in pixels.
pub(crate) const PREVIEW: u32 = 96;

/// Makes the transport of one search or download. Tests replace it.
pub(crate) type MakeTransport = Arc<dyn Fn() -> Box<dyn Transport> + Send + Sync>;

/// A preview as it came: drawn, or why there is none.
type Drawn = (String, Result<Thumbnail, String>);

enum Found {
    Page(Result<SearchPage, String>),
    Preview(Box<Drawn>),
}

/// A preview on screen, or why there is none.
pub(crate) type Picture = Result<egui::TextureHandle, String>;

/// What the Online tab keeps between frames.
pub(crate) struct Online {
    pub(crate) transport: MakeTransport,
    pub(crate) media: Media,
    pub(crate) query: String,
    /// The page last searched, from 0.
    pub(crate) page: usize,
    /// The project the results and pictures belong to.
    project: PathBuf,
    /// The last page found, with what was searched for.
    pub(crate) results: Option<(Media, String, SearchPage)>,
    /// Why the last search failed altogether.
    pub(crate) error: Option<String>,
    pub(crate) pictures: BTreeMap<String, Picture>,
    search: Option<(Media, String, Receiver<Found>)>,
    download: Option<(PathBuf, Receiver<Result<Part, String>>)>,
}

impl Default for Online {
    fn default() -> Online {
        Online {
            transport: Arc::new(|| Box::new(UreqTransport::new())),
            media: Media::Material,
            query: String::new(),
            page: 0,
            project: PathBuf::new(),
            results: None,
            error: None,
            pictures: BTreeMap::new(),
            search: None,
            download: None,
        }
    }
}

impl Online {
    pub(crate) fn searching(&self) -> bool {
        self.search
            .as_ref()
            .is_some_and(|_| self.results.is_none() && self.error.is_none())
    }

    pub(crate) fn downloading(&self) -> bool {
        self.download.is_some()
    }

    /// Whether no search, preview or download is running.
    #[cfg(test)]
    pub(crate) fn idle(&self) -> bool {
        self.search.is_none() && self.download.is_none()
    }

    /// Drops what another project's search found.
    pub(crate) fn follow(&mut self, project: &std::path::Path) {
        if self.project != project {
            self.project = project.to_path_buf();
            self.results = None;
            self.error = None;
            self.pictures.clear();
            self.search = None;
        }
    }

    /// Searches page `page` for what is typed, then draws the previews.
    pub(crate) fn start_search(
        &mut self,
        access: Access,
        config: TextureConfig,
        page: usize,
        ctx: &egui::Context,
    ) {
        self.follow(&access.dir);
        self.page = page;
        self.results = None;
        self.error = None;
        // A newer search drops the receiver, which stops the older thread.
        let (send, found) = channel();
        let (media, query) = (self.media, self.query.clone());
        self.search = Some((media, query.clone(), found));
        let make = Arc::clone(&self.transport);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut transport = make();
            let mut net = Net::new(&mut *transport, &access.approvals, &access.web);
            let found = access
                .sources
                .search(&mut net, &access.approvals, media, &query, page)
                .map_err(|e| e.to_string());
            let previews: Vec<(String, String)> = found
                .iter()
                .flat_map(|page| page.hits.iter())
                .filter_map(|hit| hit.preview.clone())
                .collect();
            if send.send(Found::Page(found)).is_err() {
                return;
            }
            ctx.request_repaint();
            let thumbnails = Thumbnails::new(&access.dir, config);
            for (host, url) in previews {
                let drawn = net
                    .get(&[&host], &url, MAX_PREVIEW_BYTES, true)
                    .map_err(|e| e.to_string())
                    .map(|reply| {
                        thumbnails.thumbnail(&ThumbnailRequest {
                            subject: Subject::Preview(reply.body),
                            fidelity: Fidelity::Library,
                            license: None,
                            size: PREVIEW,
                        })
                    });
                if send.send(Found::Preview(Box::new((url, drawn)))).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }

    /// Downloads one result. Its hosts must be approved, and no other
    /// download may be running.
    pub(crate) fn start_download(
        &mut self,
        access: Access,
        source: String,
        media: Media,
        id: String,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let from = access
            .sources
            .get(&source)
            .map_or_else(|| source.clone(), |a| a.label());
        let turn = access.web.start_download(&from).map_err(|e| e.message)?;
        let (send, done) = channel();
        self.download = Some((access.dir.clone(), done));
        let make = Arc::clone(&self.transport);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut transport = Stoppable::new(make(), &turn);
            let mut net = Net::new(&mut transport, &access.approvals, &access.web);
            let part = match access.sources.get(&source) {
                Some(adapter) => {
                    download(&mut net, adapter, media, &id, &access.dir).map_err(|e| e.to_string())
                }
                None => Err("that source is no longer listed".to_string()),
            };
            // A stopped download is not kept, however far it got.
            let part = if turn.stopped() {
                Err("you stopped it; nothing was kept".to_string())
            } else {
                part
            };
            drop(turn);
            // The app may have closed; then there is no one to tell.
            let _ = send.send(part);
            ctx.request_repaint();
        });
        Ok(())
    }

    /// Takes what the search thread sent.
    pub(crate) fn poll_search(&mut self, ctx: &egui::Context) {
        let Some((media, query, found)) = &self.search else {
            return;
        };
        loop {
            match found.try_recv() {
                Ok(Found::Page(Ok(page))) => {
                    self.results = Some((*media, query.clone(), page));
                }
                Ok(Found::Page(Err(why))) => self.error = Some(why),
                Ok(Found::Preview(drawn)) => {
                    let (url, drawn) = *drawn;
                    let picture = drawn.and_then(|t| match t.placeholder {
                        Some(why) => Err(why),
                        None => {
                            let side = t.size as usize;
                            let image =
                                egui::ColorImage::from_rgba_unmultiplied([side, side], &t.rgba);
                            let name = format!("preview-{url}");
                            Ok(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
                        }
                    });
                    self.pictures.insert(url, picture);
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200));
                    return;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.search = None;
    }

    /// The download that ended, with the project it was made for.
    pub(crate) fn poll_download(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<(PathBuf, Result<Part, String>)> {
        let (_, done) = self.download.as_ref()?;
        let part = match done.try_recv() {
            Ok(part) => part,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return None;
            }
            Err(TryRecvError::Disconnected) => Err("the download stopped".to_string()),
        };
        let (project, _) = self.download.take()?;
        Some((project, part))
    }
}
