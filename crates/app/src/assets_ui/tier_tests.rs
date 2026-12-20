use super::*;
use crate::test_support::*;
use archviz_agent::Tools;
use archviz_cli::tools::Tier;

fn names(app: &crate::App) -> Vec<String> {
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session
        .tools()
        .definitions()
        .into_iter()
        .map(|t| t.name)
        .collect()
}

/// The setting gives the chat assistant the asset tools, one step at a
/// time, only through the panel, and it is kept with the project.
#[test]
fn the_panel_gives_the_assistant_the_asset_tools_one_step_at_a_time() {
    let (ctx, mut app, _) = shop_app("assets-tier");
    app.panel.tab = crate::statechart::Tab::Project;
    let has = |app: &crate::App, n: &str| names(app).iter().any(|t| t == n);
    assert!(!has(&app, "search_assets") && !has(&app, "request_purchase"));
    // The control is in the Library window's Rules tab, opened from the
    // Project tab's Assets and spending.
    click_on(&ctx, &mut app, "Assets and spending");
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Rules");
    click_on(&ctx, &mut app, TIER_LABELS[1]);
    assert!(has(&app, "search_assets") && has(&app, "fetch_asset"));
    assert!(!has(&app, "request_purchase"));
    click_on(&ctx, &mut app, TIER_LABELS[2]);
    assert!(has(&app, "request_purchase"));
    click_on(&ctx, &mut app, TIER_LABELS[0]);
    assert!(!has(&app, "search_assets") && !has(&app, "request_purchase"));
    click_on(&ctx, &mut app, TIER_LABELS[1]);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    assert_eq!(session.assets().agent_tier, Tier::T3);
}
