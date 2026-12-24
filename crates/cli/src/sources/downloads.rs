//! The one download that may run (T-652): the assistant's tools and the
//! Online tab take the same turn, and the user can stop it. It is kept with
//! the rate limit and the cache, which both already share.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::Web;
use crate::{CliError, ErrorCode};

/// Who is downloading, if anyone.
#[derive(Default)]
pub(super) struct Downloads(Mutex<Option<Running>>);

struct Running {
    from: String,
    stop: Arc<AtomicBool>,
}

/// The turn to download. Dropping it lets the next one start.
pub struct Turn {
    downloads: Arc<Downloads>,
    stop: Arc<AtomicBool>,
}

impl Turn {
    /// Whether the user stopped this download.
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// The flag [`stopped`](Self::stopped) reads.
    pub(crate) fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *self
            .downloads
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Web {
    /// Takes the turn to download from `from`, or refuses: one at a time.
    pub fn start_download(&self, from: &str) -> Result<Turn, CliError> {
        let mut running = self
            .downloads
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(other) = running.as_ref() {
            return Err(CliError::new(
                ErrorCode::CommandFailed,
                format!(
                    "another download is running (from {}); try again when it has ended",
                    other.from
                ),
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        *running = Some(Running {
            from: from.to_string(),
            stop: Arc::clone(&stop),
        });
        Ok(Turn {
            downloads: Arc::clone(&self.downloads),
            stop,
        })
    }

    /// Where the running download is from.
    pub fn downloading(&self) -> Option<String> {
        let running = self
            .downloads
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        running.as_ref().map(|r| r.from.clone())
    }

    /// The user's stop of the running download: nothing of it is kept.
    pub fn stop_download(&self) {
        let running = self
            .downloads
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(r) = running.as_ref() {
            r.stop.store(true, Ordering::SeqCst);
        }
    }
}
