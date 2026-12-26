//! What the 3D view shows while model files are read (T-674).

use std::time::Duration;

use eframe::egui::{self, Color32, Rect};

use super::Viewer;

impl Viewer {
    /// The line drawn over the view while models are being read.
    pub(crate) fn loading_text(&self) -> Option<String> {
        let (done, total) = self.meshes.progress()?;
        Some(format!("Loading models: {done} of {total}"))
    }

    /// Draws that line at the top of the view, and asks for the next frame.
    pub(super) fn loading_line(&self, ui: &egui::Ui, rect: Rect) {
        let Some(text) = self.loading_text() else {
            return;
        };
        let painter = ui.painter_at(rect);
        let font = egui::FontId::proportional(16.0);
        let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
        let at = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 12.0);
        let back = Rect::from_min_size(at, galley.size()).expand2(egui::vec2(10.0, 5.0));
        painter.rect_filled(back, 4.0, Color32::from_black_alpha(190));
        painter.galley(at, galley, Color32::WHITE);
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }

    /// Waits for the models being read and builds with them.
    #[cfg(test)]
    pub(crate) fn settle(&mut self, version: u64, document: &archviz_core::Document) {
        let start = std::time::Instant::now();
        while self.meshes.progress().is_some() {
            assert!(start.elapsed().as_secs() < 120, "the models never arrived");
            std::thread::sleep(Duration::from_millis(5));
            self.refresh(version, || document.clone());
        }
    }
}
