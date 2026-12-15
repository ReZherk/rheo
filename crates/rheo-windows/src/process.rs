use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

/// Another process, observed until it ends.
#[derive(Debug)]
pub struct Process(OwnedHandle);

impl Process {
    /// Starts observing a running process.
    pub fn open(pid: u32) -> io::Result<Self> {
        // SAFETY: plain values; returns null on failure.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: just opened, with no other owner.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    pub(crate) fn handle(&self) -> RawHandle {
        self.0.as_raw_handle()
    }

    /// Whether it has not ended yet.
    pub fn is_running(&self) -> bool {
        // SAFETY: the handle is open while `self` lives.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }

    /// Sleeps until it ends, however it does.
    pub fn wait(&self) -> io::Result<()> {
        // SAFETY: as above.
        match unsafe { WaitForSingleObject(self.0.as_raw_handle(), INFINITE) } {
            WAIT_OBJECT_0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}
