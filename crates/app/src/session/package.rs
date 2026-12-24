//! Keeping the project's scene package up to date (T-666, DEC-250): while a
//! project is open, a thread of its own notices every commit, whoever made
//! it, and brings `scene-package` in the project folder up to date with a
//! copy of the committed document. The project is held only to make the
//! copy; commits made while an update runs are taken together by the next.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use archviz_cli::package::PackageUpdater;

use super::*;

/// The package folder, inside the project folder.
pub(crate) const PACKAGE_FOLDER: &str = "scene-package";

/// How often the committed version is looked at.
const POLL: Duration = Duration::from_millis(50);
/// How long after a failed write it is tried again without a new commit.
const RETRY: Duration = Duration::from_secs(2);

/// How the package stands against the committed document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageState {
    /// The user switched the updates off.
    Off,
    Updating,
    /// Up to date with this version.
    Current(u64),
    /// Out of date, and why the last try did not write it.
    Failed(String),
}

/// Brings a folder up to date: project folder, document, package folder.
pub(crate) type Writer = Box<dyn FnMut(&Path, &Document, &Path) -> Result<(), String> + Send>;

/// The writer of the app: one updater for as long as the project is open, so
/// a library file is checked once.
pub(super) fn writer() -> Writer {
    let mut updater = PackageUpdater::default();
    Box::new(move |project, document, folder| {
        updater
            .update(project, document, folder)
            .map(|_| ())
            .map_err(|e| e.message)
    })
}

/// The thread; dropping it waits for the update of the last commit.
pub(super) struct Exporter {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
    state: Arc<Mutex<PackageState>>,
}

impl Exporter {
    pub(super) fn start(shared: Arc<Mutex<Shared>>, dir: PathBuf, write: Writer) -> Exporter {
        let state = Arc::new(Mutex::new(PackageState::Updating));
        let (stop, stopped) = channel();
        let seen = state.clone();
        let thread = std::thread::spawn(move || run(&shared, &dir, write, &seen, &stopped));
        Exporter {
            stop: Some(stop),
            thread: Some(thread),
            state,
        }
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            // A writer that panicked has nothing left to wait for.
            let _ = thread.join();
        }
    }
}

fn run(
    shared: &Mutex<Shared>,
    dir: &Path,
    mut write: Writer,
    state: &Mutex<PackageState>,
    stopped: &Receiver<()>,
) {
    let folder = dir.join(PACKAGE_FOLDER);
    let set = |next: PackageState| {
        *state.lock().unwrap_or_else(PoisonError::into_inner) = next;
    };
    // The version last written, and the version that last failed and when.
    let mut written = None;
    let mut failed: Option<(u64, Instant)> = None;
    let mut closing = false;
    loop {
        let (on, job) = {
            let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let history = &shared.project.history;
            let version = history.version();
            let on = shared.project.auto_package();
            let due = written != Some(version)
                && failed.is_none_or(|(v, at)| closing || v != version || at.elapsed() >= RETRY);
            let job = (on && due).then(|| (version, history.document().clone()));
            (on, job)
        };
        if !on {
            (written, failed) = (None, None);
            set(PackageState::Off);
        }
        if let Some((version, document)) = job {
            // A package that could not be written stays out of date until a
            // write succeeds.
            if failed.is_none() {
                set(PackageState::Updating);
            }
            match write(dir, &document, &folder) {
                Ok(()) => {
                    (written, failed) = (Some(version), None);
                    set(PackageState::Current(version));
                }
                Err(why) => {
                    (written, failed) = (None, Some((version, Instant::now())));
                    set(PackageState::Failed(why));
                }
            }
        }
        if closing {
            break;
        }
        // Closing looks once more: a commit may have come during the write.
        closing = !matches!(stopped.recv_timeout(POLL), Err(RecvTimeoutError::Timeout));
    }
}

impl Session {
    pub fn package_folder(&self) -> PathBuf {
        self.dir.join(PACKAGE_FOLDER)
    }

    /// How the package stands now; a commit not yet noticed counts as being
    /// written.
    pub fn package_state(&self) -> PackageState {
        let (on, version) = {
            let shared = self.lock();
            (
                shared.project.auto_package(),
                shared.project.history.version(),
            )
        };
        if !on {
            return PackageState::Off;
        }
        let state = self.exporter.state.lock();
        match &*state.unwrap_or_else(PoisonError::into_inner) {
            PackageState::Off => PackageState::Updating,
            PackageState::Current(v) if *v != version => PackageState::Updating,
            state => state.clone(),
        }
    }

    pub fn auto_package(&self) -> bool {
        self.lock().project.auto_package()
    }

    /// Stores the user's choice with the project. The Export menu is the only
    /// caller; no tool reaches it.
    pub fn set_auto_package(&self, on: bool) -> Result<(), String> {
        self.lock()
            .project
            .set_auto_package(on)
            .map_err(|e| e.message)
    }
}
