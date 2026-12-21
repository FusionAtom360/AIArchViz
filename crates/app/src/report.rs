//! The numeric report after every commit (T-289, spec 5.3, 8.4, 13.1): the
//! side panel names each entity that changed by label or name and each
//! changed length before and after with the difference, in feet-inches,
//! from core's diff. It is made whenever the committed version moves, so a
//! commit, an auto-commit, an undo, a redo and a commit through the command
//! line all report the same way. The report of the last change stays until
//! the next one or until it is closed.

use crate::App;
use crate::review::{Names, singular, text};
use archviz_core::Change;
use archviz_core::DiffEntry;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::format_length;
use eframe::egui;

/// The longest report shown; the rest is counted.
const MAX_LINES: usize = 200;

/// What changed at one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    /// The version the project was at when the change was made.
    pub version: u64,
    pub lines: Vec<String>,
}

/// The report lines for the change from `old` to `new`.
fn lines(old: &Document, new: &Document) -> Result<Vec<String>, String> {
    let diff = archviz_core::diff(old, new).map_err(|e| e.to_string())?;
    let as_json: Vec<serde_json::Value> = diff
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let (names_old, names_new) = (Names::new(old, &as_json), Names::new(new, &as_json));
    let mut blocks = Vec::new();
    for entry in &diff {
        let removed = entry.change == Change::Removed;
        let (doc, names) = if removed {
            (old, &names_old)
        } else {
            (new, &names_new)
        };
        let name = entity_name(entry, doc, names);
        let verb = match entry.change {
            Change::Added => "Added",
            Change::Removed => "Removed",
            Change::Changed => "Changed",
        };
        let mut block = vec![format!("{verb} {name}")];
        if entry.change == Change::Changed {
            let lengths = archviz_core::length_changes(entry).map_err(|e| e.to_string())?;
            for (i, path) in entry.changed_paths.iter().enumerate() {
                let label = path.trim_start_matches('/').replace(['/', '_'], " ");
                let shown = |value: &Option<serde_json::Value>| {
                    text(value.as_ref().and_then(|v| v.pointer(path)))
                };
                block.push(match lengths.iter().find(|c| c.path_index == i) {
                    Some(c) => format!(
                        "  {label}: {} -> {} ({})",
                        format_length(c.before),
                        format_length(c.after),
                        signed(c.difference)
                    ),
                    None => format!(
                        "  {label}: {} -> {}",
                        shown(&entry.before_display),
                        shown(&entry.after_display)
                    ),
                });
            }
        }
        blocks.push((entry.collection.clone(), name, block));
    }
    blocks.sort();
    let all: Vec<String> = blocks.into_iter().flat_map(|(_, _, b)| b).collect();
    Ok(cap(all))
}

/// `lines` as far as the report shows them, and a count of the rest.
fn cap(mut lines: Vec<String>) -> Vec<String> {
    if lines.len() > MAX_LINES {
        let more = lines.len() - MAX_LINES;
        lines.truncate(MAX_LINES);
        lines.push(format!("... and {more} more lines"));
    }
    lines
}

/// A difference with its sign: "+0'-5 1/2\"" or "-0'-5 1/2\"".
fn signed(difference: Length) -> String {
    if difference.nanometers() > 0 {
        format!("+{}", format_length(difference))
    } else {
        format_length(difference)
    }
}

/// An entity by its label or name; a node by the walls it ends; anything
/// without either by its kind alone. Never by its id.
fn entity_name(entry: &DiffEntry, doc: &Document, names: &Names<'_>) -> String {
    let kind = singular(&entry.collection);
    let Some(id) = entry.id else {
        return kind;
    };
    if entry.collection == "nodes" {
        let mut walls: Vec<String> = doc
            .walls
            .values()
            .filter(|w| w.node_a == id || w.node_b == id)
            .map(|w| w.label.to_string())
            .collect();
        walls.sort();
        if let Some((last, rest)) = walls.split_last() {
            return if rest.is_empty() {
                format!("node of {last}")
            } else {
                format!("node of {} and {last}", rest.join(", "))
            };
        }
    }
    let value = entry.after.as_ref().or(entry.before.as_ref());
    names.known(&entry.collection, id, value).unwrap_or(kind)
}

impl App {
    /// Makes the report of whatever committed since the last frame.
    pub(crate) fn update_report(&mut self) {
        let Some(session) = &self.session else {
            self.report = None;
            self.reported = None;
            return;
        };
        let version = session.version();
        if self.reported.as_ref().is_some_and(|(v, _)| *v == version) {
            return;
        }
        let new = session.document();
        let Some((_, old)) = self.reported.replace((version, new.clone())) else {
            return;
        };
        let lines = lines(&old, &new).unwrap_or_else(|e| vec![format!("No report: {e}")]);
        self.report = Some(Report { version, lines });
    }
}

/// The report of the last change, with a button to close it.
pub(crate) fn show(report: &mut Option<Report>, ui: &mut egui::Ui) {
    let Some(shown) = report else {
        return;
    };
    let mut close = false;
    ui.horizontal(|ui| {
        ui.strong(format!("Changed in version {}", shown.version));
        close = ui.button("Close report").clicked();
    });
    for line in &shown.lines {
        ui.label(line);
    }
    ui.separator();
    if close {
        *report = None;
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::scene::Entity;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::Document;
    use archviz_core::format_length;
    use eframe::egui;
    use eframe::egui::Pos2;

    /// The report of the last change, one line per entry.
    fn report_of(app: &App) -> Vec<String> {
        app.report
            .as_ref()
            .unwrap_or_else(|| panic!("a report: {}", app.status()))
            .lines
            .clone()
    }

    /// No line shows an id: a UUID or its first eight digits.
    fn assert_no_id(lines: &[String]) {
        for line in lines {
            let hex = line
                .as_bytes()
                .windows(8)
                .any(|w| w.iter().all(u8::is_ascii_hexdigit) && w.iter().any(u8::is_ascii_digit));
            assert!(!hex, "an id in the report line {line:?}");
            assert!(!line.contains("0000-"), "an id in {line:?}");
        }
    }

    /// Retypes the 14'-6 1/2" dimension of the T-203 room to 15' and
    /// confirms; the document before and after.
    fn retype_width(ctx: &egui::Context, app: &mut App, tag: &str) -> (Document, Document) {
        let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(ctx, app);
        assert!(app.report.is_none(), "opening a project reports nothing");
        click_on(ctx, app, "14'-6 1/2\"");
        click_leftmost(ctx, app, "14'-6 1/2\"");
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }
        click_on(ctx, app, "Propose");
        click_on(ctx, app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        let _ = texts(ctx, app);
        (doc, doc_of(app))
    }

    /// The `{path}: {before} -> {after} ({difference})` line a node shows.
    fn node_lines(old: &Document, new: &Document, difference: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (id, a) in &old.nodes {
            let Some(b) = new.nodes.get(id) else { continue };
            for (axis, x, y) in [("x", a.x, b.x), ("y", a.y, b.y)] {
                if x != y {
                    out.push(format!(
                        "  {axis}: {} -> {} ({difference})",
                        format_length(x),
                        format_length(y)
                    ));
                }
            }
        }
        out
    }

    /// T-289 Done when: retyping a dimension reports the moved wall's old
    /// and new positions and the difference.
    #[test]
    fn retyping_a_dimension_reports_old_and_new_positions_and_the_difference() {
        let ctx = context();
        let mut app = App::new();
        let (old, new) = retype_width(&ctx, &mut app, "report-retype");
        let lines = report_of(&app);
        let moved = node_lines(&old, &new, "+0'-5 1/2\"");
        assert!(!moved.is_empty(), "the retype moves a node");
        for line in &moved {
            assert!(lines.contains(line), "{line:?} not in {lines:#?}");
        }
        assert!(
            lines.iter().any(|l| l.starts_with("Changed node of W-")),
            "{lines:#?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("14'-6 1/2\" -> 15'-0\" (+0'-5 1/2\")")),
            "{lines:#?}"
        );
        assert_no_id(&lines);
        // It is drawn in the side panel (Project, Last change), and stays
        // through other frames.
        open_section(
            &ctx,
            &mut app,
            crate::statechart::Tab::Project,
            "Last change",
        );
        let drawn: Vec<String> = texts(&ctx, &mut app).into_iter().map(|(t, _)| t).collect();
        for line in &lines {
            assert!(drawn.contains(line), "{line:?} not drawn");
        }
        assert!(drawn.iter().any(|t| t == "Close report"));
    }

    /// T-289 Done when: an undo reports, with the differences reversed; a
    /// redo reports again; Close removes the report.
    #[test]
    fn an_undo_and_a_redo_each_report_and_close_removes_the_report() {
        let ctx = context();
        let mut app = App::new();
        let (old, new) = retype_width(&ctx, &mut app, "report-undo");
        open_section(
            &ctx,
            &mut app,
            crate::statechart::Tab::Project,
            "Last change",
        );
        let pointer = Pos2::new(1200.0, 600.0);
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
        let _ = texts(&ctx, &mut app);
        let lines = report_of(&app);
        for line in node_lines(&new, &old, "-0'-5 1/2\"") {
            assert!(lines.contains(&line), "{line:?} not in {lines:#?}");
        }
        assert!(
            lines
                .iter()
                .any(|l| l.contains("15'-0\" -> 14'-6 1/2\" (-0'-5 1/2\")")),
            "{lines:#?}"
        );
        assert_no_id(&lines);
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Y, false)]);
        let _ = texts(&ctx, &mut app);
        let lines = report_of(&app);
        for line in node_lines(&old, &new, "+0'-5 1/2\"") {
            assert!(lines.contains(&line), "{line:?} not in {lines:#?}");
        }
        // Nothing else changes it until the next change; Close removes it.
        let _ = texts(&ctx, &mut app);
        assert_eq!(report_of(&app), lines);
        click_on(&ctx, &mut app, "Close report");
        assert!(app.report.is_none());
        let _ = texts(&ctx, &mut app);
        assert!(app.report.is_none(), "a closed report does not come back");
    }

    /// T-289 Done when: an auto-committed edit reports.
    #[test]
    fn an_auto_committed_edit_reports() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "report-auto");
        let _ = texts(&ctx, &mut app);
        app.settings.auto_commit = archviz_core::AutoCommit::Unambiguous;
        app.propose_actions("Node", vec![node_at(1)]);
        assert_eq!(version(&app), 1, "auto-commit committed: {}", app.message);
        assert!(app.pending.is_none());
        let _ = texts(&ctx, &mut app);
        assert_eq!(report_of(&app), ["Added node at (0'-0\", 1'-0\")"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-289 Done when: a commit made through the command line while the
    /// app is open reports, and the next change replaces the report.
    #[test]
    fn a_cli_commit_reports_and_the_next_change_replaces_it() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "report-cli");
        let _ = texts(&ctx, &mut app);
        let cli_node = r#"{"action":{"kind":"commands","commands":[{"id":"00000000-0000-4000-8000-000000000002","idempotency_key":"00000000-0000-4000-9000-000000000002","kind":"create_node","args":{"x":0,"y":609600000}}]},"actor":"agent"}"#;
        let args = ["apply".to_string(), dir.display().to_string()];
        let (out, code) = archviz_cli::host::run_client(&args, cli_node, &mut Unused);
        assert_eq!(code, 0, "{out}");
        let _ = texts(&ctx, &mut app);
        let first = report_of(&app);
        assert_eq!(first, ["Added node at (0'-0\", 2'-0\")"]);
        commit_node(&ctx, &mut app, 3);
        let _ = texts(&ctx, &mut app);
        let second = report_of(&app);
        assert_eq!(second, ["Added node at (0'-0\", 3'-0\")"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-289 Done when: no UUID appears in a report, for a change that
    /// removes entities as for one that adds them.
    #[test]
    fn a_deletion_names_what_it_removes_without_ids() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("report-delete");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        let wall = wall_id(&doc, "W-002");
        app.plan.selected = Some(Entity::Wall(wall));
        let pointer = Pos2::new(1200.0, 600.0);
        shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
        commit_review(&mut app);
        let _ = texts(&ctx, &mut app);
        let lines = report_of(&app);
        assert!(
            lines.iter().any(|l| l == "Removed wall W-002"),
            "{lines:#?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("Removed the distance from W-004")),
            "the dimension goes with it: {lines:#?}"
        );
        assert_no_id(&lines);
    }
}
