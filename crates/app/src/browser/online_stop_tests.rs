//! T-652 in the app: a running download can be stopped, the assistant's from
//! the Assistant tab and the Online tab's where it was started.

use std::sync::Arc;
use std::time::{Duration, Instant};

use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::sources::{Media, Web};

use crate::App;
use crate::import_ui::LibraryTab;
use crate::test_support::*;
use eframe::egui::Context;

fn shows(ctx: &Context, app: &mut App, wanted: &str) -> bool {
    texts(ctx, app).iter().any(|(t, _)| t == wanted)
}

#[test]
fn the_assistants_download_is_stopped_from_the_assistant_tab() {
    let (ctx, mut app, _) = shop_app("chat-stop");
    click_on(&ctx, &mut app, "Assistant");
    assert!(!shows(&ctx, &mut app, "Stop download"));
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    let web: Web = session.access().web;
    let turn = web
        .start_download("api.polyhaven.com")
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert!(shows(
        &ctx,
        &mut app,
        "Downloading from api.polyhaven.com..."
    ));
    click_on(&ctx, &mut app, "Stop download");
    assert!(turn.stopped());
    drop(turn);
    assert!(!shows(&ctx, &mut app, "Stop download"));
}

/// A server that does not answer for half a minute.
struct Silent;

impl Transport for Silent {
    fn get(&mut self, _url: &str, _max: usize) -> Result<Hop, FetchError> {
        std::thread::sleep(Duration::from_secs(30));
        Err(FetchError::Network("no network".to_string()))
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Silent)
    }
}

#[test]
fn the_online_tabs_download_is_stopped_from_the_online_tab() {
    let (ctx, mut app, _) = shop_app("online-stop");
    app.browser.online.transport = Arc::new(|| Box::new(Silent));
    app.import_ui.library.open = true;
    app.import_ui.library.tab = LibraryTab::Online;
    let _ = texts(&ctx, &mut app);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session
        .add_source("polyhaven")
        .unwrap_or_else(|e| panic!("{e}"));
    for domain in ["api.polyhaven.com", "dl.polyhaven.org"] {
        session
            .approve_domain(domain)
            .unwrap_or_else(|e| panic!("{e}"));
    }
    app.browser
        .online
        .start_download(
            session.access(),
            "polyhaven".to_string(),
            Media::Material,
            "brick".to_string(),
            &ctx,
        )
        .unwrap_or_else(|e| panic!("{e}"));
    let started = Instant::now();
    click_on(&ctx, &mut app, "Stop download");
    while !app.browser.online.idle() {
        assert!(started.elapsed() < Duration::from_secs(10), "not stopped");
        std::thread::sleep(Duration::from_millis(10));
        let _ = texts(&ctx, &mut app);
    }
    assert_eq!(app.message, "Download: you stopped it; nothing was kept");
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    assert!(session.downloading().is_none());
    assert!(session.pending_materials().is_empty());
}
