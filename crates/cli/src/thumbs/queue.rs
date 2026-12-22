//! Thumbnails drawn on their own thread, so a view never waits for one.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};

use super::{Thumbnail, ThumbnailRequest, Thumbnails, placeholder};

/// Finished images held for the view; the drawing waits while it is full.
const MAX_WAITING: usize = 64;

/// Requests in, images out. Both calls return at once. Dropping the queue
/// drops what is not yet drawn, without waiting for the thread.
pub struct ThumbnailQueue {
    requests: Sender<(u64, ThumbnailRequest)>,
    done: Receiver<(u64, Thumbnail)>,
    stop: Arc<AtomicBool>,
    pending: usize,
}

impl ThumbnailQueue {
    pub fn new(thumbnails: Thumbnails) -> ThumbnailQueue {
        let (requests, work) = channel::<(u64, ThumbnailRequest)>();
        let (send, done): (SyncSender<(u64, Thumbnail)>, _) = sync_channel(MAX_WAITING);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        // A thread that cannot be spawned drops `work`, and then `submit`
        // answers false.
        let _ = std::thread::Builder::new()
            .name("thumbnails".to_string())
            .spawn(move || {
                for (ticket, request) in work {
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    let drawn = catch_unwind(AssertUnwindSafe(|| thumbnails.thumbnail(&request)));
                    let thumbnail = drawn.unwrap_or_else(|_| {
                        placeholder(&request, "the thumbnail could not be drawn".to_string())
                    });
                    if send.send((ticket, thumbnail)).is_err() {
                        break;
                    }
                }
            });
        ThumbnailQueue {
            requests,
            done,
            stop,
            pending: 0,
        }
    }

    /// Asks for a thumbnail; `ticket` comes back with it. False if the
    /// drawing thread is gone, and then nothing will come back.
    pub fn submit(&mut self, ticket: u64, request: ThumbnailRequest) -> bool {
        let sent = self.requests.send((ticket, request)).is_ok();
        if sent {
            self.pending += 1;
        }
        sent
    }

    /// The next finished thumbnail, if one is ready.
    pub fn try_next(&mut self) -> Option<(u64, Thumbnail)> {
        let next = self.done.try_recv().ok()?;
        self.pending = self.pending.saturating_sub(1);
        Some(next)
    }

    /// How many were asked for and not yet taken.
    pub fn pending(&self) -> usize {
        self.pending
    }
}

impl Drop for ThumbnailQueue {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
