//! How every source reads the web (T-574; spec 9.6): each address, and each
//! redirect hop, must be on a host the source declares and the user
//! approved; a host is asked at most once a second; an answer is kept 24
//! hours and says how old it is. Nothing here writes a file.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::SourceError;
use super::downloads::Downloads;
use crate::acquire::{FetchError, Hop, Transport, resolve, target};
use crate::gate::Approvals;

/// The least time between two requests to one host.
pub const PER_HOST: Duration = Duration::from_secs(1);
/// How long an answer is used again.
pub const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// The most the cache holds; the oldest answers go first.
const MAX_CACHED_BYTES: usize = 64 * 1024 * 1024;
const MAX_REDIRECTS: usize = 4;

/// The time the rate limit and the cache age go by.
pub trait Clock: Send + Sync {
    /// Time since some fixed moment.
    fn now(&self) -> Duration;
    fn sleep(&self, wait: Duration);
}

struct Real(Instant);

impl Clock for Real {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    fn sleep(&self, wait: Duration) {
        std::thread::sleep(wait);
    }
}

struct Kept {
    at: Duration,
    content_type: String,
    body: Arc<[u8]>,
}

/// The rate limit and the cache, shared by the agent's tools and the Online
/// tab.
#[derive(Clone)]
pub struct Web {
    clock: Arc<dyn Clock>,
    state: Arc<Mutex<State>>,
    pub(super) downloads: Arc<Downloads>,
}

#[derive(Default)]
struct State {
    /// The earliest time each host may be asked again.
    next: BTreeMap<String, Duration>,
    cache: BTreeMap<String, Kept>,
}

impl Default for Web {
    fn default() -> Self {
        Web::with_clock(Arc::new(Real(Instant::now())))
    }
}

impl Web {
    pub fn with_clock(clock: Arc<dyn Clock>) -> Web {
        Web {
            clock,
            state: Arc::default(),
            downloads: Arc::default(),
        }
    }

    /// Waits for this host's turn. The wait is made outside the lock.
    fn turn(&self, host: &str) {
        let wait = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let now = self.clock.now();
            let at = state.next.get(host).copied().map_or(now, |t| t.max(now));
            state.next.insert(host.to_string(), at + PER_HOST);
            at.saturating_sub(now)
        };
        if !wait.is_zero() {
            self.clock.sleep(wait);
        }
    }

    fn cached(&self, url: &str) -> Option<Reply> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = state.cache.get(url)?;
        let age = self.clock.now().saturating_sub(kept.at);
        (age < CACHE_FOR).then(|| Reply {
            content_type: kept.content_type.clone(),
            body: kept.body.clone(),
            age,
        })
    }

    fn keep(&self, url: &str, reply: &Reply) {
        if reply.body.len() > MAX_CACHED_BYTES / 4 {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.cache.insert(
            url.to_string(),
            Kept {
                at: self.clock.now(),
                content_type: reply.content_type.clone(),
                body: reply.body.clone(),
            },
        );
        while state.cache.values().map(|k| k.body.len()).sum::<usize>() > MAX_CACHED_BYTES {
            let Some(oldest) = state
                .cache
                .iter()
                .min_by_key(|(_, k)| k.at)
                .map(|(url, _)| url.clone())
            else {
                break;
            };
            state.cache.remove(&oldest);
        }
    }

    /// Drops a kept answer that turned out to be unreadable.
    pub(crate) fn forget(&self, url: &str) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.cache.remove(url);
    }
}

/// One accepted answer.
#[derive(Debug, Clone)]
pub struct Reply {
    pub content_type: String,
    pub body: Arc<[u8]>,
    /// How long ago it was fetched; zero when it was fetched now.
    pub age: Duration,
}

/// One caller's way to the web: its transport, the user's approvals and the
/// shared rate limit and cache.
pub struct Net<'a> {
    transport: &'a mut dyn Transport,
    approvals: &'a Approvals,
    web: &'a Web,
    /// Hosts a request was refused for: the app offers their approval.
    pub wanted: BTreeSet<String>,
    /// The oldest cached answer used.
    pub oldest: Duration,
}

impl<'a> Net<'a> {
    pub fn new(
        transport: &'a mut dyn Transport,
        approvals: &'a Approvals,
        web: &'a Web,
    ) -> Net<'a> {
        Net {
            transport,
            approvals,
            web,
            wanted: BTreeSet::new(),
            oldest: Duration::ZERO,
        }
    }

    /// Refuses, and notes, the first of `hosts` the user has not approved.
    pub fn check(&mut self, hosts: &[&str]) -> Result<(), SourceError> {
        let mut refused = None;
        for host in hosts {
            if self.approvals.check_fetch(host).is_err() {
                self.wanted.insert((*host).to_string());
                refused.get_or_insert_with(|| (*host).to_string());
            }
        }
        refused.map_or(Ok(()), |host| Err(SourceError::NotApproved(host)))
    }

    /// The host of `hosts` that `url` is on, approved, and the address.
    fn admit(&mut self, hosts: &[&str], url: &str) -> Result<(String, String), SourceError> {
        let (host, url) = hosts
            .iter()
            .find_map(|h| target(url, h).ok().map(|u| (h.to_string(), u)))
            .ok_or_else(|| {
                SourceError::Offline(FetchError::NotAllowed(
                    "the address is not on the source's domains".to_string(),
                ))
            })?;
        self.check(&[&host])?;
        Ok((host, url))
    }

    /// One GET of at most `max` bytes. `cached` answers are kept 24 hours; a
    /// download is not.
    pub fn get(
        &mut self,
        hosts: &[&str],
        url: &str,
        max: usize,
        cached: bool,
    ) -> Result<Reply, SourceError> {
        let (mut host, mut at) = self.admit(hosts, url)?;
        let first = at.clone();
        if cached && let Some(reply) = self.web.cached(&first) {
            self.oldest = self.oldest.max(reply.age);
            return Ok(reply);
        }
        for _ in 0..=MAX_REDIRECTS {
            self.web.turn(&host);
            let Hop {
                status,
                location,
                content_type,
                body,
            } = self.transport.get(&at, max).map_err(SourceError::Offline)?;
            match status {
                200 => {
                    let reply = Reply {
                        content_type,
                        body: body.into(),
                        age: Duration::ZERO,
                    };
                    if cached {
                        self.web.keep(&first, &reply);
                    }
                    return Ok(reply);
                }
                301 | 302 | 303 | 307 | 308 => {
                    let to = location.ok_or(SourceError::Offline(FetchError::Status(status)))?;
                    (host, at) = self.admit(hosts, &resolve(&at, &to))?;
                }
                other => return Err(SourceError::Offline(FetchError::Status(other))),
            }
        }
        Err(SourceError::Offline(FetchError::TooManyRedirects))
    }

    /// A JSON answer, kept only if it parses.
    pub fn json(
        &mut self,
        host: &str,
        url: &str,
        max: usize,
    ) -> Result<serde_json::Value, SourceError> {
        let reply = self.get(&[host], url, max, true)?;
        serde_json::from_slice(&reply.body).map_err(|_| {
            self.web.forget(url);
            SourceError::Malformed("the reply is not JSON".to_string())
        })
    }
}
