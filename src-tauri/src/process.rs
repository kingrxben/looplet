//! Helpers for spawning FFmpeg safely:
//! - no console window flashes on Windows,
//! - capture processes die together with Looplet, even if it crashes.

use std::ffi::OsStr;
use std::process::{Child, Command};

/// `Command::new` that never opens a console window on Windows.
pub fn command<S: AsRef<OsStr>>(program: S) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Make sure `child` is terminated if Looplet exits for any reason (crash, kill, power-off of the UI).
/// Without this an orphaned FFmpeg would keep recording the screen in the background.
pub fn tie_to_app_lifetime(child: &Child) {
    #[cfg(windows)]
    windows_job::assign(child);

    #[cfg(unix)]
    unix_watchdog::spawn(child);
}

#[cfg(windows)]
mod windows_job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    struct Job(HANDLE);
    // The job handle is only used through thread-safe Win32 calls.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    /// One job for the whole app. Its handle is never closed explicitly: when Looplet's process
    /// ends, Windows closes it and KILL_ON_JOB_CLOSE terminates every FFmpeg assigned to it.
    static JOB: OnceLock<Option<Job>> = OnceLock::new();

    fn job() -> Option<&'static Job> {
        JOB.get_or_init(|| unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                return None;
            }
            Some(Job(handle))
        })
        .as_ref()
    }

    pub fn assign(child: &Child) {
        if let Some(job) = job() {
            unsafe {
                AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE);
            }
        }
    }
}

#[cfg(unix)]
mod unix_watchdog {
    use std::process::{Child, Command, Stdio};

    /// Tiny `/bin/sh` loop that kills FFmpeg as soon as Looplet's PID disappears,
    /// and exits on its own once FFmpeg is gone.
    const SCRIPT: &str = r#"while kill -0 "$1" 2>/dev/null; do kill -0 "$2" 2>/dev/null || exit 0; sleep 1; done; kill -TERM "$2" 2>/dev/null"#;

    pub fn spawn(child: &Child) {
        let parent = std::process::id().to_string();
        let target = child.id().to_string();
        let spawned = Command::new("/bin/sh")
            .args(["-c", SCRIPT, "looplet-watchdog", &parent, &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut watchdog) = spawned {
            // Reap it when it finishes so it never lingers as a zombie.
            std::thread::spawn(move || {
                let _ = watchdog.wait();
            });
        }
    }
}
