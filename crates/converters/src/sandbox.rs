//! Confined child processes (spec 10.5, DEC-45; Q-133 4).
//!
//! A converter parses untrusted files, so each run gets:
//! - a fresh work directory it may write to, and no other write access;
//! - no network, by running the child in a Windows AppContainer that holds no
//!   capabilities (`Isolation::AppContainer`). If the AppContainer cannot be
//!   set up, the policy `AppContainerOrJobOnly` falls back to
//!   `Isolation::JobOnly`, which does NOT block the network, and the report
//!   says so (a known limit recorded in DECISIONS.md);
//! - a Windows job object with a wall-clock limit, a memory limit, an active
//!   process limit and kill-on-close, so a hung or runaway tool and every
//!   process it started end with the run;
//! - an environment of only the variables the caller lists, and standard
//!   input closed.
//!
//! Arguments are a fixed list, never a shell string.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// Limits of one run.
#[derive(Debug, Clone)]
pub struct Limits {
    /// The run is killed after this long.
    pub wall_time: Duration,
    /// The most memory all processes of the run may commit together.
    pub memory_bytes: u64,
    /// The most processes alive at once.
    pub max_processes: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            wall_time: Duration::from_secs(300),
            memory_bytes: 4 * 1024 * 1024 * 1024,
            max_processes: 8,
        }
    }
}

/// How hard to isolate a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolationPolicy {
    /// An AppContainer, or the job object alone when it cannot be set up.
    AppContainerOrJobOnly,
    /// An AppContainer, or fail.
    AppContainerOnly,
    /// The job object alone (the network is not blocked).
    JobOnly,
}

/// The isolation a run actually had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    /// No network, writes only inside the work directory.
    AppContainer,
    /// Limits only. The network is not blocked.
    JobOnly,
}

/// One run: a program, its arguments and where it runs.
#[derive(Debug, Clone)]
pub struct RunSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// An existing directory the child may write to. It is the child's
    /// current directory.
    pub work_dir: PathBuf,
    /// The child's whole environment.
    pub env: Vec<(String, String)>,
    pub limits: Limits,
    pub policy: IsolationPolicy,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Exited(u32),
    /// The wall-clock limit passed and the run was killed.
    TimedOut,
}

/// What a run left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub outcome: Outcome,
    pub isolation: Isolation,
    /// The last 16 KiB of standard output, lossily decoded.
    pub stdout: String,
    /// The last 16 KiB of standard error, lossily decoded.
    pub stderr: String,
}

/// Why a run could not be made at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    /// Confinement is only implemented for Windows.
    Unsupported,
    /// A step of setting the run up failed.
    Setup(String),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SandboxError::Unsupported => f.write_str("confined runs need Windows"),
            SandboxError::Setup(what) => write!(f, "could not set up the run: {what}"),
        }
    }
}

impl std::error::Error for SandboxError {}

/// Run `spec` and wait for it, at most `spec.limits.wall_time`.
pub fn run_confined(spec: &RunSpec) -> Result<RunReport, SandboxError> {
    #[cfg(windows)]
    {
        windows::run(spec)
    }
    #[cfg(not(windows))]
    {
        let _ = spec;
        Err(SandboxError::Unsupported)
    }
}

/// The last `TAIL_BYTES` of a captured stream.
#[cfg_attr(not(windows), allow(dead_code))]
const TAIL_BYTES: usize = 16 * 1024;

/// A command line for `CreateProcessW`: each argument quoted so that
/// `CommandLineToArgvW` reads it back unchanged.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_line(program: &str, args: &[String]) -> String {
    let mut line = quote(program);
    for arg in args {
        line.push(' ');
        line.push_str(&quote(arg));
    }
    line
}

#[cfg_attr(not(windows), allow(dead_code))]
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

#[cfg(windows)]
mod windows {
    use super::{
        Isolation, IsolationPolicy, Outcome, RunReport, RunSpec, SandboxError, TAIL_BYTES,
        command_line,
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
        EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE,
        SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID,
        TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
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
        JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES,
        JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS,
        JOB_OBJECT_UILIMIT_WRITECLIPBOARD, JOBOBJECT_BASIC_UI_RESTRICTIONS,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
        JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
        InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
        WaitForSingleObject,
    };

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const GENERIC_ALL: u32 = 0x1000_0000;
    const WAIT_TIMEOUT: u32 = 0x102;
    /// `HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)`.
    const ALREADY_EXISTS: i32 = 0x8007_00B7_u32 as i32;
    const CONTAINER_NAME: &str = "ArchVizConverter";

    fn setup(what: &str) -> SandboxError {
        SandboxError::Setup(what.to_string())
    }

    fn win32(what: &str) -> SandboxError {
        let code = std::io::Error::last_os_error();
        SandboxError::Setup(format!("{what}: {code}"))
    }

    fn wide(s: &OsStr) -> Result<Vec<u16>, SandboxError> {
        let mut v: Vec<u16> = s.encode_wide().collect();
        if v.contains(&0) {
            return Err(setup("a path or argument contains a NUL"));
        }
        v.push(0);
        Ok(v)
    }

    /// A handle closed on drop.
    struct Owned(HANDLE);

    impl Owned {
        fn get(&self) -> HANDLE {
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
    struct ContainerSid(PSID);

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
            IsolationPolicy::AppContainerOrJobOnly => {
                contained(spec).or_else(|_| launch(spec, None))
            }
        }
    }

    fn contained(spec: &RunSpec) -> Result<RunReport, SandboxError> {
        let sid = container_sid()?;
        make_package_folders(spec)?;
        grant_work_dir(&spec.work_dir, &sid)?;
        launch(spec, Some(&sid))
    }

    /// Windows moves TEMP, TMP and LOCALAPPDATA of a container process to
    /// `%LOCALAPPDATA%\Packages\<name>\AC` (and `\Temp`), taking LOCALAPPDATA
    /// from the environment the caller passed. Programs such as FreeCAD fail
    /// to start when that temp folder is missing, so make it, but only inside
    /// the work directory (before the grant, so the container inherits access).
    fn make_package_folders(spec: &RunSpec) -> Result<(), SandboxError> {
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
    fn container_sid() -> Result<ContainerSid, SandboxError> {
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
    fn grant_work_dir(dir: &Path, sid: &ContainerSid) -> Result<(), SandboxError> {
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

    /// `open_file`, tried again for a moment while another program (a virus
    /// scanner, an indexer) has the file open.
    fn open_stream(path: &Path, write: bool) -> Result<Owned, SandboxError> {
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

    fn open_file(path: &Path, write: bool) -> Result<Owned, SandboxError> {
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

    fn size_u32<T>() -> u32 {
        u32::try_from(std::mem::size_of::<T>()).unwrap_or(u32::MAX)
    }

    /// `KEY=VALUE\0` entries sorted by key, ended by an empty entry.
    fn environment_block(env: &[(String, String)]) -> Result<Vec<u16>, SandboxError> {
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

    fn make_job(spec: &RunSpec) -> Result<Owned, SandboxError> {
        // SAFETY: an unnamed job with default security.
        let job = Owned(unsafe { CreateJobObjectW(null(), null()) });
        if job.get().is_null() {
            return Err(win32("creating the job object"));
        }
        // SAFETY: the structure is plain data; all-zero is a valid empty value.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_JOB_MEMORY
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = spec.limits.max_processes.max(1);
        limits.JobMemoryLimit = usize::try_from(spec.limits.memory_bytes).unwrap_or(usize::MAX);
        // SAFETY: `limits` is valid for the size passed.
        let ok = unsafe {
            SetInformationJobObject(
                job.get(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast::<c_void>(),
                size_u32::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            )
        };
        if ok == FALSE {
            return Err(win32("setting the job limits"));
        }
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
                | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                | JOB_OBJECT_UILIMIT_EXITWINDOWS
                | JOB_OBJECT_UILIMIT_GLOBALATOMS
                | JOB_OBJECT_UILIMIT_HANDLES
                | JOB_OBJECT_UILIMIT_READCLIPBOARD
                | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                | JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
        };
        // SAFETY: `ui` is valid for the size passed.
        let ok = unsafe {
            SetInformationJobObject(
                job.get(),
                JobObjectBasicUIRestrictions,
                (&raw const ui).cast::<c_void>(),
                size_u32::<JOBOBJECT_BASIC_UI_RESTRICTIONS>(),
            )
        };
        if ok == FALSE {
            return Err(win32("setting the job UI limits"));
        }
        Ok(job)
    }

    fn tail(path: &Path) -> String {
        let bytes = std::fs::read(path).unwrap_or_default();
        let start = bytes.len().saturating_sub(TAIL_BYTES);
        String::from_utf8_lossy(&bytes[start..]).into_owned()
    }

    fn launch(spec: &RunSpec, container: Option<&ContainerSid>) -> Result<RunReport, SandboxError> {
        let program = wide(spec.program.as_os_str())?;
        let mut command = wide(OsStr::new(&command_line(
            &spec.program.to_string_lossy(),
            &spec.args,
        )))?;
        let directory = wide(spec.work_dir.as_os_str())?;
        let environment = environment_block(&spec.env)?;

        let stdin = open_file(Path::new("NUL"), false)?;
        let out_path = spec.work_dir.join("stdout.txt");
        let err_path = spec.work_dir.join("stderr.txt");
        let stdout = open_stream(&out_path, true)?;
        let stderr = open_stream(&err_path, true)?;
        let mut inherited: [HANDLE; 3] = [stdin.get(), stdout.get(), stderr.get()];

        let mut capabilities = SECURITY_CAPABILITIES {
            AppContainerSid: container.map_or(null_mut(), |c| c.0),
            Capabilities: null_mut(),
            CapabilityCount: 0,
            Reserved: 0,
        };
        let count: u32 = if container.is_some() { 2 } else { 1 };
        let mut size: usize = 0;
        // SAFETY: the sizing call, which fails by design with no buffer.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        let mut storage = vec![0usize; size.div_ceil(std::mem::size_of::<usize>()).max(1)];
        let list = storage.as_mut_ptr().cast::<c_void>();
        // SAFETY: `list` has the size the sizing call asked for.
        if unsafe { InitializeProcThreadAttributeList(list, count, 0, &mut size) } == FALSE {
            return Err(win32("preparing the process attributes"));
        }
        let result = (|| {
            // SAFETY: `inherited` and `capabilities` outlive the child's creation.
            let ok = unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    inherited.as_mut_ptr().cast::<c_void>(),
                    std::mem::size_of_val(&inherited),
                    null_mut(),
                    null(),
                )
            };
            if ok == FALSE {
                return Err(win32("limiting the inherited handles"));
            }
            if container.is_some() {
                // SAFETY: as above.
                let ok = unsafe {
                    UpdateProcThreadAttribute(
                        list,
                        0,
                        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                        (&raw mut capabilities).cast::<c_void>(),
                        std::mem::size_of::<SECURITY_CAPABILITIES>(),
                        null_mut(),
                        null(),
                    )
                };
                if ok == FALSE {
                    return Err(win32("setting the AppContainer"));
                }
            }
            run_child(
                spec,
                &program,
                &mut command,
                &directory,
                &environment,
                list,
                [stdin.get(), stdout.get(), stderr.get()],
            )
        })();
        // SAFETY: initialized above and deleted once.
        unsafe { DeleteProcThreadAttributeList(list) };
        let outcome = result?;
        drop((stdin, stdout, stderr));
        Ok(RunReport {
            outcome,
            isolation: if container.is_some() {
                Isolation::AppContainer
            } else {
                Isolation::JobOnly
            },
            stdout: tail(&out_path),
            stderr: tail(&err_path),
        })
    }

    fn run_child(
        spec: &RunSpec,
        program: &[u16],
        command: &mut [u16],
        directory: &[u16],
        environment: &[u16],
        attributes: *mut c_void,
        [stdin, stdout, stderr]: [HANDLE; 3],
    ) -> Result<Outcome, SandboxError> {
        let job = make_job(spec)?;
        // SAFETY: plain data; all-zero is a valid empty value.
        let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        startup.StartupInfo.cb = size_u32::<STARTUPINFOEXW>();
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = stdin;
        startup.StartupInfo.hStdOutput = stdout;
        startup.StartupInfo.hStdError = stderr;
        startup.lpAttributeList = attributes;
        // SAFETY: plain data.
        let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: every pointer is valid and NUL-terminated for the call;
        // `command` is writable as CreateProcessW requires.
        let created = unsafe {
            CreateProcessW(
                program.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                TRUE,
                EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_SUSPENDED
                    | CREATE_UNICODE_ENVIRONMENT
                    | CREATE_NO_WINDOW,
                environment.as_ptr().cast::<c_void>(),
                directory.as_ptr(),
                (&raw const startup.StartupInfo).cast(),
                &mut info,
            )
        };
        // The streams were inheritable only so the child could take them. Any
        // other program this process starts at the same moment (without a
        // handle list) would otherwise keep them open, so close that window now.
        for stream in [stdin, stdout, stderr] {
            // SAFETY: the handles are valid and owned by the caller.
            unsafe { SetHandleInformation(stream, HANDLE_FLAG_INHERIT, 0) };
        }
        if created == FALSE {
            return Err(win32("starting the program"));
        }
        let process = Owned(info.hProcess);
        let thread = Owned(info.hThread);
        // SAFETY: both handles are valid; the child is still suspended.
        if unsafe { AssignProcessToJobObject(job.get(), process.get()) } == FALSE {
            let error = win32("putting the program in the job");
            // SAFETY: the process handle is valid.
            unsafe { TerminateProcess(process.get(), 1) };
            return Err(error);
        }
        // SAFETY: the thread handle is valid.
        if unsafe { ResumeThread(thread.get()) } == u32::MAX {
            let error = win32("starting the program's thread");
            // SAFETY: the job handle is valid.
            unsafe { TerminateJobObject(job.get(), 1) };
            return Err(error);
        }
        let millis = u32::try_from(spec.limits.wall_time.as_millis())
            .unwrap_or(u32::MAX - 1)
            .min(u32::MAX - 1);
        // SAFETY: the process handle is valid.
        let waited = unsafe { WaitForSingleObject(process.get(), millis) };
        if waited == WAIT_OBJECT_0 {
            let mut code = 0u32;
            // SAFETY: the process handle is valid and `code` is a valid out pointer.
            if unsafe { GetExitCodeProcess(process.get(), &mut code) } == FALSE {
                return Err(win32("reading the exit code"));
            }
            // Dropping the job kills anything the program left running.
            return Ok(Outcome::Exited(code));
        }
        // SAFETY: the job handle is valid; this kills every process in it.
        unsafe { TerminateJobObject(job.get(), 1) };
        // SAFETY: the process handle is valid.
        let after = unsafe { WaitForSingleObject(process.get(), 10_000) };
        if waited == WAIT_TIMEOUT && after == WAIT_OBJECT_0 {
            Ok(Outcome::TimedOut)
        } else {
            Err(setup("the program did not stop when killed"))
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::path::Path;
    use std::time::Instant;

    fn system32(name: &str) -> PathBuf {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join(name)
    }

    /// A fresh directory under the target folder of this test run.
    fn work_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("archviz-sandbox-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn basic_env(dir: &Path) -> Vec<(String, String)> {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let temp = dir.display().to_string();
        vec![
            ("SystemRoot".into(), root.clone()),
            ("PATH".into(), format!("{root}\\System32")),
            ("TEMP".into(), temp.clone()),
            ("TMP".into(), temp.clone()),
            ("USERPROFILE".into(), temp.clone()),
            ("LOCALAPPDATA".into(), temp.clone()),
            ("APPDATA".into(), temp),
        ]
    }

    fn spec(dir: &Path, program: PathBuf, args: &[&str], policy: IsolationPolicy) -> RunSpec {
        RunSpec {
            program,
            args: args.iter().map(|a| (*a).to_string()).collect(),
            work_dir: dir.to_path_buf(),
            env: basic_env(dir),
            limits: Limits {
                wall_time: Duration::from_secs(30),
                memory_bytes: 1024 * 1024 * 1024,
                max_processes: 8,
            },
            policy,
        }
    }

    fn cmd(dir: &Path, script: &str, policy: IsolationPolicy) -> RunSpec {
        spec(dir, system32("cmd.exe"), &["/d", "/c", script], policy)
    }

    const POLICIES: [IsolationPolicy; 2] =
        [IsolationPolicy::AppContainerOnly, IsolationPolicy::JobOnly];

    #[test]
    fn output_and_exit_code_are_reported() {
        for policy in POLICIES {
            let dir = work_dir("exit");
            let r = run_confined(&cmd(&dir, "echo hello&& exit 3", policy)).unwrap();
            assert_eq!(r.outcome, Outcome::Exited(3), "{policy:?}");
            assert!(r.stdout.contains("hello"), "{policy:?}: {:?}", r.stdout);
            let want = if policy == IsolationPolicy::JobOnly {
                Isolation::JobOnly
            } else {
                Isolation::AppContainer
            };
            assert_eq!(r.isolation, want);
        }
    }

    #[test]
    fn the_child_runs_in_the_work_directory_and_may_write_there() {
        for policy in POLICIES {
            let dir = work_dir("write");
            let r = run_confined(&cmd(&dir, "echo data> made.txt", policy)).unwrap();
            assert_eq!(r.outcome, Outcome::Exited(0), "{policy:?}: {}", r.stderr);
            assert!(dir.join("made.txt").exists(), "{policy:?}");
        }
    }

    #[test]
    fn a_hung_child_is_killed_at_the_wall_time() {
        for policy in POLICIES {
            let dir = work_dir("hang");
            let mut s = cmd(&dir, "for /l %i in (1,0,2) do @rem", policy);
            s.limits.wall_time = Duration::from_secs(2);
            let start = Instant::now();
            let r = run_confined(&s).unwrap();
            assert_eq!(r.outcome, Outcome::TimedOut, "{policy:?}");
            assert!(start.elapsed() < Duration::from_secs(15), "{policy:?}");
        }
    }

    #[test]
    fn the_whole_process_tree_dies_with_the_run() {
        let dir = work_dir("tree");
        // The child starts a second cmd that would write a file after a delay.
        let script = "start /b cmd /d /c \"for /l %i in (1,1,30000) do @rem & echo late> late.txt\" & for /l %i in (1,0,2) do @rem";
        let mut s = cmd(&dir, script, IsolationPolicy::JobOnly);
        s.limits.wall_time = Duration::from_secs(1);
        let r = run_confined(&s).unwrap();
        assert_eq!(r.outcome, Outcome::TimedOut);
        std::thread::sleep(Duration::from_secs(3));
        assert!(!dir.join("late.txt").exists());
    }

    #[test]
    fn a_missing_program_is_a_setup_error() {
        let dir = work_dir("missing");
        let s = spec(
            &dir,
            dir.join("no-such-tool.exe"),
            &[],
            IsolationPolicy::JobOnly,
        );
        assert!(matches!(run_confined(&s), Err(SandboxError::Setup(_))));
    }

    #[test]
    fn the_environment_is_only_what_the_caller_lists() {
        // A listed variable reaches the child; this process's own do not.
        let dir = work_dir("env");
        let mut s = cmd(&dir, "set ARCHVIZ_PROBE", IsolationPolicy::JobOnly);
        s.env.push(("ARCHVIZ_PROBE".into(), "listed".into()));
        let r = run_confined(&s).unwrap();
        assert!(r.stdout.contains("ARCHVIZ_PROBE=listed"), "{:?}", r.stdout);
        let r = run_confined(&cmd(&dir, "set", IsolationPolicy::JobOnly)).unwrap();
        // Variables this process has (a real user's) are absent, and the profile is the work directory.
        assert!(!r.stdout.contains("USERNAME="), "{:?}", r.stdout);
        assert!(!r.stdout.contains("COMPUTERNAME="), "{:?}", r.stdout);
        assert!(!r.stdout.contains("OS=Windows_NT"), "{:?}", r.stdout);
        assert!(
            r.stdout.contains(&format!("USERPROFILE={}", dir.display())),
            "{:?}",
            r.stdout
        );
    }

    #[test]
    fn writes_outside_the_work_directory_are_refused_in_an_app_container() {
        let dir = work_dir("jail");
        let other = work_dir("elsewhere");
        let target = other.join("f.txt");
        // The temp path has no spaces, and cmd does not read a backslash-escaped quote.
        let script = format!("echo x> {}", target.display());
        let r = run_confined(&cmd(&dir, &script, IsolationPolicy::AppContainerOnly)).unwrap();
        assert_ne!(r.outcome, Outcome::Exited(0));
        assert!(!target.exists());
        // The same write with the job object alone works, so the refusal is the container's.
        let r = run_confined(&cmd(&dir, &script, IsolationPolicy::JobOnly)).unwrap();
        assert_eq!(r.outcome, Outcome::Exited(0));
        assert!(target.exists());
    }

    #[test]
    fn an_app_container_gets_a_temp_folder_that_exists_and_is_writable() {
        // Windows points TEMP of a container process under LOCALAPPDATA, which
        // is the work directory here. Programs such as FreeCAD fail when that
        // folder is missing.
        let dir = work_dir("ac-temp");
        let r = run_confined(&cmd(
            &dir,
            "echo x> %TEMP%\\probe.txt",
            IsolationPolicy::AppContainerOnly,
        ))
        .unwrap();
        assert_eq!(r.outcome, Outcome::Exited(0), "{}", r.stderr);
        assert!(r.stderr.is_empty(), "{}", r.stderr);
    }

    /// Connects to a local listener with curl and says whether it was accepted.
    fn reaches_listener(policy: IsolationPolicy) -> bool {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let dir = work_dir("net");
        let url = format!("http://127.0.0.1:{port}/");
        let s = spec(
            &dir,
            system32("curl.exe"),
            &["--silent", "--max-time", "5", "--output", "NUL", &url],
            policy,
        );
        let _ = run_confined(&s).unwrap();
        listener.accept().is_ok()
    }

    #[test]
    fn the_network_is_blocked_in_an_app_container_and_open_without_one() {
        assert!(
            reaches_listener(IsolationPolicy::JobOnly),
            "curl never connected without a container"
        );
        assert!(!reaches_listener(IsolationPolicy::AppContainerOnly));
    }

    #[test]
    fn the_memory_limit_stops_a_runaway_child() {
        let dir = work_dir("memory");
        let mut s = spec(
            &dir,
            system32("WindowsPowerShell\\v1.0\\powershell.exe"),
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference = 'Stop'; $a = [byte[]]::new(900MB); $a[0] = 1", // no cmdlet lookup
            ],
            IsolationPolicy::JobOnly,
        );
        // With room for it the same script succeeds, so the refusal below is the limit's.
        s.limits.memory_bytes = 3 * 1024 * 1024 * 1024;
        let r = run_confined(&s).unwrap();
        assert_eq!(r.outcome, Outcome::Exited(0), "{}", r.stderr);
        s.limits.memory_bytes = 300 * 1024 * 1024;
        let r = run_confined(&s).unwrap();
        assert!(
            matches!(r.outcome, Outcome::Exited(c) if c != 0),
            "{:?}",
            r.outcome
        );
    }
}
