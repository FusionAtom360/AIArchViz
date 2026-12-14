//! The assets panel (T-504; spec 9.6, 10.3, 10.4, Q-134): where the user
//! decides what an agent may fetch and spend. It shows
//! - domains an agent tried that the user has not approved, with Approve;
//! - the spending cap and what approved purchases have used of it;
//! - downloads waiting in quarantine, each with its source, size and hash and
//!   a form for what only the user knows (name, license class, whether the
//!   license lets it go into a Scene Package, the declared width, depth and
//!   height, a note), with Accept and Reject;
//! - purchases an agent asked for, with price, seller and license, and
//!   "Approve and open seller page": the user then buys it themselves in
//!   their browser. Nothing here, and nothing in any tool, checks out.
//!
//! Accepting runs the T-503 converter on a worker thread; the result comes
//! back through a channel each frame. No business logic is here: the host
//! decides (license rule, 2% normalization, cap).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, Sender, channel};

use archviz_cli::acquire::{PendingFetch, Review};
use archviz_cli::tools::Tier;
use archviz_core::{
    Fidelity, InputContext, LicenseClass, ProjectUnit, format_length, parse_length,
};
use eframe::egui;

use crate::App;

/// What the user has typed for one download.
struct Form {
    name: String,
    fidelity: Fidelity,
    class: LicenseClass,
    may_package: Option<bool>,
    width: String,
    depth: String,
    height: String,
    note: String,
}

impl Form {
    fn for_fetch(fetch: &PendingFetch) -> Self {
        let name = fetch
            .source_url
            .rsplit('/')
            .next()
            .and_then(|f| f.split(['?', '.']).next())
            .unwrap_or_default()
            .to_string();
        Form {
            name,
            fidelity: Fidelity::Exact,
            class: LicenseClass::Unknown,
            may_package: None,
            width: String::new(),
            depth: String::new(),
            height: String::new(),
            note: String::new(),
        }
    }

    /// The review the form says, or what is missing.
    fn review(&self, unit: ProjectUnit) -> Result<Review, String> {
        let dim = |what: &str, text: &str| {
            parse_length(text, InputContext::AssetSpec, unit)
                .map(|p| p.length)
                .map_err(|e| format!("{what}: {e}"))
        };
        if self.name.trim().is_empty() {
            return Err("Give it a name.".to_string());
        }
        Ok(Review {
            name: self.name.trim().to_string(),
            fidelity: self.fidelity,
            license_class: self.class,
            may_package: self.may_package,
            declared: [
                dim("Width", &self.width)?,
                dim("Depth", &self.depth)?,
                dim("Height", &self.height)?,
            ],
            note: Some(self.note.clone()).filter(|n| !n.trim().is_empty()),
        })
    }
}

type Done = (u32, Result<String, String>);

pub(crate) struct AssetsUi {
    new_domain: String,
    cap_text: String,
    forms: BTreeMap<u32, Form>,
    /// Downloads a worker is converting now.
    busy: BTreeSet<u32>,
    done: Receiver<Done>,
    sender: Sender<Done>,
}

impl Default for AssetsUi {
    fn default() -> Self {
        let (sender, done) = channel();
        AssetsUi {
            new_domain: String::new(),
            cap_text: String::new(),
            forms: BTreeMap::new(),
            busy: BTreeSet::new(),
            done,
            sender,
        }
    }
}

/// Dollars as typed ("500", "25.5", "$1,200.00") to cents; `None` if it is
/// not an amount of at most two decimals.
pub(crate) fn parse_dollars(text: &str) -> Option<u64> {
    let text: String = text
        .trim()
        .trim_start_matches('$')
        .chars()
        .filter(|c| *c != ',')
        .collect();
    let (whole, cents) = match text.split_once('.') {
        Some((w, c)) => (w, c),
        None => (text.as_str(), ""),
    };
    if whole.is_empty() && cents.is_empty()
        || cents.len() > 2
        || !whole
            .bytes()
            .chain(cents.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole: u64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let cents: u64 = format!("{cents:0<2}").parse().ok()?;
    whole.checked_mul(100)?.checked_add(cents)
}

fn dollars(cents: u64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// What the built-in assistant may use, from the least: its tier and the
/// words for it.
const TIERS: [Tier; 3] = [Tier::T2, Tier::T3, Tier::T4];
const TIER_LABELS: [&str; 3] = [
    "Read, propose and export only",
    "Also search and fetch assets from approved domains",
    "Also ask me to buy (I approve and check out myself)",
];

enum Act {
    SetTier(Tier),
    Allow(String),
    Approve(String),
    SetCap(u64),
    Accept(u32, Review),
    Reject(u32),
    Buy(u32),
    Decline(u32),
}

const CLASSES: [(LicenseClass, &str); 5] = [
    (LicenseClass::PublicDomainCc0, "Public domain / CC0"),
    (LicenseClass::Attribution, "Attribution"),
    (LicenseClass::Commercial, "Commercial (purchased)"),
    (LicenseClass::Restricted, "Restricted"),
    (LicenseClass::Unknown, "Unknown (needs a note)"),
];

fn class_name(class: LicenseClass) -> &'static str {
    CLASSES
        .iter()
        .find(|(c, _)| *c == class)
        .map_or("", |(_, n)| n)
}

impl App {
    pub(crate) fn assets_panel(&mut self, ui: &mut egui::Ui) {
        for (id, result) in self.assets.done.try_iter().collect::<Vec<_>>() {
            self.assets.busy.remove(&id);
            self.message = match result {
                Ok(_) => {
                    self.assets.forms.remove(&id);
                    "The model is in the library.".to_string()
                }
                Err(why) => format!("Not added to the library: {why}"),
            };
        }
        let Some(session) = &self.session else {
            return;
        };
        let view = session.assets();
        let waiting = view.requested.len() + view.fetches.len() + view.purchases.len();
        // Only a download needs the unit, so the document is not read
        // otherwise.
        let unit = if view.fetches.is_empty() {
            ProjectUnit::Inches
        } else {
            session.document().project.default_unit
        };
        let mut acts = Vec::new();
        let title = if waiting == 0 {
            "Assets and spending".to_string()
        } else {
            format!("Assets and spending ({waiting} waiting for you)")
        };
        let assets = &mut self.assets;
        let message = &mut self.message;
        let ctx = ui.ctx().clone();
        egui::CollapsingHeader::new(title)
            // A new id when something starts waiting, so the panel opens at
            // once for it and is not left collapsed from before.
            .id_salt(("assets-panel", waiting > 0))
            .default_open(waiting > 0)
            .show(ui, |ui| {
                for domain in &view.requested {
                    ui.horizontal(|ui| {
                        ui.label(format!("An agent asked to read {domain}."));
                        if ui.button(format!("Approve domain {domain}")).clicked() {
                            acts.push(Act::Approve(domain.clone()));
                        }
                    });
                }
                for fetch in &view.fetches {
                    ui.separator();
                    let form = assets
                        .forms
                        .entry(fetch.id)
                        .or_insert_with(|| Form::for_fetch(fetch));
                    ui.strong("Download waiting for your review");
                    ui.label(format!("From: {}", fetch.source_url));
                    ui.label(format!(
                        "{} bytes, sha256 {}",
                        fetch.bytes,
                        fetch.sha256.get(..16).unwrap_or_default()
                    ));
                    let busy = assets.busy.contains(&fetch.id);
                    ui.add_enabled_ui(!busy, |ui| {
                        form_ui(ui, fetch.id, form, unit);
                        let review = form.review(unit);
                        ui.horizontal(|ui| {
                            if ui.button("Accept into the library").clicked() {
                                match &review {
                                    Ok(r) => acts.push(Act::Accept(fetch.id, r.clone())),
                                    Err(why) => *message = format!("Not accepted: {why}"),
                                }
                            }
                            if ui.button("Reject download").clicked() {
                                acts.push(Act::Reject(fetch.id));
                            }
                        });
                    });
                    if busy {
                        ui.label("Converting in the sandbox...");
                    }
                }
                for (id, p) in &view.purchases {
                    ui.separator();
                    ui.strong("Purchase an agent asked for");
                    ui.label(format!(
                        "{} from {} for {}",
                        p.name,
                        p.seller,
                        dollars(p.price_cents)
                    ));
                    ui.label(format!("License: {}", p.license));
                    ui.label(format!("Seller's page: {}", p.url));
                    ui.label(
                        "You check out yourself, in your own browser. Nothing is bought here.",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Approve and open seller page").clicked() {
                            ctx.copy_text(p.url.clone());
                            ctx.open_url(egui::OpenUrl::new_tab(p.url.clone()));
                            acts.push(Act::Buy(*id));
                        }
                        if ui.button("Decline purchase").clicked() {
                            acts.push(Act::Decline(*id));
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Spending cap {}, {} used.",
                        dollars(view.cap_cents),
                        dollars(view.spent_cents)
                    ));
                    ui.add(
                        egui::TextEdit::singleline(&mut assets.cap_text)
                            .hint_text("$ cap")
                            .desired_width(80.0),
                    );
                    if ui.button("Set cap").clicked() {
                        match parse_dollars(&assets.cap_text) {
                            Some(c) => acts.push(Act::SetCap(c)),
                            None => {
                                *message =
                                    "A cap is dollars and cents, like 500 or 25.50.".to_string()
                            }
                        }
                    }
                });
                ui.label("The built-in assistant may:");
                for (tier, label) in TIERS.into_iter().zip(TIER_LABELS) {
                    if ui.radio(view.agent_tier == tier, label).clicked() && view.agent_tier != tier
                    {
                        acts.push(Act::SetTier(tier));
                    }
                }
                ui.label(format!(
                    "Agents may read: {}. You approved: {}.",
                    view.allowed.join(", "),
                    if view.approved.is_empty() {
                        "none yet".to_string()
                    } else {
                        view.approved.join(", ")
                    }
                ));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut assets.new_domain)
                            .hint_text("example.com")
                            .desired_width(140.0),
                    );
                    if ui.button("Add domain").clicked() {
                        acts.push(Act::Allow(assets.new_domain.trim().to_ascii_lowercase()));
                    }
                });
                if !view.library.is_empty() {
                    ui.separator();
                    ui.strong("Library");
                    for (_, entry) in &view.library {
                        ui.label(format!(
                            "{}: {:?}, {}, {}",
                            entry.name,
                            entry.asset.fidelity,
                            class_name(entry.asset.license_class),
                            match entry.asset.may_package {
                                Some(true) => "may be packaged",
                                Some(false) => "exports as its Proxy box",
                                None => "packaging unknown, exports as its Proxy box",
                            }
                        ));
                    }
                }
            });
        let Some(session) = &self.session else {
            return;
        };
        for act in acts {
            self.message = match act {
                Act::SetTier(tier) => match session.set_agent_tier(tier) {
                    Ok(()) => "The assistant's tools change with its next message.".to_string(),
                    Err(e) => format!("Not changed: {e}"),
                },
                Act::Allow(d) => match session.allow_domain(&d) {
                    Ok(()) => {
                        self.assets.new_domain.clear();
                        format!("{d} may now be read once you approve it.")
                    }
                    Err(e) => format!("Not added: {e}"),
                },
                Act::Approve(d) => match session.approve_domain(&d) {
                    Ok(()) => format!("Agents may read {d}."),
                    Err(e) => format!("Not approved: {e}"),
                },
                Act::SetCap(c) => match session.set_cap_cents(c) {
                    Ok(()) => format!("Spending cap is {}.", dollars(c)),
                    Err(e) => format!("Cap not set: {e}"),
                },
                Act::Accept(id, review) => {
                    self.assets.busy.insert(id);
                    let ctx = ui.ctx().clone();
                    session.accept_fetch(id, review, self.assets.sender.clone(), move || {
                        ctx.request_repaint();
                    });
                    "Converting in the sandbox...".to_string()
                }
                Act::Reject(id) => match session.reject_fetch(id) {
                    Ok(()) => {
                        self.assets.forms.remove(&id);
                        "Download deleted.".to_string()
                    }
                    Err(e) => format!("Not rejected: {e}"),
                },
                Act::Buy(id) => match session.approve_purchase(id) {
                    Ok(p) => format!(
                        "Approved {}. The seller's page is open or copied; buy it there, then import the file.",
                        dollars(p.price_cents)
                    ),
                    Err(e) => format!("Not approved: {e}"),
                },
                Act::Decline(id) => match session.decline_purchase(id) {
                    Ok(()) => "Purchase declined.".to_string(),
                    Err(e) => format!("Not declined: {e}"),
                },
            };
        }
    }
}

fn form_ui(ui: &mut egui::Ui, id: u32, form: &mut Form, unit: ProjectUnit) {
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut form.name);
    });
    ui.horizontal(|ui| {
        ui.label("Source");
        egui::ComboBox::from_id_salt(("fidelity", id))
            .selected_text(match form.fidelity {
                Fidelity::Exact => "Manufacturer CAD (Exact)",
                _ => "Licensed library (Library)",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut form.fidelity,
                    Fidelity::Exact,
                    "Manufacturer CAD (Exact)",
                );
                ui.selectable_value(
                    &mut form.fidelity,
                    Fidelity::Library,
                    "Licensed library (Library)",
                );
            });
    });
    ui.horizontal(|ui| {
        ui.label("License");
        egui::ComboBox::from_id_salt(("class", id))
            .selected_text(class_name(form.class))
            .show_ui(ui, |ui| {
                for (class, name) in CLASSES {
                    ui.selectable_value(&mut form.class, class, name);
                }
            });
        egui::ComboBox::from_id_salt(("package", id))
            .selected_text(match form.may_package {
                Some(true) => "May go in a Scene Package",
                Some(false) => "May not be packaged",
                None => "Packaging unknown",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut form.may_package,
                    Some(true),
                    "May go in a Scene Package",
                );
                ui.selectable_value(&mut form.may_package, Some(false), "May not be packaged");
                ui.selectable_value(&mut form.may_package, None, "Packaging unknown");
            });
    });
    ui.label("Declared size, from the manufacturer (the model is scaled to it, within 2%):");
    ui.horizontal(|ui| {
        for (label, text) in [
            ("W", &mut form.width),
            ("D", &mut form.depth),
            ("H", &mut form.height),
        ] {
            ui.label(label);
            ui.add(egui::TextEdit::singleline(text).desired_width(70.0));
            if let Ok(p) = parse_length(text, InputContext::AssetSpec, unit) {
                ui.label(format_length(p.length));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Note");
        ui.text_edit_singleline(&mut form.note);
    });
}

#[cfg(test)]
mod tests {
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
        session(&app)
            .set_cap_cents(10_000)
            .unwrap_or_else(|e| panic!("{e}"));
        call(&app, "request_purchase", ask(2_500)).unwrap_or_else(|e| panic!("{e:?}"));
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

    #[test]
    fn declining_a_purchase_spends_nothing() {
        let (ctx, mut app, _) = shop_app("assets-decline");
        session(&app)
            .set_cap_cents(10_000)
            .unwrap_or_else(|e| panic!("{e}"));
        call(&app, "request_purchase", ask(2_500)).unwrap_or_else(|e| panic!("{e:?}"));
        shown(&ctx, &mut app);
        click_on(&ctx, &mut app, "Decline purchase");
        let view = session(&app).assets();
        assert_eq!(view.spent_cents, 0);
        assert!(view.purchases.is_empty());
    }

    #[test]
    fn a_domain_an_agent_tried_is_offered_and_approving_it_lets_the_agent_read() {
        let (ctx, mut app, _) = shop_app("assets-domain");
        session(&app).set_transport(Box::new(Maker));
        let args = json!({"domain": "tormach.com", "page_url": "https://tormach.com/m"});
        assert!(call(&app, "search_assets", args.clone()).is_err());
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
        let dir =
            std::env::temp_dir().join(format!("archviz-assets-box-{}-{tag}", std::process::id()));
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
    /// download: the calls sit in session.rs and in this file.
    #[test]
    fn only_the_assets_panel_decides() {
        let files = [
            ("agent_ui.rs", include_str!("agent_ui.rs")),
            ("assets_ui.rs", include_str!("assets_ui.rs")),
            ("bar_ui.rs", include_str!("bar_ui.rs")),
            ("chat_ui.rs", include_str!("chat_ui.rs")),
            ("info_ui.rs", include_str!("info_ui.rs")),
            ("main.rs", include_str!("main.rs")),
            ("review_ui.rs", include_str!("review_ui.rs")),
            ("session.rs", include_str!("session.rs")),
            ("view_ui.rs", include_str!("view_ui.rs")),
        ];
        let words = [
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
                        assert!(
                            matches!(name, "session.rs" | "assets_ui.rs"),
                            "{name}: {line}"
                        );
                    }
                }
            }
        }
        let code = include_str!("assets_ui.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or_default();
        assert_eq!(code.matches("session.approve_purchase(").count(), 1);
    }
}

#[cfg(test)]
mod tier_tests {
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
        let has = |app: &crate::App, n: &str| names(app).iter().any(|t| t == n);
        assert!(!has(&app, "search_assets") && !has(&app, "request_purchase"));
        // The control is in the panel, which is open only when something
        // waits or the user opens it.
        click_on(&ctx, &mut app, "Assets and spending");
        let _ = texts(&ctx, &mut app);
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
}
