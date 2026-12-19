//! The AppContainer profile and the grants on the work directory.

use super::*;

/// Windows moves TEMP, TMP and LOCALAPPDATA of a container process to
/// `%LOCALAPPDATA%\Packages\<name>\AC` (and `\Temp`), taking LOCALAPPDATA
/// from the environment the caller passed. Programs such as FreeCAD fail
/// to start when that temp folder is missing, so make it, but only inside
/// the work directory (before the grant, so the container inherits access).
pub(super) fn make_package_folders(spec: &RunSpec) -> Result<(), SandboxError> {
    let Some((_, local)) = spec
        .env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("LOCALAPPDATA"))
    else {
        return Ok(());
    };
    let ac = Path::new(local)
        .join("Packages")
        .join(CONTAINER_NAME.to_lowercase())
        .join("AC");
    if !ac.starts_with(&spec.work_dir) {
        return Ok(());
    }
    for folder in ["Temp", "INetCache", "INetCookies", "INetHistory"] {
        std::fs::create_dir_all(ac.join(folder))
            .map_err(|e| setup(&format!("making the container folders: {e}")))?;
    }
    Ok(())
}

/// The SID of this program's AppContainer, created on first use.
pub(super) fn container_sid() -> Result<ContainerSid, SandboxError> {
    // Two threads creating the profile at once can fail, so one at a time.
    static CREATING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one_at_a_time = CREATING.lock().unwrap_or_else(|e| e.into_inner());
    let name = wide(OsStr::new(CONTAINER_NAME))?;
    let text = wide(OsStr::new("ArchViz converters"))?;
    let mut sid: PSID = null_mut();
    // SAFETY: the strings are NUL-terminated and outlive the calls; `sid`
    // is a valid out pointer; no capabilities are passed.
    let hr = unsafe {
        CreateAppContainerProfile(
            name.as_ptr(),
            text.as_ptr(),
            text.as_ptr(),
            null(),
            0,
            &mut sid,
        )
    };
    if hr == ALREADY_EXISTS {
        // SAFETY: as above.
        let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
        if hr < 0 || sid.is_null() {
            return Err(setup(&format!(
                "deriving the AppContainer SID failed ({hr:#x})"
            )));
        }
    } else if hr < 0 || sid.is_null() {
        return Err(setup(&format!(
            "creating the AppContainer failed ({hr:#x})"
        )));
    }
    Ok(ContainerSid(sid))
}

/// Adds full control of `dir` and everything made in it for the container.
pub(super) fn grant_work_dir(dir: &Path, sid: &ContainerSid) -> Result<(), SandboxError> {
    let path = wide(dir.as_os_str())?;
    let mut old: *mut ACL = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `path` is NUL-terminated; the out pointers are valid.
    let status = unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut old,
            null_mut(),
            &mut descriptor,
        )
    };
    if status != 0 {
        return Err(setup(&format!(
            "reading the work directory ACL failed ({status})"
        )));
    }
    let access = EXPLICIT_ACCESS_W {
        grfAccessPermissions: GENERIC_ALL,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.0.cast(),
        },
    };
    let mut new_acl: *mut ACL = null_mut();
    // SAFETY: one valid entry; `old` came from the call above.
    let status = unsafe { SetEntriesInAclW(1, &access, old, &mut new_acl) };
    let result = if status != 0 {
        Err(setup(&format!(
            "building the work directory ACL failed ({status})"
        )))
    } else {
        // SAFETY: `path` and `new_acl` are valid.
        let status = unsafe {
            SetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                new_acl,
                null(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(setup(&format!(
                "setting the work directory ACL failed ({status})"
            )))
        }
    };
    // SAFETY: both were allocated by the calls above and are freed once.
    unsafe {
        if !new_acl.is_null() {
            LocalFree(new_acl.cast());
        }
        LocalFree(descriptor);
    }
    result
}
