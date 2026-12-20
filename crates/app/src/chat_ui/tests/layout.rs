//! T-333k (DEC-58 findings 7 and 9): the Assistant tab's details sit in a
//! fixed area, the transcript follows new messages unless the owner has
//! scrolled up, and Clear chat starts a new conversation.

use super::*;
use crate::agent_ui::tests::propose;
use crate::statechart::Tab;
use eframe::egui;
use eframe::egui::{Pos2, Rect};
use std::sync::atomic::{AtomicUsize, Ordering};

const MARKER: &str = "Assistant: marker line";

fn rect(ctx: &egui::Context, app: &mut App, label: &str) -> Rect {
    texts(ctx, app)
        .into_iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r)
        .unwrap_or_else(|| panic!("{label} not drawn"))
}

/// Runs frames with the pointer at `at` and the wheel turned by `dy`.
fn wheel(ctx: &egui::Context, app: &mut App, at: Pos2, dy: f32) {
    for n in 0..30 {
        let mut raw = input(at);
        if n == 0 {
            raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::default(),
            });
        }
        let mut o = ctx.run_ui(raw, |ui| app.layout(ui));
        o.textures_delta.clear();
    }
}

/// Finding 7: when proposals pile up, their details scroll in their own
/// area and the conversation below stays where it was.
#[test]
fn growing_proposal_details_do_not_move_the_transcript() {
    let (ctx, mut app, _) = shop_app("chat-fixed-details");
    app.panel.tab = Tab::Assistant;
    app.chat.say(MARKER);
    propose(&app, 1);
    let first = rect(&ctx, &mut app, MARKER);
    let copy = rect(&ctx, &mut app, "Copy transcript");
    for n in 2..=14 {
        propose(&app, n);
    }
    let later = rect(&ctx, &mut app, MARKER);
    assert!(
        (first.min.y - later.min.y).abs() < 0.5,
        "the transcript moved from {} to {}",
        first.min.y,
        later.min.y
    );
    let copy_later = rect(&ctx, &mut app, "Copy transcript");
    assert!(
        (copy.min.y - copy_later.min.y).abs() < 0.5,
        "the buttons moved from {} to {}",
        copy.min.y,
        copy_later.min.y
    );
}

/// Finding 7: the newest message is in view as messages arrive.
#[test]
fn the_transcript_stays_at_the_bottom_until_the_owner_scrolls_up() {
    let (ctx, mut app, _) = shop_app("chat-follow");
    app.panel.tab = Tab::Assistant;
    for n in 0..80 {
        app.chat.say(&format!("Assistant: line {n}"));
    }
    let buttons = rect(&ctx, &mut app, "Copy transcript");
    let last = rect(&ctx, &mut app, "Assistant: line 79");
    assert!(
        last.max.y <= buttons.min.y,
        "the newest line is below the view: {last:?} {buttons:?}"
    );
    app.chat.say("Assistant: line 80");
    let newest = rect(&ctx, &mut app, "Assistant: line 80");
    assert!(
        newest.max.y <= buttons.min.y,
        "the new line is below the view: {newest:?}"
    );
    // The owner scrolls up: the next message does not pull the view down.
    wheel(&ctx, &mut app, Pos2::new(2800.0, 400.0), 2000.0);
    app.chat.say("Assistant: line 81");
    // A line the area has scrolled past is not drawn at all.
    let drawn = texts(&ctx, &mut app);
    let in_view = |label: &str| {
        drawn
            .iter()
            .any(|(t, r)| t == label && r.max.y <= buttons.min.y)
    };
    assert!(!in_view("Assistant: line 81"), "the view was pulled down");
    assert!(!in_view("Assistant: line 79"), "the view did not scroll up");
}

/// Finding 9: Clear chat empties the transcript and starts a new agent
/// conversation; project data and the pending proposal stay.
#[test]
fn clear_chat_starts_a_new_conversation_and_keeps_the_proposal() {
    let (ctx, mut app, _) = shop_app("chat-clear");
    let connects = Arc::new(AtomicUsize::new(0));
    let counted = connects.clone();
    app.chat.connect = Box::new(move || {
        let turns: VecDeque<Turn> = if counted.fetch_add(1, Ordering::SeqCst) == 0 {
            [
                Turn {
                    text: String::new(),
                    calls: vec![ToolCall {
                        id: "c1".to_string(),
                        name: "propose_edit".to_string(),
                        arguments: node().to_string(),
                    }],
                },
                Turn {
                    text: "Press Confirm to add the node.".to_string(),
                    calls: Vec::new(),
                },
            ]
            .into()
        } else {
            [Turn {
                text: "A fresh start.".to_string(),
                calls: Vec::new(),
            }]
            .into()
        };
        Ok(Box::new(Scripted(turns)))
    });
    click_on(&ctx, &mut app, "Assistant");
    let v = version(&app);
    say(&ctx, &mut app, "Add a node.");
    assert!(
        shown(&ctx, &mut app)
            .iter()
            .any(|t| t == "You: Add a node.")
    );
    let waiting: Vec<_> = app
        .session
        .as_ref()
        .map(|s| s.proposals().iter().map(|p| p.id).collect())
        .unwrap_or_default();
    assert_eq!(waiting.len(), 1);

    click_on(&ctx, &mut app, "Clear chat");
    let after = shown(&ctx, &mut app);
    assert!(!after.iter().any(|t| t == "You: Add a node."), "{after:?}");
    assert!(
        !after.iter().any(|t| t.starts_with("Assistant: ")),
        "{after:?}"
    );
    assert!(app.chat.transcript().is_empty());
    assert_eq!(version(&app), v, "no project data changed");
    let still: Vec<_> = app
        .session
        .as_ref()
        .map(|s| s.proposals().iter().map(|p| p.id).collect())
        .unwrap_or_default();
    assert_eq!(still, waiting, "the pending proposal stays");
    assert!(
        app.chat.owns(&waiting[0].to_string()),
        "it is still the chat's"
    );

    say(&ctx, &mut app, "Hello again.");
    assert_eq!(connects.load(Ordering::SeqCst), 2, "a new conversation");
    assert!(
        shown(&ctx, &mut app)
            .iter()
            .any(|t| t == "Assistant: A fresh start.")
    );
}
