use super::*;
use crate::dimension;
use crate::test_support::*;
use archviz_core::{ProjectUnit, format_length};

mod rows;
mod shed;

/// Every word of every page.
pub(super) fn all_text() -> String {
    PAGES
        .iter()
        .flat_map(|p| {
            [p.title, p.goal]
                .into_iter()
                .chain(p.actions.iter().copied())
                .chain(p.notes.iter().copied())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn temp(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("archviz-walkthrough-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

pub(super) fn has(drawn: &[(String, egui::Rect)], s: &str) -> bool {
    drawn.iter().any(|(t, _)| t == s)
}

/// An app whose walkthrough is open on page `page`, as at first run.
pub(super) fn open_on(page: usize) -> (egui::Context, App) {
    let mut app = App::new();
    app.walkthrough = Walkthrough::at_start(None);
    app.walkthrough.page = page;
    (context(), app)
}

/// Q-101 (5): what gate G-5 found unclear is said.
#[test]
fn it_says_what_gate_g5_found_unclear() {
    let text = all_text();
    for said in [
        "Nothing in the model changes until you press Confirm",
        "storey and origin datum",
        "default unit",
        "in a colored bar above the line at the bottom",
        "Esc leaves a tool",
        "orange",
        "tie them to each other and to the origin datum",
        "can be left Proposed",
    ] {
        assert!(text.contains(said), "{said:?} is not said");
    }
    // Twelve pages: how the app works, the project, then the G-5 card's
    // ten steps. The header and the Steps list carry the only number.
    assert_eq!(PAGES.len(), 12);
    for (n, p) in PAGES.iter().enumerate() {
        assert!(
            !p.title.starts_with(|c: char| c.is_ascii_digit()),
            "{n}: {}",
            p.title
        );
        assert!(!p.goal.is_empty(), "{}: no goal", p.title);
        assert!(!p.actions.is_empty(), "{}: no action", p.title);
    }
}

/// walkthrough-flow.md, the text changes: page 2 names the Project tab,
/// page 12 the Constraints tab and the ?.
#[test]
fn the_three_names_that_were_wrong_are_right() {
    let text = all_text();
    assert!(text.contains("it is in the Project tab."), "{text}");
    assert!(!text.contains("menu of the project's name"));
    assert!(text.contains("in the Constraints tab at the right"));
    assert!(text.contains("The ? at the top opens these pages again."));
    assert!(!text.contains("in the panel at the right, lists"));
    assert!(!text.contains("Walkthrough, at the top"));
}

/// The goal is the first sentence and the actions are what to do: no goal
/// holds a bullet, only a page's one action may list them.
#[test]
fn a_page_has_its_goal_its_actions_and_its_notes_apart() {
    let outside = &PAGES[2];
    assert!(outside.goal.starts_with("The shed is 16'-0\" wide"));
    assert_eq!(outside.actions.len(), 4);
    assert!(outside.actions[3].contains("• the outside faces of the south and north walls"));
    assert_eq!(outside.notes.len(), 1);
    assert!(PAGES[4].notes[0].starts_with("The panel says what it measures from"));
    assert!(PAGES.iter().all(|p| !p.goal.contains('•')));
}

/// Every length in the text reads, and is written as the app writes it.
#[test]
fn every_length_is_in_feet_inches_as_the_app_shows_it() {
    let text = all_text();
    let mut found = 0;
    for word in text.split([' ', '\n', '(', ')', ',', ';']) {
        let word = word.trim_end_matches(['.', ':']);
        if !word.starts_with(|c: char| c.is_ascii_digit() || c == '-')
            || !word.contains(['\'', '"'])
        {
            continue;
        }
        found += 1;
        let value = dimension::parse_signed(word, ProjectUnit::Inches)
            .unwrap_or_else(|e| panic!("{word}: {e}"));
        assert_eq!(format_length(value), word);
    }
    assert!(found > 15, "only {found} lengths");
}

/// W.01: the app starts with no marker file: open, page 1.
#[test]
fn w01_without_a_marker_it_opens_on_page_one() {
    let dir = temp("w01");
    let w = Walkthrough::at_start(Some(dir.join("walkthrough-seen")));
    assert!(w.open);
    assert_eq!(w.page, 0);
    assert!(!w.list_open);
    let (ctx, mut app) = open_on(0);
    let drawn = texts(&ctx, &mut app);
    assert!(has(&drawn, PAGES[0].title), "{drawn:?}");
    assert!(has(&drawn, "Step 1 of 12"), "{drawn:?}");
}

/// W.02: the marker file exists: hidden, and nothing of it is drawn.
#[test]
fn w02_with_a_marker_it_stays_hidden() {
    let dir = temp("w02");
    let seen = dir.join("walkthrough-seen");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&seen, b"");
    let mut app = App::new();
    app.walkthrough = Walkthrough::at_start(Some(seen));
    assert!(!app.walkthrough.open);
    let drawn = texts(&context(), &mut app);
    assert!(!has(&drawn, "Walkthrough"), "{drawn:?}");
    assert!(!drawn.iter().any(|(t, _)| t.starts_with("Step ")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// W.03: Hidden, ?: open on the page that was left.
#[test]
fn w03_the_question_mark_opens_the_page_that_was_left() {
    let (ctx, mut app) = open_on(4);
    click_on(&ctx, &mut app, "?");
    assert!(!app.walkthrough.open);
    click_on(&ctx, &mut app, "?");
    assert!(app.walkthrough.open);
    assert_eq!(app.walkthrough.page, 4);
    assert!(has(&texts(&ctx, &mut app), "Step 5 of 12"));
}

/// W.04: Open, ? or Close: hidden, the marker written; if it cannot be
/// written the status line says the walkthrough will open again.
#[test]
fn w04_the_question_mark_and_close_hide_it_and_write_the_marker() {
    let dir = temp("w04");
    let seen = dir.join("data").join("walkthrough-seen");
    let (ctx, mut app) = open_on(0);
    app.walkthrough = Walkthrough::at_start(Some(seen.clone()));
    assert!(!seen.exists(), "written before Close");
    click_on(&ctx, &mut app, "Close");
    assert!(!app.walkthrough.open);
    assert!(seen.exists(), "{}", app.message);
    assert!(!has(&texts(&ctx, &mut app), "Close"), "still drawn");
    assert!(!Walkthrough::at_start(Some(seen.clone())).open, "next run");
    let _ = std::fs::remove_file(&seen);
    click_on(&ctx, &mut app, "?");
    assert!(app.walkthrough.open);
    click_on(&ctx, &mut app, "?");
    assert!(!app.walkthrough.open);
    assert!(seen.exists(), "the ? writes it too");

    // A marker that cannot be written: its folder is a file.
    let blocked = dir.join("blocked");
    let _ = std::fs::write(&blocked, b"x");
    app.walkthrough = Walkthrough::at_start(Some(blocked.join("walkthrough-seen")));
    click_on(&ctx, &mut app, "Close");
    assert!(!app.walkthrough.open);
    assert!(
        app.message
            .starts_with("The walkthrough will open again next time"),
        "{}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_marker_is_beside_the_recent_list() {
    let seen = seen_file().unwrap_or_else(|| panic!("no app data folder"));
    let recent = crate::recent::settings_file().unwrap_or_else(|| panic!("none"));
    assert_eq!(seen.parent(), recent.parent());
    assert_ne!(seen, recent);
}
