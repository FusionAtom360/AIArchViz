//! Opening the output files and the environment block.

use super::*;

/// `open_file`, tried again for a moment while another program (a virus
/// scanner, an indexer) has the file open.
pub(super) fn open_stream(path: &Path, write: bool) -> Result<Owned, SandboxError> {
    let mut tries = 0;
    loop {
        match open_file(path, write) {
            Err(SandboxError::Setup(m)) if tries < 100 && m.contains("os error 32") => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

pub(super) fn open_file(path: &Path, write: bool) -> Result<Owned, SandboxError> {
    let name = wide(path.as_os_str())?;
    let inherit = SECURITY_ATTRIBUTES {
        nLength: size_u32::<SECURITY_ATTRIBUTES>(),
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: TRUE,
    };
    // SAFETY: `name` is NUL-terminated and `inherit` is valid for the call.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            if write { GENERIC_WRITE } else { GENERIC_READ },
            if write {
                FILE_SHARE_READ
            } else {
                FILE_SHARE_READ | FILE_SHARE_WRITE
            },
            &inherit,
            if write { CREATE_ALWAYS } else { OPEN_EXISTING },
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(win32("opening a standard stream"));
    }
    Ok(Owned(handle))
}

pub(super) fn size_u32<T>() -> u32 {
    u32::try_from(std::mem::size_of::<T>()).unwrap_or(u32::MAX)
}

/// `KEY=VALUE\0` entries sorted by key, ended by an empty entry.
pub(super) fn environment_block(env: &[(String, String)]) -> Result<Vec<u16>, SandboxError> {
    let mut entries: Vec<&(String, String)> = env.iter().collect();
    entries.sort_by_key(|(k, _)| k.to_uppercase());
    let mut block: Vec<u16> = Vec::new();
    for (key, value) in entries {
        if key.is_empty() || key.contains('=') {
            return Err(setup("an environment name is empty or contains ="));
        }
        let entry: Vec<u16> = format!("{key}={value}").encode_utf16().collect();
        if entry.contains(&0) {
            return Err(setup("an environment entry contains a NUL"));
        }
        block.extend(entry);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}
