use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::null;

use windows_sys::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
};

use crate::wide;

/// Tells another process that something changed, without saying what. Several
/// changes before it looks count as one.
#[derive(Debug)]
pub struct Signal(OwnedHandle);

impl Signal {
    /// Creates the signal `what` of the engine that owns the pipe `pipe`.
    pub fn create(pipe: &str, what: &str) -> io::Result<Self> {
        let name = signal_name(pipe, what);
        // SAFETY: `name` ends in null; the other pointer is optional.
        Self::own(unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) })
    }

    /// Opens a signal of a running engine.
    pub fn open(pipe: &str, what: &str) -> io::Result<Self> {
        let name = signal_name(pipe, what);
        let access = EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE;
        // SAFETY: `name` ends in null.
        Self::own(unsafe { OpenEventW(access, 0, name.as_ptr()) })
    }

    fn own(handle: RawHandle) -> io::Result<Self> {
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: just opened, with no other owner.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    /// Wakes whoever is waiting.
    pub fn raise(&self) {
        // SAFETY: the handle is open while `self` lives.
        unsafe { SetEvent(self.0.as_raw_handle()) };
    }

    pub(crate) fn handle(&self) -> RawHandle {
        self.0.as_raw_handle()
    }
}

fn signal_name(pipe: &str, what: &str) -> Vec<u16> {
    let own = pipe.rsplit('\\').next().unwrap_or_default();
    wide(&format!(r"Local\{own}-{what}"))
}
