use std::io;
use tokio::process::{Child, Command};

#[cfg(unix)]
pub(super) struct ProcessGroup(libc::pid_t);

#[cfg(unix)]
impl ProcessGroup {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let child = command.process_group(0).spawn()?;
        let pid = child
            .id()
            .ok_or_else(|| io::Error::other("missing plugin process ID"))?;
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
pub(super) struct ProcessGroup {
    _job: std::os::windows::io::OwnedHandle,
}

#[cfg(windows)]
impl ProcessGroup {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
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
            _job: unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) },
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
            .ok_or_else(|| io::Error::other("missing plugin process handle"))?;
        // SAFETY: Both handles are live and owned by group and child for this call.
        if unsafe { AssignProcessToJobObject(handle, process) } == 0 {
            let error = io::Error::last_os_error();
            if child.try_wait()?.is_none() {
                return Err(error);
            }
        }
        Ok((child, group))
    }
}

#[cfg(not(any(unix, windows)))]
pub(super) struct ProcessGroup;

#[cfg(not(any(unix, windows)))]
impl ProcessGroup {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        Ok((command.spawn()?, Self))
    }
}
