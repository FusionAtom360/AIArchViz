//! Asset acquisition (T-504; spec 9.1, 9.6, 10.3, 10.4; Q-134).
//!
//! Three tools, all of which only ask:
//! - `search_assets` reads one page on an allowed, user-approved domain and
//!   returns cited candidates (links to STEP files on that domain and the
//!   dimensions the page prints, quoted). Every string from the page is marked
//!   untrusted. It never returns geometry or coordinates.
//! - `fetch_asset` downloads one STEP file from that domain into the
//!   project's `quarantine` folder (size limit, no redirect off the domain,
//!   file sniffed, never opened or run) and returns `pending_confirmation`.
//! - `request_purchase` records price, seller and license for the user to
//!   approve. Nothing here can check out: the user approves in the app, buys
//!   in their own browser and imports the file themselves.
//!
//! What moves a download into the library, approves a domain, sets the cap or
//! approves a purchase is a method of [`Shared`] that no tool calls: only the
//! app does. What the user decided is kept in a record of their own on this
//! machine (`record`, T-649), the library in `assets.json` beside the project
//! and the waiting downloads in `quarantine/waiting.json` (`waiting`, T-658).
//! A purchase an agent asked for waits in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use archviz_core::{
    Asset, AssetProvenance, AutoCommit, ContentHash, Fidelity, Length, LicenseClass, normalize,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::gate::{Approvals, Purchase, Refusal, StoredApprovals, tier_number};
use crate::host::Shared;
use crate::sources::SourceKind;
use crate::{CliError, ErrorCode, bad};

mod materials;
mod models;
mod register;
mod unlocked;
pub use materials::{CREDIT, LIBRARY_API, LIBRARY_DOWNLOADS, MaterialReview, PendingMaterial};
pub(crate) use materials::{FETCH_MATERIAL, SEARCH_MATERIALS, material_plan, material_schema};
pub use models::{ModelReview, PendingModel};
pub use register::{Part, download};
pub(crate) use unlocked::Plan;
pub use unlocked::Stoppable;

/// The largest download taken, in bytes (10.3's size limit).
pub const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;
/// The largest page read, in bytes.
pub(crate) const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_URL: usize = 2000;
/// Candidates a search returns, and the longest address kept, so a result
/// stays well inside the 8 KB bound of 9.8.
const MAX_CANDIDATES: usize = 10;
pub(crate) const MAX_CANDIDATE_URL: usize = 300;
const MAX_QUOTES: usize = 8;
const MAX_QUOTE_CHARS: usize = 240;
/// Downloads waiting for review at once.
const MAX_PENDING: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(60);

/// Where downloads wait for the user's review.
pub const QUARANTINE: &str = "quarantine";
/// Where accepted files go, named by content hash.
pub const LIBRARY: &str = "library";
/// The library's records.
pub const ASSETS_FILE: &str = "assets.json";

mod calls;
mod fetch;
mod found;
mod library;
mod page;
mod record;
mod waiting;

pub(crate) use calls::*;
pub use fetch::*;
pub use found::FoundApproval;
pub use library::*;
pub use page::*;
pub(crate) use record::Record;
use record::write_json;
pub use record::{record_file, user_approvals_dir};

#[cfg(test)]
mod tests;
