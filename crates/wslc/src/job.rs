//! Ties every wslc child process to this process's lifetime.
//!
//! `kill_on_drop` only helps when the `Child` is dropped normally. If the app
//! exits through `std::process::exit`, crashes, or is killed from Task Manager,
//! long-running children such as `wslc events` would be left running. Children
//! are therefore put in a Job Object that kills them when its last handle
//! closes. The handle is never closed by us, so Windows closes it when this
//! process ends, however it ends.
//!
//! Only wslc children go in the job, not the app itself, so programs the app
//! hands off to (a browser, an editor, the elevated `wsl --update`) keep running.

use tokio::process::Child;

/// Puts a tokio child process in the job.
pub(crate) fn adopt(child: &Child) {
    #[cfg(windows)]
    if let Some(process) = child.raw_handle() {
        adopt_handle(process);
    }
    #[cfg(not(windows))]
    let _ = child;
}

/// Puts a process, given by its handle, in the job. Best effort: if this fails
/// the caller's own cleanup (`kill_on_drop`, killing the pty child) still applies.
#[cfg(windows)]
pub(crate) fn adopt_handle(process: std::os::windows::io::RawHandle) {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    // The job handle as an integer, so the static is Send + Sync. 0 = unavailable.
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return 0;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            return 0;
        }
        job as usize
    });
    if job == 0 {
        return;
    }
    unsafe { AssignProcessToJobObject(job as _, process as _) };
}
