//! What the material acquisition tests stand on: a scripted transport, a new
//! project and the texture worker.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::host::Shared;
use archviz_cli::sources::{Clock, Web};
use archviz_cli::{Host, store};
use archviz_converters::TextureConfig;
use archviz_core::Uuid;
use serde_json::Value;

struct Fixed(u128);

impl Host for Fixed {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

/// Answers by URL and records every URL asked for.
#[derive(Clone, Default)]
pub struct Script {
    pages: Arc<Mutex<BTreeMap<String, Hop>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Script {
    pub fn page(&self, url: &str, content_type: &str, body: &[u8]) {
        self.pages.lock().unwrap_or_else(|e| panic!("{e}")).insert(
            url.to_string(),
            Hop {
                status: 200,
                location: None,
                content_type: content_type.to_string(),
                body: body.to_vec(),
            },
        );
    }

    pub fn redirect(&self, url: &str, to: &str) {
        self.pages.lock().unwrap_or_else(|e| panic!("{e}")).insert(
            url.to_string(),
            Hop {
                status: 302,
                location: Some(to.to_string()),
                content_type: String::new(),
                body: Vec::new(),
            },
        );
    }

    pub fn json(&self, url: &str, body: &Value) {
        self.page(url, "application/json", body.to_string().as_bytes());
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap_or_else(|e| panic!("{e}")).clone()
    }
}

impl Transport for Script {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Hop, FetchError> {
        self.asked
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .push(url.to_string());
        let hop = self
            .pages
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .get(url)
            .cloned()
            .ok_or_else(|| FetchError::Network("no such page".to_string()))?;
        if hop.body.len() > max_bytes {
            return Err(FetchError::TooLarge);
        }
        Ok(hop)
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(self.clone())
    }
}

/// A clock that only moves when slept on or told to, so the rate limit and
/// the cache age are tested without waiting.
#[derive(Clone, Default)]
pub struct Time {
    now: Arc<Mutex<Duration>>,
    slept: Arc<Mutex<Vec<Duration>>>,
}

impl Time {
    pub fn advance(&self, by: Duration) {
        *self.now.lock().unwrap_or_else(|e| panic!("{e}")) += by;
    }

    pub fn slept(&self) -> Vec<Duration> {
        self.slept.lock().unwrap_or_else(|e| panic!("{e}")).clone()
    }
}

impl Clock for Time {
    fn now(&self) -> Duration {
        *self.now.lock().unwrap_or_else(|e| panic!("{e}"))
    }

    fn sleep(&self, wait: Duration) {
        self.slept
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .push(wait);
        self.advance(wait);
    }
}

/// A host that keeps the user's approvals in this folder (T-649).
pub struct Kept(pub PathBuf);

impl archviz_cli::Host for Kept {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        Uuid::from_bytes([3; 16])
    }
    fn approvals_dir(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }
}

pub fn fresh(name: &str) -> (PathBuf, PathBuf, Shared, Script) {
    let root = std::env::temp_dir().join(format!(
        "archviz-acquire-material-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("{e}"));
    let dir = root.join("project");
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let script = Script::default();
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let mut shared = Shared::new(project, Box::new(Kept(root.join("records"))));
    shared.transport = Box::new(script.clone());
    shared.web = Web::with_clock(Arc::new(Time::default()));
    (root, dir, shared, script)
}

pub fn approve(shared: &mut Shared, domain: &str) {
    shared
        .allow_domain(domain)
        .unwrap_or_else(|e| panic!("{}", e.message));
    shared
        .approve_domain(domain)
        .unwrap_or_else(|e| panic!("{}", e.message));
}

/// The worker `cargo test` builds beside the test binaries' folder.
pub fn worker() -> TextureConfig {
    let mut config = TextureConfig::discover();
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
    config.worker = exe
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| panic!("no target folder"))
        .join("archviz-texture-worker.exe");
    config
}
