//! Reading library models on worker threads (T-674): a project's models take
//! seconds to read, too long for the thread that draws the window.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

use super::{Mesh, read};

/// Files read at once at most: each holds its triangles and textures while
/// it is read.
const WORKERS: usize = 8;

/// Model files being read.
pub(super) struct Loading {
    results: Receiver<(String, Option<Mesh>)>,
    /// The content hashes not answered yet.
    wanted: BTreeSet<String>,
    total: usize,
}

/// The mesh of each file that has been read, None for one that cannot be.
pub(super) type Read = Vec<(String, Option<Arc<Mesh>>)>;

impl Loading {
    /// Starts reading the files of `hashes` from `library`.
    pub(super) fn start(library: &Path, hashes: BTreeSet<String>) -> Loading {
        // The largest first: it decides when the last one is done.
        let mut queue: Vec<String> = hashes.iter().cloned().collect();
        queue.sort_by_cached_key(|hash| {
            std::fs::metadata(library.join(format!("{}.glb", hex(hash)))).map_or(0, |m| m.len())
        });
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(WORKERS)
            .min(queue.len());
        let queue = Arc::new(Mutex::new(queue));
        let (send, results) = channel();
        for _ in 0..workers {
            let (queue, send, library) = (queue.clone(), send.clone(), library.to_path_buf());
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().unwrap_or_else(PoisonError::into_inner).pop();
                    let Some(hash) = next else { return };
                    let mesh = read(&library, hex(&hash));
                    // Nobody listens once the project is left.
                    if send.send((hash, mesh)).is_err() {
                        return;
                    }
                }
            });
        }
        Loading {
            results,
            total: hashes.len(),
            wanted: hashes,
        }
    }

    pub(super) fn wants(&self, hash: &str) -> bool {
        self.wanted.contains(hash)
    }

    /// How many files have been read, of how many.
    pub(super) fn progress(&self) -> (usize, usize) {
        (self.total - self.wanted.len(), self.total)
    }

    /// Takes what has been read into `into`; true once nothing is left.
    pub(super) fn receive(&mut self, into: &mut Read) -> bool {
        loop {
            match self.results.try_recv() {
                Ok((hash, mesh)) => {
                    self.wanted.remove(&hash);
                    into.push((hash, mesh.map(Arc::new)));
                }
                Err(TryRecvError::Empty) => return self.wanted.is_empty(),
                // A worker died: what it held cannot be read.
                Err(TryRecvError::Disconnected) => {
                    into.extend(
                        std::mem::take(&mut self.wanted)
                            .into_iter()
                            .map(|h| (h, None)),
                    );
                    return true;
                }
            }
        }
    }
}

/// The file name of a content hash.
pub(super) fn hex(hash: &str) -> &str {
    hash.strip_prefix("sha256:").unwrap_or(hash)
}
