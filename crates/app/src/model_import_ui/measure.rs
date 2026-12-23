//! The size of the chosen model file, read in the background and put in the
//! form's width, depth and height, which stay editable (T-590, 10.2). A field
//! left as it was filled is imported at the file's own size to the nanometer.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use archviz_converters::{Measured, ModelConfig, measure_model};
use archviz_core::{Length, format_length};
use eframe::egui;

use super::Form;
use crate::App;

/// What the form holds about the file's own size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Sizes {
    /// The file whose size was asked for.
    pub(crate) file: String,
    pub(crate) reading: bool,
    pub(crate) read: Option<Measured>,
    pub(crate) failed: Option<String>,
    /// The text put in width, depth and height; empty where the field was
    /// not filled.
    filled: [String; 3],
}

impl Sizes {
    /// The file's own extent on `axis`, if the field still shows it.
    pub(crate) fn unchanged(&self, file: &str, axis: usize, text: &str) -> Option<Length> {
        let filled = self.filled.get(axis)?;
        if self.file != file || filled.is_empty() || filled != text {
            return None;
        }
        self.read.and_then(|m| m.size.get(axis).copied())
    }

    /// The lines said under the size fields.
    pub(crate) fn notes(&self, ui: &mut egui::Ui, file: &str) {
        if self.file != file {
            return;
        }
        let note = |ui: &mut egui::Ui, text: String| {
            ui.label("");
            ui.label(text);
            ui.end_row();
        };
        if self.reading {
            note(ui, "Reading the model's size…".to_string());
        }
        if let Some(why) = &self.failed {
            note(ui, format!("Size not read: {why}"));
        }
        if self.read.is_some_and(|m| m.z_up_assumed) {
            note(
                ui,
                "The file does not state an up axis: Z is up.".to_string(),
            );
        }
    }
}

/// A measurement running in the background.
#[derive(Debug)]
pub(crate) struct Running {
    file: String,
    done: Receiver<Result<Measured, String>>,
}

impl Running {
    pub(crate) fn new(file: String, done: Receiver<Result<Measured, String>>) -> Running {
        Running { file, done }
    }
}

fn is_model(file: &str) -> bool {
    let path = Path::new(file);
    let known = path.extension().is_some_and(|e| {
        ["glb", "gltf", "step", "stp"]
            .iter()
            .any(|k| e.eq_ignore_ascii_case(k))
    });
    known && path.is_file()
}

impl Form {
    fn size_fields(&mut self) -> [&mut String; 3] {
        [&mut self.width, &mut self.depth, &mut self.height]
    }

    /// Takes the file's size: it goes into the fields that are empty.
    fn measured(&mut self, result: Result<Measured, String>) {
        self.sizes.reading = false;
        match result {
            Err(why) => self.sizes.failed = Some(why),
            Ok(read) => {
                let text = read.size.map(format_length);
                let mut filled: [String; 3] = Default::default();
                for ((field, text), filled) in
                    self.size_fields().into_iter().zip(text).zip(&mut filled)
                {
                    if field.trim().is_empty() {
                        field.clone_from(&text);
                        *filled = text;
                    }
                }
                self.sizes.filled = filled;
                self.sizes.read = Some(read);
            }
        }
    }

    /// The form now names another file: what was filled from the last one
    /// goes, and what the user typed stays.
    fn ask_for(&mut self, file: String) {
        let old = std::mem::take(&mut self.sizes);
        for (field, filled) in self.size_fields().into_iter().zip(&old.filled) {
            if !filled.is_empty() && field == filled {
                field.clear();
            }
        }
        self.sizes.file = file;
        self.sizes.reading = true;
    }
}

impl App {
    /// Runs every frame: asks for the size of a newly chosen file, and fills
    /// the form when the answer comes.
    pub(crate) fn poll_model_measure(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.equipment.import_model else {
            self.model_measure = None;
            return;
        };
        if let Some(running) = &self.model_measure {
            let result = match running.done.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("the converter stopped".into())),
            };
            match result {
                Some(result) => {
                    if running.file == form.file {
                        form.measured(result);
                    }
                    self.model_measure = None;
                }
                None => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        if form.file == form.sizes.file || !is_model(&form.file) {
            return;
        }
        form.ask_for(form.file.clone());
        let file = PathBuf::from(&form.file);
        let config = self
            .model_config
            .clone()
            .unwrap_or_else(ModelConfig::discover);
        let (send, done) = channel();
        self.model_measure = Some(Running::new(form.file.clone(), done));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = measure_model(&config, &file).map_err(|e| e.to_string());
            // The app may have closed; then there is no one to tell.
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }
}
