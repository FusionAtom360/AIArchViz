//! The right panel (T-333c, DEC-57 3; docs/mockups/01, 02, 04;
//! docs/mockups/panel-inventory.md): four tabs, Inspect, Constraints,
//! Assistant and Project, and the assistant's input docked at the bottom in
//! every tab. The tab is region "Tab" of the shell chart (statechart/shell.rs):
//! it changes only through `tab_event`, that is, by a click on a tab,
//! Details, Select on a Constraints row, or Send. The sections each tab
//! holds are in panel_ui/tabs.rs.
//!
//! A pending proposal is in the proposal bar above the status line
//! (proposal_bar_ui.rs); its details are in the Assistant tab.

mod tabs;

use crate::App;
use crate::frame_ui::side_panel_width;
use crate::statechart::ShellAction;
use crate::statechart::ShellEvent;
use crate::statechart::Tab;
use crate::statechart::shell_step;
use eframe::egui;

/// What the panel remembers between frames.
pub(crate) struct Panel {
    /// The tab shown.
    pub tab: Tab,
    /// The content height and the view height of the tab's scroll area at
    /// the last frame: a tab scrolls when the first is the larger.
    pub scrolled: Option<(f32, f32)>,
    /// The panel's width at the last frame.
    pub width: f32,
    /// The conflicts and violations of the committed document, and the
    /// version they were read at.
    violations: Option<(u64, usize, usize)>,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            tab: Tab::Inspect,
            scrolled: None,
            width: 0.0,
            violations: None,
        }
    }
}

/// The Constraints tab's label: the conflicts and violations when there are
/// any, the required parameters otherwise, nothing when none (DEC-57 open
/// item 2).
pub(crate) fn constraints_label(required: usize, conflicts: usize, violations: usize) -> String {
    let n = if conflicts + violations > 0 {
        conflicts + violations
    } else {
        required
    };
    count_label("Constraints", n)
}

/// The conflicts and the violations core lists for the document, all pages;
/// none when core cannot list them (the document is shown as it is).
fn count_violations(doc: &archviz_core::Document) -> (usize, usize) {
    use archviz_core::query::ViolationItem;
    let (mut conflicts, mut violations) = (0, 0);
    let mut cursor = None;
    while let Ok(page) = archviz_core::query::list_violations(doc, cursor) {
        for item in &page.items {
            match item {
                ViolationItem::Conflict { .. } => conflicts += 1,
                ViolationItem::Violation { .. } => violations += 1,
            }
        }
        match page.next {
            Some(next) if !page.items.is_empty() => cursor = Some(next),
            _ => break,
        }
    }
    (conflicts, violations)
}

/// A tab's name and, when there is something, how many.
fn count_label(name: &str, n: usize) -> String {
    if n == 0 {
        name.to_string()
    } else {
        format!("{name}  {n}")
    }
}

impl App {
    /// Sends `event` to the shell chart, takes the tab it names and returns
    /// what the screen is to do.
    pub(crate) fn tab_event(&mut self, event: ShellEvent) -> ShellAction {
        let (next, action) = shell_step(self.shell_state(), event);
        self.panel.tab = next.tab;
        action
    }

    /// The conflicts and violations of the committed document, read once per
    /// version.
    fn violation_counts(&mut self) -> (usize, usize) {
        let Some(session) = &self.session else {
            return (0, 0);
        };
        let version = session.version();
        if let Some((v, c, n)) = self.panel.violations
            && v == version
        {
            return (c, n);
        }
        let (conflicts, violations) = count_violations(&session.document());
        self.panel.violations = Some((version, conflicts, violations));
        (conflicts, violations)
    }

    /// The panel: the tab row, the input docked under it, and the tab.
    pub(crate) fn right_panel(&mut self, ui: &mut egui::Ui) {
        let window = ui.ctx().content_rect().width();
        let shown = egui::Panel::right("info")
            .resizable(true)
            .default_size(side_panel_width(window))
            .show(ui, |ui| {
                // The contents live in a child that is clipped to the panel
                // and reports only the panel's own rectangle, so text or a
                // box wider than the panel is cut and never widens it: the
                // width changes only when the owner drags it (T-333i).
                let rect = ui.available_rect_before_wrap();
                let mut inner = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                inner.shrink_clip_rect(rect);
                self.panel_contents(&mut inner);
                ui.allocate_rect(rect, egui::Sense::hover());
            });
        self.panel.width = shown.response.rect.width();
    }

    /// The tab row, the input docked under it and the tab.
    fn panel_contents(&mut self, ui: &mut egui::Ui) {
        self.every_frame(ui.ctx());
        // Panels before the content, as egui lays out nested panels.
        egui::Panel::bottom("ask")
            .resizable(false)
            .show_separator_line(true)
            .show(ui, |ui| self.chat_input(ui));
        egui::Panel::top("tabs")
            .resizable(false)
            .show_separator_line(true)
            .show(ui, |ui| self.tab_row(ui));
        let shown = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // The mockups inset the content 16 px from the panel's edge.
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| self.tab_body(ui));
            });
        self.panel.scrolled = Some((shown.content_size.y, shown.inner_rect.height()));
    }

    /// What the panel keeps current whichever tab is shown: the plan's
    /// orange walls, the marks of commits without review, the answers of
    /// conversions.
    fn every_frame(&mut self, ctx: &egui::Context) {
        self.refresh_checked();
        self.poll_assets(ctx);
        let session_version = self.session.as_ref().map(|s| s.version());
        let stale = self.view.as_ref().map(|v| v.version) != session_version;
        if stale && let Some(session) = &self.session {
            self.view = Some(session.view());
        }
    }

    /// The four tabs, each a click (C1.08).
    fn tab_row(&mut self, ui: &mut egui::Ui) {
        let (conflicts, violations) = self.violation_counts();
        let required = self.required_count();
        let waiting = self.session.as_ref().map_or(0, |s| s.proposals().len());
        let assets = self.assets_waiting();
        let labels = [
            (Tab::Inspect, "Inspect".to_string()),
            (
                Tab::Constraints,
                constraints_label(required, conflicts, violations),
            ),
            (Tab::Assistant, count_label("Assistant", waiting)),
            (Tab::Project, count_label("Project", assets)),
        ];
        let mut clicked = None;
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in labels {
                if ui.selectable_label(self.panel.tab == tab, label).clicked() {
                    clicked = Some(tab);
                }
            }
        });
        if let Some(tab) = clicked {
            self.tab_event(ShellEvent::ClickTab(tab));
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod width_tests;
