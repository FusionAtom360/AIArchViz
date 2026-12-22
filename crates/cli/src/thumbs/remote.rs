//! The bytes of a search result's preview image (T-570; used by T-574), under
//! the same per-domain approval as a download (9.6). The bytes are data: they
//! are drawn through [`super::Subject::Preview`] and cached under their own
//! hash, never under a name from the other side.

use crate::acquire::{fetch_confined, target};
use crate::host::Shared;
use crate::{CliError, ErrorCode};

/// The largest preview image fetched or drawn, in bytes.
pub const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;

/// One preview image from `domain`, which the user must have approved.
pub fn fetch_preview(shared: &mut Shared, domain: &str, url: &str) -> Result<Vec<u8>, CliError> {
    if let Err(refusal) = shared.approvals.check_fetch(domain) {
        shared.approvals.note_request(domain);
        return Err(CliError::new(ErrorCode::Blocked, refusal.to_string()));
    }
    let url = target(url, domain)?;
    let reply = fetch_confined(&mut *shared.transport, domain, &url, MAX_PREVIEW_BYTES)?;
    Ok(reply.body)
}
