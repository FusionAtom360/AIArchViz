//! A converted model larger than its box (DEC-396; Q-457): the user grows the
//! box, scales the model down uniformly, or cancels. It is said in the Import
//! dialog, and in a window of its own for "Add a variant", which has no
//! dialog. Nothing is proposed before the answer.

use std::path::PathBuf;
use std::sync::mpsc::channel;

use archviz_cli::models::{LargerModel, ModelGiven, OnLarger, prepare_model};
use archviz_converters::ModelConfig;
use eframe::egui;

use super::Job;
use crate::App;

/// The button clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Grow,
    ScaleDown,
    Cancel,
}

/// Runs the converter on a thread; `on_larger` is the user's answer, if the
/// file was converted before.
fn run(
    ctx: &egui::Context,
    project: PathBuf,
    file: PathBuf,
    given: ModelGiven,
    config: ModelConfig,
    on_larger: Option<OnLarger>,
) -> Job {
    let (send, done) = channel();
    let mut job = Job::new(project.clone(), done);
    job.again = Some((file.clone(), given.clone()));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = prepare_model(&project, &file, &given, &config, on_larger);
        // The app may have closed; then there is no one to tell.
        let _ = send.send(result.map_err(|e| e.message));
        ctx.request_repaint();
    });
    job
}

impl Job {
    /// Converts `file` into the library of `project` in the background.
    pub(crate) fn convert(
        ctx: &egui::Context,
        project: PathBuf,
        file: PathBuf,
        given: ModelGiven,
        config: ModelConfig,
    ) -> Job {
        run(ctx, project, file, given, config, None)
    }

    /// The sizes to ask about, while the converted model exceeds its box.
    pub(crate) fn larger(&self) -> Option<LargerModel> {
        self.ready.as_ref()?.as_ref().ok()?.larger
    }
}

/// The two sizes and the three buttons. `no_grow` is why the box cannot grow.
pub(crate) fn body(
    ui: &mut egui::Ui,
    larger: &LargerModel,
    no_grow: Option<&str>,
) -> Option<Answer> {
    ui.label(format!(
        "The model is larger than its box. {}",
        larger.sizes()
    ));
    if let Some(why) = no_grow {
        ui.label(format!("The box cannot grow: {why}"));
    }
    let mut answer = None;
    ui.horizontal(|ui| {
        let grow = egui::Button::new("Grow the box");
        if ui.add_enabled(no_grow.is_none(), grow).clicked() {
            answer = Some(Answer::Grow);
        }
        if ui.button("Scale the model down").clicked() {
            answer = Some(Answer::ScaleDown);
        }
        if ui.button("Cancel").clicked() {
            answer = Some(Answer::Cancel);
        }
    });
    answer
}

impl App {
    /// The sizes being asked about, if any.
    pub(crate) fn larger_model(&self) -> Option<LargerModel> {
        self.model_job.as_ref()?.larger()
    }

    /// Takes the user's answer: the box grows at once, and a smaller model
    /// needs the file converted again.
    pub(crate) fn answer_larger(&mut self, ctx: &egui::Context, answer: OnLarger) {
        let config = self
            .model_config
            .clone()
            .unwrap_or_else(ModelConfig::discover);
        let Some(job) = &mut self.model_job else {
            return;
        };
        match answer {
            OnLarger::GrowBox => {
                if let Some(Ok(prepared)) = &mut job.ready {
                    prepared.grow_box();
                }
            }
            OnLarger::ScaleModelDown => {
                let Some((file, given)) = job.again.clone() else {
                    return;
                };
                let project = job.project.clone();
                let mut next = run(ctx, project, file, given, config, Some(answer));
                next.variant = job.variant.take();
                next.download = job.download;
                *job = next;
            }
        }
        if job.variant.is_none() {
            self.step_import(crate::statechart::ImportEvent::Answered);
        }
        ctx.request_repaint();
    }

    /// The question for a variant's model, in its own window.
    pub(crate) fn variant_size_window(&mut self, ctx: &egui::Context) {
        let (Some(job), Some(session)) = (&self.model_job, &self.session) else {
            return;
        };
        let (Some(variant), Some(larger)) = (&job.variant, job.larger()) else {
            return;
        };
        let doc = session.document();
        let no_grow = variant.grown_refusal(&doc, larger.grown());
        let mut answer = None;
        egui::Window::new(variant.what(&doc))
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| answer = body(ui, &larger, no_grow.as_deref()));
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        match answer {
            Some(Answer::Grow) => self.answer_larger(ctx, OnLarger::GrowBox),
            Some(Answer::ScaleDown) => self.answer_larger(ctx, OnLarger::ScaleModelDown),
            Some(Answer::Cancel) => self.model_job = None,
            None if esc => self.model_job = None,
            None => {}
        }
    }
}
