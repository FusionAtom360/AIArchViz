//! T-593: under the assistant's answer, what the user has to switch on or
//! approve, with a button that opens the place. The button decides nothing.

use super::*;
use crate::assets_ui::TIER_LABELS;
use crate::import_ui::LibraryTab;

/// A backend that asks what Poly Haven needs and then answers.
fn asks_about_poly_haven(app: &mut App) {
    app.chat.connect = Box::new(|| {
        Ok(Box::new(Scripted(
            [
                Turn {
                    text: String::new(),
                    calls: vec![ToolCall {
                        id: "c1".to_string(),
                        name: "asset_access".to_string(),
                        arguments: json!({"source": "Poly Haven"}).to_string(),
                    }],
                },
                Turn {
                    text: "I cannot download it yet.".to_string(),
                    calls: Vec::new(),
                },
                Turn {
                    text: "You are welcome.".to_string(),
                    calls: Vec::new(),
                },
            ]
            .into(),
        )))
    });
}

fn allowed_and_tier(app: &App) -> (Vec<String>, Vec<String>, archviz_cli::tools::Tier) {
    let view = app.session.as_ref().map(|s| s.assets());
    let view = view.unwrap_or_else(|| panic!("no project"));
    (view.allowed, view.approved, view.agent_tier)
}

#[test]
fn what_is_needed_is_said_with_buttons_that_only_open_the_place() {
    let (ctx, mut app, _) = shop_app("chat-needs");
    asks_about_poly_haven(&mut app);
    let before = allowed_and_tier(&app);
    say(&ctx, &mut app, "Put a Poly Haven wood floor in.");

    let lines = shown(&ctx, &mut app).join("\n");
    assert!(lines.contains(TIER_LABELS[1]), "{lines}");
    assert!(lines.contains("Add source Poly Haven"), "{lines}");

    click_on(&ctx, &mut app, "Open Library rules");
    assert!(app.import_ui.library.open);
    assert_eq!(app.import_ui.library.tab, LibraryTab::Rules);
    assert!(shown(&ctx, &mut app).iter().any(|t| t == TIER_LABELS[1]));

    app.import_ui.library.open = false;
    click_on(&ctx, &mut app, "Open Sources");
    assert_eq!(app.import_ui.library.tab, LibraryTab::Online);
    // The list under "Sources" is open, so the button to press is on screen.
    let _ = texts(&ctx, &mut app);
    let window = shown(&ctx, &mut app);
    assert!(
        window.iter().any(|t| t == "Add source Poly Haven"),
        "{window:?}"
    );

    assert_eq!(allowed_and_tier(&app), before, "opening approves nothing");

    // The next message puts the old buttons away.
    app.import_ui.library.open = false;
    say(&ctx, &mut app, "Thank you.");
    let lines = shown(&ctx, &mut app);
    assert!(!lines.iter().any(|t| t == "Open Sources"), "{lines:?}");
}
