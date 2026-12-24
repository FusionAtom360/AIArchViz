//! A tool's network work, apart from the project (T-652; spec 9.1, 9.6). A
//! tool that uses the network is made of three parts: the plan, made with the
//! project locked; the work, which uses only what the plan copied; and the
//! finish, with the project locked again, which records what came.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use serde_json::Value;

use super::{FetchError, Hop, Transport};
use crate::CliError;
use crate::gate::Approvals;
use crate::host::Shared;
use crate::sources::{Turn, Web};

/// How often a request in flight is asked whether it is still wanted.
const POLL: Duration = Duration::from_millis(20);

/// Records what the work gave, with the project locked.
pub(crate) type Finish = Box<dyn FnOnce(&mut Shared) -> Result<Value, CliError>>;
type Work = Box<dyn FnOnce(&mut dyn Transport, &Approvals, &Web) -> Finish>;

/// The turn a download holds, and the hosts it needs approved.
pub(crate) struct Download {
    pub(crate) turn: Turn,
    pub(crate) hosts: Vec<String>,
}

/// What a network tool is to do once the project is unlocked.
pub(crate) enum Plan {
    /// Nothing to fetch.
    Ready(Value),
    Fetch {
        download: Option<Download>,
        work: Work,
    },
}

impl Plan {
    pub(crate) fn search(
        work: impl FnOnce(&mut dyn Transport, &Approvals, &Web) -> Finish + 'static,
    ) -> Plan {
        Plan::Fetch {
            download: None,
            work: Box::new(work),
        }
    }

    pub(crate) fn download(
        turn: Turn,
        hosts: Vec<String>,
        work: impl FnOnce(&mut dyn Transport, &Approvals, &Web) -> Finish + 'static,
    ) -> Plan {
        Plan::Fetch {
            download: Some(Download { turn, hosts }),
            work: Box::new(work),
        }
    }

    /// All three parts at once, for a caller that has the project to itself.
    pub(crate) fn run(self, shared: &mut Shared) -> Result<Value, CliError> {
        match self {
            Plan::Ready(value) => Ok(value),
            Plan::Fetch { download, work } => {
                let mut transport = shared.transport.fork();
                let finish = work(&mut *transport, &shared.approvals, &shared.web);
                let out = finish(shared);
                drop(download);
                out
            }
        }
    }
}

/// Whether a request is still wanted, and why not.
pub(crate) type Wanted = Box<dyn Fn() -> Option<&'static str> + Send + Sync>;

/// A transport for a download: a request is given up as soon as the user
/// stops the download or it is no longer wanted. The request itself is left
/// to end on its own thread, and its reply is dropped; nothing there writes.
pub struct Stoppable {
    inner: Box<dyn Transport>,
    stop: Arc<AtomicBool>,
    wanted: Arc<Wanted>,
}

impl Stoppable {
    /// `inner`, given up when `turn`'s download is stopped.
    pub fn new(inner: Box<dyn Transport>, turn: &Turn) -> Stoppable {
        Stoppable::while_wanted(inner, turn, Box::new(|| None))
    }

    pub(crate) fn while_wanted(
        inner: Box<dyn Transport>,
        turn: &Turn,
        wanted: Wanted,
    ) -> Stoppable {
        Stoppable {
            inner,
            stop: turn.flag(),
            wanted: Arc::new(wanted),
        }
    }

    fn given_up(&self) -> Result<(), FetchError> {
        if self.stop.load(Ordering::SeqCst) {
            return Err(FetchError::Abandoned("the download was stopped"));
        }
        (self.wanted)().map_or(Ok(()), |why| Err(FetchError::Abandoned(why)))
    }
}

impl Transport for Stoppable {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Hop, FetchError> {
        self.given_up()?;
        let mut inner = self.inner.fork();
        let url = url.to_string();
        let (send, reply) = channel();
        std::thread::spawn(move || {
            // No one listens once the request is given up.
            let _ = send.send(inner.get(&url, max_bytes));
        });
        loop {
            match reply.recv_timeout(POLL) {
                Ok(hop) => {
                    self.given_up()?;
                    return hop;
                }
                Err(RecvTimeoutError::Timeout) => self.given_up()?,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(FetchError::Network("the request ended".to_string()));
                }
            }
        }
    }

    // The same stop and the same question: a fork is part of this download.
    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Stoppable {
            inner: self.inner.fork(),
            stop: Arc::clone(&self.stop),
            wanted: Arc::clone(&self.wanted),
        })
    }
}
