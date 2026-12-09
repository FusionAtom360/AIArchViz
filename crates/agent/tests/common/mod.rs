//! Helpers shared by the agent tests.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use archviz_cli::host::Shared;
use archviz_cli::{Host, store};
use archviz_core::{Uuid, ViewContext};
use archviz_eval::Scene;

/// A fixed clock and counted ids.
struct TestHost(u8);

impl Host for TestHost {
    fn now_ms(&mut self) -> i64 {
        0
    }

    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes([self.0; 16])
    }
}

/// A fresh, empty folder under the system temp directory.
pub fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-agent-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// A project holding the evaluation scene `scene`, as the app would hold it,
/// with the user looking through `view`.
pub fn project(dir: &Path, scene: &str, view: Option<ViewContext>) -> Arc<Mutex<Shared>> {
    let scene = Scene::named(scene).unwrap_or_else(|e| panic!("{e:?}"));
    store::create(dir, scene.history.document()).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(dir).unwrap_or_else(|e| panic!("{e:?}"));
    let mut shared = Shared::new(project, Box::new(TestHost(0)));
    shared.view = view;
    Arc::new(Mutex::new(shared))
}

/// Every byte of every file under `dir`, as lossy text.
pub fn all_files(dir: &Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        if path.is_dir() {
            out.push_str(&all_files(&path));
        } else {
            // A file held under an exclusive lock cannot be read.
            out.push_str(&String::from_utf8_lossy(
                &std::fs::read(&path).unwrap_or_default(),
            ));
        }
    }
    out
}
