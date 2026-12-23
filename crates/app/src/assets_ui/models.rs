//! Downloaded library models (T-574): each shows its source and published
//! size in the Import dialog. "Convert and add model" runs the model import
//! (`model_import_ui`) and puts the type under review; only the user's commit
//! adds it. A size the library does not publish is typed by the user.

use std::collections::BTreeMap;
use std::sync::mpsc::channel;

use archviz_cli::acquire::{ModelReview, PendingModel};
use archviz_cli::models::prepare_model;
use archviz_converters::ModelConfig;
use archviz_core::{InputContext, ProjectUnit, format_length, parse_length};
use eframe::egui;

use crate::App;
use crate::import_ui::{Field, FieldError, section, text_row};
use crate::session::Session;
use crate::statechart::ImportAction;

const WHAT: &str = "Add library model";

/// What the user has typed for one model; blank sizes take the published one.
#[derive(Debug, Default)]
struct Form {
    name: String,
    width: String,
    depth: String,
    height: String,
}

impl Form {
    fn review(&self, m: &PendingModel, unit: ProjectUnit) -> Result<ModelReview, FieldError> {
        let fields = [
            (Field::Width, "width", &self.width),
            (Field::Depth, "depth", &self.depth),
            (Field::Height, "height", &self.height),
        ];
        let typed = fields.iter().any(|(_, _, t)| !t.trim().is_empty());
        let size = if typed || m.published.is_none() {
            let mut size = [archviz_core::Length::from_nanometers(0); 3];
            for (into, (field, label, text)) in size.iter_mut().zip(fields) {
                let length = parse_length(text, InputContext::User, unit)
                    .map_err(|e| FieldError::new(field, format!("{label}: {e}")))?
                    .length;
                if length.nanometers() <= 0 {
                    let why = format!("{label}: must be more than 0");
                    return Err(FieldError::new(field, why));
                }
                *into = length;
            }
            Some(size)
        } else {
            None
        };
        Ok(ModelReview {
            name: self.name.trim().to_string(),
            size,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct ModelReviews {
    forms: BTreeMap<u32, Form>,
}

impl ModelReviews {
    pub(crate) fn forget(&mut self, id: u32) {
        self.forms.remove(&id);
    }

    /// The fields of the dialog. False if the model is no longer waiting.
    pub(crate) fn body(
        &mut self,
        ui: &mut egui::Ui,
        session: Option<&Session>,
        id: u32,
        error: Option<&FieldError>,
    ) -> bool {
        let Some(m) = session.and_then(|s| s.pending_models().into_iter().find(|m| m.id == id))
        else {
            return false;
        };
        let form = self.forms.entry(id).or_insert_with(|| Form {
            name: m.name.clone(),
            ..Form::default()
        });
        ui.label(format!("From: {}", m.source_url));
        let credit = m.credit.map(|c| format!("{c}. ")).unwrap_or_default();
        ui.label(format!("{credit}License: CC0 1.0."));
        ui.label(format!("{} bytes", m.bytes));
        match m.published {
            Some([w, d, h]) => ui.label(format!(
                "Published size: {} wide, {} deep, {} high. Leave the fields blank to use it.",
                format_length(w),
                format_length(d),
                format_length(h)
            )),
            None => ui.label("No published size: give it."),
        };
        section(ui, "File", |ui| {
            text_row(ui, error, Field::Name, "Name", &mut form.name);
        });
        section(ui, "Size", |ui| {
            text_row(ui, error, Field::Width, "Width", &mut form.width);
            text_row(ui, error, Field::Depth, "Depth", &mut form.depth);
            text_row(ui, error, Field::Height, "Height", &mut form.height);
        });
        true
    }
}

impl App {
    /// "Convert and add model": starts the conversion if the chart allows.
    pub(crate) fn add_library_model(&mut self, ctx: &egui::Context, id: u32) {
        let Some(session) = &self.session else {
            return;
        };
        let unit = session.document().project.default_unit;
        let Some(m) = session.pending_models().into_iter().find(|m| m.id == id) else {
            return;
        };
        let Some(form) = self.assets.models.forms.get(&id) else {
            return;
        };
        let parsed = form.review(&m, unit);
        if self.import_event(WHAT, &parsed) != ImportAction::StartConversion {
            return;
        }
        let (Ok(review), Some(session)) = (parsed, &self.session) else {
            return;
        };
        let (file, given) = match session.model_job(id, &review) {
            Ok(job) => job,
            Err(why) => {
                self.message = format!("{WHAT}: {}", why.message);
                self.import_failed_with(&why.message);
                return;
            }
        };
        let project = session.dir().to_path_buf();
        let config = self
            .model_config
            .clone()
            .unwrap_or_else(ModelConfig::discover);
        let (send, done) = channel();
        let mut job = crate::model_import_ui::Job::new(project.clone(), done);
        job.download = Some(id);
        self.model_job = Some(job);
        self.message = format!("{WHAT}: converting…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = prepare_model(&project, &file, &given, &config).map_err(|e| e.message);
            // The app may have closed; then there is no one to tell.
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }
}
