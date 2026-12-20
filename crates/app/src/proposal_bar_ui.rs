//! The proposal bar (T-333d, DEC-57 4; docs/mockups/03; statecharts.md
//! chart 4): an overlay at the bottom of the canvas, just above the status
//! line (the plan does not move when it appears), in both views and every
//! tab, the echo
//! text the user confirms, Confirm, Discard and Details. Confirm and
//! Discard exist nowhere else. A proposal made by a plan tool or a form
//! (`App::pending`) and one made by the agent (the host's list) both show
//! here; the details are in the Assistant tab (review_details_ui.rs,
//! agent_ui.rs). Rows C4.01 to C4.06 are in statechart/proposal_bar.rs;
//! this file draws them and carries out their actions.

use crate::App;
use crate::WARN;
use crate::plan_view::PROPOSED;
use crate::statechart::BarEvent;
use crate::statechart::BarState;
use crate::statechart::Region;
use crate::statechart::Shell;
use crate::statechart::ShellEvent;
use crate::statechart::Violations;
use crate::statechart::bar_step;
use crate::statechart::shell_step;
use archviz_core::AutoCommit;
use archviz_core::Uuid;
use eframe::egui;

/// What the bar remembers about the proposal under review.
#[derive(Default)]
pub(crate) struct Memory {
    /// The document version the proposal was made at.
    version: Option<u64>,
    /// A ticked alternative changed the echo text (C4.03).
    changed: bool,
    /// The height the bar took in the last frame, 0 with none: the canvas
    /// overlays keep clear of it.
    pub(crate) height: f32,
}

impl Memory {
    /// A proposal made at document version `version`.
    pub(crate) fn at(version: u64) -> Self {
        Memory {
            version: Some(version),
            changed: false,
            height: 0.0,
        }
    }

    /// An alternative was ticked or unticked: the text is "Changed" until
    /// the proposal ends (C4.03).
    pub(crate) fn tick_alternative(&mut self) {
        let before = BarState::Pending {
            violations: Violations::Clean,
            queued: 0,
            changed: self.changed,
        };
        let (next, _) = bar_step(before, BarEvent::TickAlternative);
        if let BarState::Pending { changed, .. } = next {
            self.changed = changed;
        }
    }
}

/// The most of the window's height the echo takes before it scrolls.
const ECHO_SHARE: f32 = 0.25;

/// Whose proposal the bar shows.
#[derive(Clone, Copy)]
enum Target {
    /// The one made in the app, under review.
    Local,
    /// An agent's proposal.
    Agent(Uuid),
}

/// What the bar draws, from either kind of proposal.
struct Shown {
    target: Target,
    title: String,
    echo: Vec<String>,
    changed: bool,
    /// Proposals waiting besides this one.
    more: usize,
    can_confirm: bool,
    /// A line under the buttons, and whether it warns.
    notes: Vec<(String, bool)>,
    /// Confirm all, with how many it confirms.
    confirm_all: Option<usize>,
    /// The echo can be clicked to pick the proposal the plan draws.
    pickable: bool,
}

#[derive(Clone, Copy)]
enum Click {
    Confirm,
    Discard,
    Details,
    ConfirmAll,
    Pick,
}

impl App {
    /// Whether the document changed after the proposal under review was
    /// made, so it is out of date (C1.19).
    pub(crate) fn local_stale(&self) -> bool {
        match (&self.session, self.bar.version) {
            (Some(session), Some(version)) => session.version() != version,
            _ => false,
        }
    }

    /// The proposal the app holds, as the bar shows it.
    fn local_shown(&self) -> Option<Shown> {
        let (what, review) = self.pending.as_ref()?;
        let stale = self.local_stale();
        let mut notes = Vec::new();
        if !review.blocked.is_empty() {
            notes.push((
                format!("Cannot be committed: {}.", review.blocked.join("; ")),
                true,
            ));
        }
        if stale {
            notes.push((
                "The project changed after this was proposed. Discard it and propose again."
                    .to_string(),
                true,
            ));
        }
        let asks = review.asks();
        if self.settings.auto_commit != AutoCommit::Off && !asks.is_empty() {
            notes.push((format!("Asks because: {}", asks.join(", ")), false));
        }
        let agent = self.session.as_ref().map_or(0, |s| s.proposals().len());
        Some(Shown {
            target: Target::Local,
            title: format!("Review: {what}"),
            echo: review.echo.clone(),
            changed: self.bar.changed,
            more: agent,
            can_confirm: review.blocked.is_empty() && !stale,
            notes,
            confirm_all: None,
            pickable: false,
        })
    }

    /// An agent's proposal, as the bar shows it.
    fn agent_shown(&self) -> Option<Shown> {
        let a = self.agent_bar()?;
        let warn = a.stale || !a.can_confirm && !a.export;
        Some(Shown {
            target: Target::Agent(a.id),
            title: "Agent proposal (not yet committed)".to_string(),
            echo: a.echo,
            changed: false,
            more: a.more,
            can_confirm: a.can_confirm,
            notes: vec![(a.note, warn)],
            confirm_all: (a.queued > 1).then_some(a.queued),
            pickable: !a.export,
        })
    }

    /// The bar, above the status line; nothing is drawn with no proposal
    /// waiting. Also keeps current what the agent's proposals need every
    /// frame, whichever tab is shown.
    pub(crate) fn proposal_bar(&mut self, ctx: &egui::Context, canvas: egui::Rect) {
        self.agent_housekeeping();
        let Some(shown) = self.local_shown().or_else(|| self.agent_shown()) else {
            self.bar.height = 0.0;
            return;
        };
        let max_echo = ctx.content_rect().height() * ECHO_SHARE;
        let mut click = None;
        // An overlay at the bottom of the canvas, so the plan and the 3D
        // view keep their size and place when it appears.
        let area = egui::Area::new(egui::Id::unique("proposal-bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(canvas.left_bottom())
            .pivot(egui::Align2::LEFT_BOTTOM)
            .show(ctx, |ui| {
                egui::Frame::window(ui.style())
                    .stroke(egui::Stroke::new(2.0, PROPOSED))
                    .show(ui, |ui| {
                        let width = (canvas.width() - 24.0).max(200.0);
                        ui.set_width(width);
                        click = draw(ui, &shown, max_echo);
                    });
            });
        self.bar.height = area.response.rect.height();
        let Some(click) = click else {
            return;
        };
        match (click, shown.target) {
            (Click::Details, _) => self.show_details(),
            (Click::Confirm, Target::Local) => self.confirm_pending(),
            (Click::Confirm, Target::Agent(id)) => self.confirm_agent(id),
            (Click::Discard, Target::Local) => self.discard_pending(),
            (Click::Discard, Target::Agent(id)) => self.discard_agent(id),
            (Click::ConfirmAll, _) => self.confirm_all_agents(),
            (Click::Pick, Target::Agent(id)) => self.agent_overlay.select(id),
            (Click::Pick, Target::Local) => {}
        }
    }

    /// Details on the bar: the Assistant tab (C1.09). A proposal waits
    /// whenever the bar is drawn, so the shell is told so.
    fn show_details(&mut self) {
        let shell = Shell {
            proposal: Region::Pending,
            ..self.shell_state()
        };
        let (next, _) = shell_step(shell, ShellEvent::Details);
        self.panel.tab = next.tab;
    }
}

fn draw(ui: &mut egui::Ui, shown: &Shown, max_echo: f32) -> Option<Click> {
    let mut click = None;
    ui.horizontal(|ui| {
        ui.strong(&shown.title);
        if shown.changed {
            ui.colored_label(WARN, "Changed");
        }
        if shown.more > 0 {
            ui.label(format!("{} more waiting", shown.more));
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("bar-echo")
        .max_height(max_echo)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for line in &shown.echo {
                let text = egui::RichText::new(line).strong();
                if shown.pickable {
                    // A click picks the proposal the plan draws.
                    if ui
                        .add(egui::Label::new(text).sense(egui::Sense::click()))
                        .clicked()
                    {
                        click = Some(Click::Pick);
                    }
                } else {
                    ui.label(text);
                }
            }
        });
    ui.horizontal(|ui| {
        if ui
            .add_enabled(shown.can_confirm, egui::Button::new("Confirm"))
            .clicked()
        {
            click = Some(Click::Confirm);
        }
        if ui.button("Discard").clicked() {
            click = Some(Click::Discard);
        }
        if ui
            .button("Details")
            .on_hover_text("Changes, violations and alternatives, in the Assistant tab")
            .clicked()
        {
            click = Some(Click::Details);
        }
        if let Some(n) = shown.confirm_all
            && ui
                .button(format!("Confirm all ({n})"))
                .on_hover_text("Confirms them in order and stops at the first that fails.")
                .clicked()
        {
            click = Some(Click::ConfirmAll);
        }
    });
    for (note, warn) in &shown.notes {
        if *warn {
            ui.colored_label(WARN, note);
        } else {
            ui.label(note);
        }
    }
    click
}

#[cfg(test)]
mod tests;
