//! The job object, the launch and the wait.

use super::*;

pub(super) fn make_job(spec: &RunSpec) -> Result<Owned, SandboxError> {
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

pub(super) fn tail(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    let start = bytes.len().saturating_sub(TAIL_BYTES);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

pub(super) fn launch(
    spec: &RunSpec,
    container: Option<&ContainerSid>,
) -> Result<RunReport, SandboxError> {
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

pub(super) fn run_child(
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
