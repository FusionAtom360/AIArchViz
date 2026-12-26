//! The browser's pictures (T-571): each is asked of the T-570 queue, which
//! reads and draws on its own thread, and uploaded as a texture when it
//! comes back. Nothing here waits.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use archviz_cli::thumbs::{ThumbnailQueue, ThumbnailRequest, Thumbnails};
use archviz_converters::TextureConfig;
use eframe::egui;

use super::items::Key;

/// Textures uploaded in one frame at most.
const PER_FRAME: usize = 8;

struct Slot {
    request: ThumbnailRequest,
    texture: Option<egui::TextureHandle>,
    /// Why the picture is a placeholder.
    reason: Option<String>,
}

/// The pictures of one project.
pub(crate) struct Pictures {
    project: PathBuf,
    queue: ThumbnailQueue,
    slots: BTreeMap<(Key, u32), Slot>,
    tickets: BTreeMap<u64, (Key, u32)>,
    next: u64,
}

/// What to show for one item.
pub(crate) struct Picture {
    pub(crate) texture: Option<egui::TextureHandle>,
    pub(crate) reason: Option<String>,
}

impl Pictures {
    pub(crate) fn new(project: PathBuf, texture: TextureConfig) -> Pictures {
        let queue = ThumbnailQueue::new(Thumbnails::new(&project, texture));
        Pictures {
            project,
            queue,
            slots: BTreeMap::new(),
            tickets: BTreeMap::new(),
            next: 0,
        }
    }

    pub(crate) fn project(&self) -> &std::path::Path {
        &self.project
    }

    /// The picture of `key` at `size`, asked for if it is new or changed.
    /// Until it comes back the old one, or none, is shown.
    pub(crate) fn get(&mut self, key: &Key, size: u32, request: &ThumbnailRequest) -> Picture {
        let id = (key.clone(), size);
        let mut request = request.clone();
        request.size = size;
        let slot = self.slots.get(&id);
        if slot.is_none_or(|s| s.request != request) {
            self.next += 1;
            if self.queue.submit(self.next, request.clone()) {
                self.tickets.insert(self.next, id.clone());
            }
            let old = self.slots.remove(&id).and_then(|s| s.texture);
            self.slots.insert(
                id.clone(),
                Slot {
                    request,
                    texture: old,
                    reason: None,
                },
            );
        }
        let slot = &self.slots[&id];
        Picture {
            texture: slot.texture.clone(),
            reason: slot.reason.clone(),
        }
    }

    /// Takes what the queue finished.
    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        for _ in 0..PER_FRAME {
            let Some((ticket, thumbnail)) = self.queue.try_next() else {
                break;
            };
            let Some(id) = self.tickets.remove(&ticket) else {
                continue;
            };
            let Some(slot) = self.slots.get_mut(&id) else {
                continue;
            };
            let side = thumbnail.size as usize;
            let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &thumbnail.rgba);
            let name = format!("thumbnail-{ticket}");
            slot.texture = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
            slot.reason = thumbnail.placeholder;
        }
        if self.queue.pending() > 0 {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// How many pictures are still to come.
    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        self.queue.pending()
    }

    /// Gives every picture that came back `reason`, or takes it away, as an
    /// arrival between two frames does.
    #[cfg(test)]
    pub(crate) fn set_reason(&mut self, reason: Option<&str>) {
        for slot in self.slots.values_mut() {
            slot.reason = reason.map(String::from);
        }
    }
}
