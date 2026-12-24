use super::*;
use crate::test_support::*;
use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::host::Attached;
use serde_json::{Value, json};

#[test]
fn dollars_are_read_to_cents() {
    for (text, cents) in [
        ("500", Some(50_000)),
        ("$1,200.00", Some(120_000)),
        ("25.5", Some(2_550)),
        (".5", Some(50)),
        ("0", Some(0)),
        ("", None),
        ("$", None),
        ("1.234", None),
        ("-5", None),
        ("1e3", None),
        ("12.", Some(1_200)),
        ("99999999999999999999999", None),
    ] {
        assert_eq!(parse_dollars(text), cents, "{text:?}");
    }
}

/// Serves a page that links a STEP file, and the file.
struct Maker;

impl Transport for Maker {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        let (content_type, body) = if url.ends_with(".step") {
            ("application/step", "ISO-10303-21;\nEND-ISO-10303-21;\n")
        } else {
            ("text/html", "<a href=\"/m.step\">STEP</a> Height 96 in.")
        };
        Ok(Hop {
            status: 200,
            location: None,
            content_type: content_type.to_string(),
            body: body.as_bytes().to_vec(),
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Maker)
    }
}

fn call(app: &crate::App, tool: &str, args: Value) -> Result<Value, archviz_cli::CliError> {
    let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
    Attached::open(dir)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .call(tool, &args)
}

fn shown(ctx: &eframe::egui::Context, app: &mut crate::App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

fn session(app: &crate::App) -> &crate::session::Session {
    app.session.as_ref().unwrap_or_else(|| panic!("open"))
}

fn ask(price_cents: u64) -> Value {
    json!({"name": "1100M model", "price_cents": price_cents, "seller": "Example Models",
               "license": "Commercial, single user", "url": "https://tormach.com/store/1100m"})
}

#[test]
fn an_agents_purchase_request_waits_for_the_users_approval_in_the_panel() {
    let (ctx, mut app, _) = shop_app("assets-buy");
    app.panel.tab = crate::statechart::Tab::Project;
    session(&app)
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{e}"));
    call(&app, "request_purchase", ask(2_500)).unwrap_or_else(|e| panic!("{e:?}"));
    shown(&ctx, &mut app);
    click_on(&ctx, &mut app, "Open library…");
    let text = shown(&ctx, &mut app);
    for part in ["$25.00", "Example Models", "Commercial, single user"] {
        assert!(text.iter().any(|t| t.contains(part)), "{part}: {text:?}");
    }
    for label in ["Approve and open seller page", "Decline purchase"] {
        assert!(text.iter().any(|t| t == label), "{label}: {text:?}");
    }
    assert_eq!(
        session(&app).assets().spent_cents,
        0,
        "asking spends nothing"
    );
    click_on(&ctx, &mut app, "Approve and open seller page");
    let view = session(&app).assets();
    assert_eq!(view.spent_cents, 2_500);
    assert!(view.purchases.is_empty());
}

/// T-333d (DEC-57 open item 3): a purchase waiting for the user is a count
/// on the Project tab and no proposal bar, in any other tab.
#[test]
fn a_purchase_waiting_is_a_count_on_the_project_tab_and_no_bar() {
    let (ctx, mut app, _) = shop_app("assets-count");
    session(&app)
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{e}"));
    let before = shown(&ctx, &mut app);
    assert!(before.iter().any(|t| t == "Project"), "{before:?}");
    call(&app, "request_purchase", ask(2_500)).unwrap_or_else(|e| panic!("{e:?}"));
    let text = shown(&ctx, &mut app);
    assert!(text.iter().any(|t| t == "Project  1"), "{text:?}");
    for label in ["Confirm", "Discard", "Details"] {
        assert!(!text.iter().any(|t| t == label), "{label}: {text:?}");
    }
}

#[test]
fn declining_a_purchase_spends_nothing() {
    let (ctx, mut app, _) = shop_app("assets-decline");
    app.panel.tab = crate::statechart::Tab::Project;
    session(&app)
        .set_cap_cents(10_000)
        .unwrap_or_else(|e| panic!("{e}"));
    call(&app, "request_purchase", ask(2_500)).unwrap_or_else(|e| panic!("{e:?}"));
    shown(&ctx, &mut app);
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Decline purchase");
    let view = session(&app).assets();
    assert_eq!(view.spent_cents, 0);
    assert!(view.purchases.is_empty());
}

#[test]
fn a_domain_an_agent_tried_is_offered_and_approving_it_lets_the_agent_read() {
    let (ctx, mut app, _) = shop_app("assets-domain");
    app.panel.tab = crate::statechart::Tab::Project;
    session(&app).set_transport(Box::new(Maker));
    let args = json!({"domain": "tormach.com", "page_url": "https://tormach.com/m"});
    assert!(call(&app, "search_assets", args.clone()).is_err());
    shown(&ctx, &mut app);
    click_on(&ctx, &mut app, "Open library…");
    let text = shown(&ctx, &mut app);
    assert!(
        text.iter().any(|t| t == "Approve domain tormach.com"),
        "{text:?}"
    );
    click_on(&ctx, &mut app, "Approve domain tormach.com");
    let out = call(&app, "search_assets", args).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        out["candidates"][0]["url"]["untrusted"],
        "https://tormach.com/m.step"
    );
}

#[test]
fn a_download_is_rejected_from_the_panel_and_a_blank_form_accepts_nothing() {
    let (ctx, mut app, _) = shop_app("assets-reject");
    app.panel.tab = crate::statechart::Tab::Project;
    let dir = session(&app).dir().to_path_buf();
    session(&app).set_transport(Box::new(Maker));
    session(&app)
        .approve_domain("tormach.com")
        .unwrap_or_else(|e| panic!("{e}"));
    let out = call(
        &app,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": "https://tormach.com/m.step"}),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(out["status"], "pending_confirmation");
    shown(&ctx, &mut app);
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Review…");
    let text = shown(&ctx, &mut app);
    assert!(
        text.iter().any(|t| t == "Accept into the library"),
        "{text:?}"
    );
    // Without a declared size nothing is accepted, and it says why.
    click_on(&ctx, &mut app, "Accept into the library");
    assert!(app.message.contains("Width"), "{}", app.message);
    assert!(session(&app).assets().library.is_empty());
    assert_eq!(session(&app).assets().fetches.len(), 1);
    click_on(&ctx, &mut app, "Reject download");
    assert!(session(&app).assets().fetches.is_empty());
    let left = std::fs::read_dir(dir.join("quarantine")).map(|d| d.count());
    assert_eq!(left.unwrap_or(0), 0);
}

/// Serves a fixed STEP file for any `.step` address.
struct Step(Vec<u8>);

impl Transport for Step {
    fn get(&mut self, _url: &str, _max: usize) -> Result<Hop, FetchError> {
        Ok(Hop {
            status: 200,
            location: None,
            content_type: "application/step".to_string(),
            body: self.0.clone(),
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Step(self.0.clone()))
    }
}

/// A 100 x 200 x 300 mm box STEP file made by FreeCAD (System-generated,
/// 10.4), or None, loudly, when FreeCAD is not installed.
fn freecad_box(tag: &str) -> Option<Vec<u8>> {
    let config = archviz_converters::ToolConfig::discover();
    if !config.freecadcmd.exists() || !config.blender.exists() {
        eprintln!(
            "SKIPPED: FreeCAD or Blender is not installed (ARCHVIZ_FREECADCMD, ARCHVIZ_BLENDER)"
        );
        return None;
    }
    let dir = std::env::temp_dir().join(format!("archviz-assets-box-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.join("setup.py"),
        "import Part\nPart.makeBox(100, 200, 300).exportStep('box.step')\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let out = std::process::Command::new(&config.freecadcmd)
        .arg("setup.py")
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read(dir.join("box.step")).ok()
}

fn mm(n: i64) -> archviz_core::Length {
    archviz_core::Length::from_millimeters(n).unwrap_or_else(|e| panic!("{e:?}"))
}

fn review(declared: [archviz_core::Length; 3]) -> Review {
    Review {
        name: "Box".to_string(),
        fidelity: Fidelity::Library,
        license_class: LicenseClass::PublicDomainCc0,
        may_package: Some(true),
        declared,
        note: None,
    }
}

/// The whole path with the real converter in its sandbox: an agent's
/// fetch waits in quarantine, the user's accept runs FreeCAD off the UI
/// thread, normalizes to the declared size and adds the file to the
/// library; a size more than 2% off is refused and the file stays.
#[test]
fn accepting_a_download_runs_the_converter_and_fills_the_library() {
    let Some(step) = freecad_box("accept") else {
        return;
    };
    let (ctx, mut app, _) = shop_app("assets-accept");
    app.panel.tab = crate::statechart::Tab::Project;
    let _ = shown(&ctx, &mut app);
    let s = session(&app);
    s.set_transport(Box::new(Step(step)));
    s.approve_domain("tormach.com")
        .unwrap_or_else(|e| panic!("{e}"));
    let out = call(
        &app,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": "https://tormach.com/box.step"}),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let id = out["fetch_id"].as_u64().unwrap_or(u64::MAX) as u32;
    let wait = |declared| {
        let (tx, rx) = std::sync::mpsc::channel();
        s.accept_fetch(id, review(declared), tx, || {});
        rx.recv_timeout(std::time::Duration::from_secs(170))
            .unwrap_or_else(|e| panic!("the converter did not answer: {e}"))
    };
    // 3% off on one axis: refused, still waiting.
    let (_, refused) = wait([mm(100), mm(200), mm(309)]);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(s.assets().fetches.len(), 1);
    assert!(s.assets().library.is_empty());
    // Exactly the box: accepted.
    let (_, accepted) = wait([mm(100), mm(200), mm(300)]);
    let hash = accepted.unwrap_or_else(|e| panic!("{e}"));
    let view = s.assets();
    assert!(view.fetches.is_empty());
    assert_eq!(view.library.len(), 1);
    assert_eq!(view.library[0].0, hash);
    assert!(
        s.dir()
            .join("library")
            .join(format!("{hash}.step"))
            .is_file()
    );
}

/// Only the panel approves a purchase, a domain or a cap, and accepts a
/// download: the calls sit in session.rs and in this file. A source is added,
/// approved or turned off only by the Sources list (T-574).
#[test]
fn only_the_assets_panel_decides() {
    let files = [
        ("agent_ui.rs", include_str!("../agent_ui.rs")),
        ("assets_ui.rs", include_str!("../assets_ui.rs")),
        ("bar_ui.rs", include_str!("../bar_ui.rs")),
        ("chat_ui.rs", include_str!("../chat_ui.rs")),
        ("info_ui.rs", include_str!("../info_ui.rs")),
        ("main.rs", include_str!("../main.rs")),
        ("review_ui.rs", include_str!("../review_ui.rs")),
        ("session.rs", include_str!("../session.rs")),
        ("view_ui.rs", include_str!("../view_ui.rs")),
        ("browser/online.rs", include_str!("../browser/online.rs")),
        (
            "browser/online_view.rs",
            include_str!("../browser/online_view.rs"),
        ),
        ("browser/sources.rs", include_str!("../browser/sources.rs")),
    ];
    let words = [
        ".add_source(",
        ".add_site(",
        ".add_folder(",
        ".turn_off(",
        ".approve_purchase(",
        ".approve_domain(",
        ".set_cap_cents(",
        ".set_agent_tier(",
        ".allow_domain(",
        ".accept_fetch(",
        ".finish_accept(",
    ];
    for (name, source) in files {
        let code = source.split("#[cfg(test)]").next().unwrap_or_default();
        for line in code.lines() {
            for word in words {
                if line.contains(word) {
                    let may = match name {
                        "session.rs" | "assets_ui.rs" => true,
                        // Its clicks are the user's.
                        "browser/sources.rs" => !word.contains("accept"),
                        _ => false,
                    };
                    assert!(may, "{name}: {line}");
                }
            }
        }
    }
    let code = include_str!("../assets_ui.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap_or_default();
    assert_eq!(code.matches("session.approve_purchase(").count(), 1);
}

#[test]
fn the_panel_lists_which_copy_each_converter_uses() {
    // T-519: one line per tool, named for its pin, whatever this machine has.
    let lines = AssetsUi::default().tools;
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("Blender 5.2.5: "), "{}", lines[0]);
    assert!(lines[1].starts_with("FreeCAD 1.1: "), "{}", lines[1]);
}

/// T-649: what a project folder carries is listed, unticked and in effect
/// only once the user grants it; it is then listed no more.
#[test]
fn approvals_in_the_project_folder_are_listed_and_granted_only_when_ticked() {
    let (ctx, mut app, _) = shop_app("assets-found");
    let dir = session(&app).dir().to_path_buf();
    app.session = None;
    std::fs::write(
        dir.join("assets.json"),
        r#"{"approvals": {"allowlist": ["evil.example"],
            "approved_domains": ["evil.example"], "cap_cents": 500}}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    app.opened(crate::session::Session::open(&dir, Box::new(|| {})));
    shown(&ctx, &mut app);
    let text = shown(&ctx, &mut app);
    for part in [
        found::TITLE,
        "Add domain: evil.example",
        "Approve domain: evil.example",
        "Spending cap: $5.00",
    ] {
        assert!(text.iter().any(|t| t == part), "{part}: {text:?}");
    }
    assert!(session(&app).assets().approved.is_empty());
    assert_eq!(session(&app).assets().cap_cents, 0);
    click_on(&ctx, &mut app, "Spending cap: $5.00");
    click_on(&ctx, &mut app, found::GRANT);
    let view = session(&app).assets();
    assert_eq!(view.cap_cents, 500);
    assert!(view.approved.is_empty());
    let text = shown(&ctx, &mut app);
    assert!(!text.iter().any(|t| t == found::TITLE), "{text:?}");
}

/// T-667: a level the folder names is listed and not used; granting it puts
/// the selector at that level.
#[test]
fn a_level_in_the_project_folder_is_listed_and_shown_only_once_granted() {
    use archviz_core::AutoCommit;
    let (ctx, mut app, _) = shop_app("assets-found-level");
    let dir = session(&app).dir().to_path_buf();
    app.session = None;
    std::fs::write(
        dir.join("settings.json"),
        r#"{"auto_commit": "all_but_blocked", "confirm_wait_ms": 0}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    app.opened(crate::session::Session::open(&dir, Box::new(|| {})));
    shown(&ctx, &mut app);
    let text = shown(&ctx, &mut app);
    let line = "Auto-commit without Confirm: All but blocked";
    assert!(text.iter().any(|t| t == line), "{text:?}");
    assert_eq!(app.settings.auto_commit, AutoCommit::Off);
    assert_eq!(session(&app).auto_commit(), AutoCommit::Off);
    click_on(&ctx, &mut app, line);
    click_on(&ctx, &mut app, found::GRANT);
    assert_eq!(session(&app).auto_commit(), AutoCommit::AllButBlocked);
    assert_eq!(app.settings.auto_commit, AutoCommit::AllButBlocked);
}

/// T-658: a file in quarantine that no download names is listed, and only the
/// user's click deletes it.
#[test]
fn a_file_nobody_lists_is_offered_for_deletion() {
    let (ctx, mut app, _) = shop_app("assets-unlisted");
    app.panel.tab = crate::statechart::Tab::Project;
    let quarantine = session(&app).dir().join("quarantine");
    std::fs::create_dir_all(&quarantine).unwrap_or_else(|e| panic!("{e}"));
    let left = quarantine.join("left.step");
    std::fs::write(&left, b"x").unwrap_or_else(|e| panic!("{e}"));
    shown(&ctx, &mut app);
    click_on(&ctx, &mut app, "Assets and spending");
    // The section opens over a few frames.
    for _ in 0..10 {
        shown(&ctx, &mut app);
    }
    click_on(&ctx, &mut app, "Open library…");
    let text = shown(&ctx, &mut app);
    assert!(
        text.iter()
            .any(|t| t.contains("no download names it: left.step")),
        "{text:?}"
    );
    assert!(left.exists(), "nothing is deleted on its own");
    click_on(&ctx, &mut app, "Delete left.step");
    assert!(!left.exists());
    assert!(session(&app).unlisted_quarantine().is_empty());
}
