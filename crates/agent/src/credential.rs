//! The provider API key (spec 9.5): read from Windows Credential Manager and
//! nowhere else. The key is held in a [`Secret`], which cannot be printed.

use crate::AgentError;

/// The credential's "internet or network address" (T-306).
pub const KEY_TARGET: &str = "https://api.openai.com/v1";
/// The credential's user name.
pub const KEY_USER: &str = "AIArchViz";

/// A secret string. It has no `Display`, and `Debug` does not show it.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Self {
        Secret(value)
    }

    /// The secret itself, for the one place that sends it.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// The key stored for the app.
pub fn read_api_key() -> Result<Secret, AgentError> {
    read_generic(KEY_TARGET, KEY_USER)
}

/// The password of the generic credential `target`, if its user is `user`.
#[cfg(windows)]
pub fn read_generic(target: &str, user: &str) -> Result<Secret, AgentError> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };

    let missing = || {
        AgentError::NoKey(format!(
            "add a generic credential in Windows Credential Manager with address {target}, \
             user name {user} and your API key as the password"
        ))
    };
    let name: Vec<u16> = target.encode_utf16().chain([0]).collect();
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `name` is NUL-terminated and `found` receives one allocation,
    // freed below.
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
        return Err(missing());
    }
    // SAFETY: CredReadW succeeded, so `found` points to a credential whose
    // strings are NUL-terminated and whose blob has the stated size. All is
    // copied out before the one CredFree.
    let (owner, blob) = unsafe {
        let c = &*found;
        let owner = wide_to_string(c.UserName);
        let blob = if c.CredentialBlob.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(found.cast());
        (owner, blob)
    };
    if owner != user {
        return Err(missing());
    }
    decode(&blob).map(Secret::new).ok_or_else(missing)
}

#[cfg(not(windows))]
pub fn read_generic(_target: &str, _user: &str) -> Result<Secret, AgentError> {
    Err(AgentError::NoKey(
        "Windows Credential Manager is needed".to_string(),
    ))
}

/// # Safety
/// `p` is null or points to a NUL-terminated UTF-16 string.
#[cfg(windows)]
unsafe fn wide_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the caller guarantees a terminator, and the loop stops at it.
    unsafe {
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}

/// A password as Credential Manager's dialog or cmdkey stores it (UTF-16), or
/// as other tools do (UTF-8). A key is printable ASCII, which tells the two
/// apart.
#[cfg(windows)]
fn decode(blob: &[u8]) -> Option<String> {
    let text = if blob.len().is_multiple_of(2) && blob.iter().skip(1).step_by(2).all(|b| *b == 0) {
        blob.iter().step_by(2).map(|b| char::from(*b)).collect()
    } else {
        String::from_utf8(blob.to_vec()).ok()?
    };
    let text = text.trim();
    (!text.is_empty() && text.chars().all(|c| c.is_ascii_graphic())).then(|| text.to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_SESSION, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredWriteW,
    };

    use super::read_generic;
    use crate::AgentError;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// A throwaway credential for this logon session, removed on drop.
    struct Temporary(Vec<u16>);

    impl Temporary {
        fn write(target: &str, user: &str, blob: &[u8]) -> Self {
            let mut name = wide(target);
            let mut user = wide(user);
            let mut blob = blob.to_vec();
            // SAFETY: a zeroed CREDENTIALW is a valid value of the plain C
            // struct, and every pointer set lives through the call.
            let ok = unsafe {
                let mut c: CREDENTIALW = std::mem::zeroed();
                c.Type = CRED_TYPE_GENERIC;
                c.TargetName = name.as_mut_ptr();
                c.UserName = user.as_mut_ptr();
                c.CredentialBlob = blob.as_mut_ptr();
                c.CredentialBlobSize = blob.len() as u32;
                c.Persist = CRED_PERSIST_SESSION;
                CredWriteW(&c, 0)
            };
            assert_ne!(ok, 0, "could not write the test credential");
            Temporary(name)
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            // SAFETY: the name is a NUL-terminated string.
            unsafe { CredDeleteW(self.0.as_ptr(), CRED_TYPE_GENERIC, 0) };
        }
    }

    fn target(name: &str) -> String {
        format!("archviz-test:{name}:{}", std::process::id())
    }

    /// What Credential Manager's own dialog stores: UTF-16.
    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn reads_a_password_stored_by_the_dialog_or_as_utf8() {
        for (name, blob) in [
            ("utf16", utf16("sk-abc123")),
            ("utf8", b"sk-abc123".to_vec()),
        ] {
            let target = target(name);
            let _guard = Temporary::write(&target, "AIArchViz", &blob);
            let secret = read_generic(&target, "AIArchViz").unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(secret.expose(), "sk-abc123", "{name}");
        }
    }

    #[test]
    fn refuses_another_users_credential_an_empty_one_and_a_missing_one() {
        let other = target("other");
        let _guard = Temporary::write(&other, "someone", &utf16("sk-abc123"));
        let empty = target("empty");
        let _guard2 = Temporary::write(&empty, "AIArchViz", &[]);
        for t in [other.as_str(), empty.as_str(), "archviz-test:missing"] {
            let Err(AgentError::NoKey(why)) = read_generic(t, "AIArchViz") else {
                panic!("{t} was read");
            };
            assert!(why.contains(t), "the message says where to put it: {why}");
            assert!(!why.contains("sk-abc123"), "{why}");
        }
    }
}
