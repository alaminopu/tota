//! Windows only. A job holds a process and everything started below it, so all
//! of it can be ended at once. Following parent links, as `taskkill /T` does,
//! misses commands whose shell has already exited.
use std::collections::HashMap;
use std::os::windows::io::RawHandle;
use std::ptr::null;
use std::sync::{LazyLock, Mutex};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};

/// Open job handles by process id.
static JOBS: LazyLock<Mutex<HashMap<u32, isize>>> = LazyLock::new(Default::default);

/// Put a process that was just started in its own job.
pub fn hold(pid: u32, process: RawHandle) {
    // SAFETY: `process` is a live handle owned by the caller, and the job
    // handle is closed exactly once, here or by whoever takes it from JOBS.
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return;
        }
        if AssignProcessToJobObject(job, process as _) == 0 {
            CloseHandle(job);
            return;
        }
        if let Some(old) = JOBS.lock().unwrap().insert(pid, job as isize) {
            CloseHandle(old as _);
        }
    }
}

/// End everything in the job. False when this process has none.
pub fn kill(pid: u32) -> bool {
    let Some(job) = JOBS.lock().unwrap().remove(&pid) else { return false };
    // SAFETY: the handle was open in JOBS and is ours now.
    unsafe {
        let ended = TerminateJobObject(job as _, 1) != 0;
        CloseHandle(job as _);
        ended
    }
}

/// Forget a process that has ended.
pub fn release(pid: u32) {
    if let Some(job) = JOBS.lock().unwrap().remove(&pid) {
        // SAFETY: as in `kill`.
        unsafe { CloseHandle(job as _) };
    }
}
