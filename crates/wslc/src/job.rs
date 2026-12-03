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

#[cfg(windows)]
pub(crate) fn adopt(child: &Child) {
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
    if let Some(process) = child.raw_handle() {
        // Best effort: if it fails the child still has kill_on_drop.
        unsafe { AssignProcessToJobObject(job as _, process as _) };
    }
}

#[cfg(not(windows))]
pub(crate) fn adopt(_child: &Child) {}
