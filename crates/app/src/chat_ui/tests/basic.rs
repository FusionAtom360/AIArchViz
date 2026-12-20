use super::*;

#[test]
fn the_panel_discloses_what_is_sent_before_anything_can_be_sent() {
    let (ctx, mut app, _) = shop_app("chat-disclosure");
    // The input is docked in every tab; the disclosure is a closed line in
    // the Assistant tab that opens to the built text (T-333c).
    let before = shown(&ctx, &mut app);
    assert!(before.iter().any(|t| t == "Send"), "{before:?}");
    assert!(!before.iter().any(|t| t == DISCLOSURE));
    click_on(&ctx, &mut app, "Assistant");
    click_on(&ctx, &mut app, "Data sent to OpenAI");
    let after = shown(&ctx, &mut app);
    assert!(after.iter().any(|t| t == "Send"), "{after:?}");
    assert!(after.iter().any(|t| t == DISCLOSURE), "{after:?}");
    // T-388 (REVIEW-3 M-2): everything of the project's that is sent.
    for sent in [
        "labels",
        "types",
        "dimensions",
        "selection",
        "view",
        "stored names",
        "project",
        "space",
        "datum",
        "material",
        "element type",
        "asset source addresses",
        "echo text",
    ] {
        assert!(DISCLOSURE.contains(sent), "{sent:?} not in {DISCLOSURE:?}");
    }
}

#[test]
fn a_message_shows_the_answer_and_the_proposal_to_confirm() {
    let (ctx, mut app, _) = shop_app("chat-answer");
    proposes_a_node(&mut app);
    click_on(&ctx, &mut app, "Assistant");
    let v = version(&app);
    say(&ctx, &mut app, "Add a node.");
    let after = shown(&ctx, &mut app);
    for want in [
        "You: Add a node.",
        "Assistant: Press Confirm to add the node.",
        "Confirm",
    ] {
        assert!(after.iter().any(|t| t == want), "{want} not in {after:?}");
    }
    assert!(app.chat.input.is_empty());
    assert_eq!(version(&app), v, "nothing is committed");
}
