//! The Windows job object and AppContainer.

use super::{
    Isolation, IsolationPolicy, Outcome, RunReport, RunSpec, SandboxError, TAIL_BYTES, command_line,
};
use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, FALSE, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, LocalFree,
    SetHandleInformation, TRUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT,
    SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, FreeSid, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
    SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_UILIMIT_DESKTOP,
    JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

pub(super) const GENERIC_READ: u32 = 0x8000_0000;
pub(super) const GENERIC_WRITE: u32 = 0x4000_0000;
pub(super) const GENERIC_ALL: u32 = 0x1000_0000;
pub(super) const WAIT_TIMEOUT: u32 = 0x102;
/// `HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)`.
pub(super) const ALREADY_EXISTS: i32 = 0x8007_00B7_u32 as i32;
pub(super) const CONTAINER_NAME: &str = "ArchVizConverter";

pub(super) fn setup(what: &str) -> SandboxError {
    SandboxError::Setup(what.to_string())
}

pub(super) fn win32(what: &str) -> SandboxError {
    let code = std::io::Error::last_os_error();
    SandboxError::Setup(format!("{what}: {code}"))
}

pub(super) fn wide(s: &OsStr) -> Result<Vec<u16>, SandboxError> {
    let mut v: Vec<u16> = s.encode_wide().collect();
    if v.contains(&0) {
        return Err(setup("a path or argument contains a NUL"));
    }
    v.push(0);
    Ok(v)
}

/// A handle closed on drop.
pub(super) struct Owned(pub(super) HANDLE);

impl Owned {
    pub(super) fn get(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: the handle is owned by this value and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// An AppContainer SID, freed on drop.
pub(super) struct ContainerSid(pub(super) PSID);

impl Drop for ContainerSid {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the SID came from CreateAppContainerProfile or
            // DeriveAppContainerSidFromAppContainerName, which FreeSid frees.
            unsafe { FreeSid(self.0) };
        }
    }
}

pub(super) fn run(spec: &RunSpec) -> Result<RunReport, SandboxError> {
    match spec.policy {
        IsolationPolicy::JobOnly => launch(spec, None),
        IsolationPolicy::AppContainerOnly => contained(spec),
        IsolationPolicy::AppContainerOrJobOnly => contained(spec).or_else(|_| launch(spec, None)),
    }
}

pub(super) fn contained(spec: &RunSpec) -> Result<RunReport, SandboxError> {
    let sid = container_sid()?;
    make_package_folders(spec)?;
    grant_work_dir(&spec.work_dir, &sid)?;
    launch(spec, Some(&sid))
}

mod container;
mod files;
mod job;

use container::{container_sid, grant_work_dir, make_package_folders};
use files::{environment_block, open_file, open_stream, size_u32};
use job::launch;
