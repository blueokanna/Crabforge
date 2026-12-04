use std::io;
use tokio::process::{Child, Command};

#[cfg(unix)]
pub(crate) struct ProcessGroup(libc::pid_t);

#[cfg(unix)]
impl ProcessGroup {
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let child = command.process_group(0).spawn()?;
        let pid = child
            .id()
            .ok_or_else(|| io::Error::other("missing child process ID"))?;
        Ok((child, Self(pid as libc::pid_t)))
    }
}

#[cfg(unix)]
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        // SAFETY: The process was spawned as the leader of this process group.
        unsafe { libc::kill(-self.0, libc::SIGKILL) };
    }
}

#[cfg(windows)]
pub(crate) struct ProcessGroup {
    job: std::os::windows::io::OwnedHandle,
}

#[cfg(windows)]
impl ProcessGroup {
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        use std::{mem::size_of_val, os::windows::io::FromRawHandle, ptr};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: Null arguments request an unnamed, non-inheritable job object.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateJobObjectW returned a valid handle owned by this call.
        let group = Self {
            job: unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) },
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The handle is live and the pointer and size match the information class.
        if unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                size_of_val(&limits) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut child = command.spawn()?;
        let process = child
            .raw_handle()
            .ok_or_else(|| io::Error::other("missing child process handle"))?;
        // SAFETY: Both handles are live and owned by group and child for this call.
        if unsafe { AssignProcessToJobObject(handle, process) } == 0 {
            let error = io::Error::last_os_error();
            if child.try_wait()?.is_none() {
                return Err(error);
            }
        }
        Ok((child, group))
    }

    pub(crate) fn chrome_windows(&self) -> io::Result<Vec<windows_sys::Win32::Foundation::HWND>> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::{
            Foundation::{HANDLE, HWND, LPARAM},
            System::{
                JobObjects::IsProcessInJob,
                Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            },
            UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId},
        };

        struct Windows {
            job: HANDLE,
            handles: Vec<HWND>,
        }

        unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> i32 {
            // SAFETY: EnumWindows calls back synchronously while Windows and its job handle are live.
            let windows = unsafe { &mut *(data as *mut Windows) };
            let mut class = [0u16; 32];
            let count = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
            if count <= 0
                || !class[..count as usize]
                    .iter()
                    .copied()
                    .eq("Chrome_WidgetWin_1".encode_utf16())
            {
                return 1;
            }
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(window, &mut pid) };
            if pid == 0 {
                return 1;
            }
            let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if process.is_null() {
                return 1;
            }
            let process = unsafe { OwnedHandle::from_raw_handle(process) };
            let mut member = 0;
            if unsafe { IsProcessInJob(process.as_raw_handle(), windows.job, &mut member) } != 0
                && member != 0
            {
                windows.handles.push(window);
            }
            1
        }

        let mut windows = Windows {
            job: self.job.as_raw_handle(),
            handles: Vec::new(),
        };
        // SAFETY: The callback receives the address of windows for the duration of this call.
        if unsafe { EnumWindows(Some(visit), std::ptr::from_mut(&mut windows) as LPARAM) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(windows.handles)
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) struct ProcessGroup;

#[cfg(not(any(unix, windows)))]
impl ProcessGroup {
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        Ok((command.spawn()?, Self))
    }
}
