//! The bytes of a search result's preview image (T-570; used by T-574), under
//! the same per-domain approval as a download (9.6). The bytes are data: they
//! are drawn through [`super::Subject::Preview`] and cached under their own
//! hash, never under a name from the other side.

use crate::CliError;
use crate::host::Shared;
use crate::sources::Net;

/// The largest preview image fetched or drawn, in bytes.
pub const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;

/// One preview image from `domain`, which the user must have approved, under
/// the sources' rate limit and cache (T-574).
pub fn fetch_preview(shared: &mut Shared, domain: &str, url: &str) -> Result<Vec<u8>, CliError> {
    let mut net = Net::new(&mut *shared.transport, &shared.approvals, &shared.web);
    let reply = net.get(&[domain], url, MAX_PREVIEW_BYTES, true);
    let wanted = std::mem::take(&mut net.wanted);
    shared.note_wanted(wanted.iter().map(String::as_str));
    Ok(reply?.body.to_vec())
}
