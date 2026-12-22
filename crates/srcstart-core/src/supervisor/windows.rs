//! Suspend the new process until its job is armed so an early child cannot escape.
use super::State;
use anyhow::Result;
use std::{
    io,
    mem::size_of,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{Diagnostics::ToolHelp::*, JobObjects::*, Threading::*},
};

pub(super) struct Group(Option<OwnedHandle>);

impl Group {
    pub fn spawn(cmd: &mut Command) -> io::Result<(Child, Self)> {
        // SAFETY: all raw handles are checked, then owned exactly once. No handle
        // is inheritable. The job stays owned until shutdown or process death.
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut child = cmd
                .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
                .spawn()?;
            let outcome =
                if AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) == 0 {
                    Err(io::Error::last_os_error())
                } else {
                    resume(child.id())
                };
            if let Err(err) = outcome {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err);
            }
            Ok((child, Self(Some(job))))
        }
    }

    pub fn terminate(&mut self, child: Option<&mut Child>) -> Result<()> {
        drop(self.0.take());
        if let Some(proc) = child {
            proc.wait()?;
        }
        Ok(())
    }
}

fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: THREADENTRY32 has the prescribed size. Only the new suspended
    // process's primary thread is resumed, with minimal handle rights.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(snapshot);
        let mut info = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut ok = Thread32First(snapshot.as_raw_handle(), &mut info);
        while ok != 0 {
            if info.th32OwnerProcessID == pid {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, info.th32ThreadID);
                if thread.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let thread = OwnedHandle::from_raw_handle(thread);
                if ResumeThread(thread.as_raw_handle()) == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                return Ok(());
            }
            ok = Thread32Next(snapshot.as_raw_handle(), &mut info);
        }
        Err(io::ErrorKind::NotFound.into())
    }
}

pub(super) fn identity(_: u32) -> Option<String> {
    None
}
pub(super) fn recover(_: &State) -> Result<()> {
    Ok(())
} // kernel already closed the job
