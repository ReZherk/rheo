//! Local request/response transport over a named pipe.
//!
//! All I/O is overlapped so that every wait has a deadline: a client that
//! connects and goes silent cannot hang the engine.

use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects,
};

use crate::system::process_token;
use crate::wide;

const MAX_REQUEST: usize = 64 * 1024;
const MAX_RESPONSE: usize = 1024 * 1024;
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
const BUFFER: u32 = 4096;

/// Name of the engine's pipe for this session.
///
/// `isolated_home` gives development and test instances a pipe of their own.
pub fn pipe_name(isolated_home: Option<&Path>) -> String {
    let mut session = 0;
    // SAFETY: `session` is a live local; on failure it stays 0.
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    let mut name = format!(r"\\.\pipe\rheo-{session}");
    if let Some(home) = isolated_home {
        name.push_str(&format!("-{}", instance(home)));
    }
    name
}

/// Tells an isolated instance apart from the others.
pub(crate) fn instance(home: &Path) -> String {
    // FNV-1a: stable across builds, unlike the standard library's hasher.
    let path = home.to_string_lossy().to_lowercase();
    let hash = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// Sends one request and waits for the answer.
///
/// Fails with [`io::ErrorKind::NotFound`] when no engine is listening.
pub fn call(name: &str, request: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let channel = Channel {
        pipe: open(name, deadline)?,
        stop: None,
    };
    channel.write(request, deadline)?;
    channel.read_line(MAX_RESPONSE, deadline)
}

fn open(name: &str, deadline: Instant) -> io::Result<OwnedHandle> {
    let path = wide(name);
    loop {
        // SAFETY: `path` is null-terminated and outlives the call. The security
        // flags stop the server from acting on the caller's behalf.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            // SAFETY: just opened, with no other owner.
            return Ok(unsafe { OwnedHandle::from_raw_handle(handle) });
        }
        let error = io::Error::last_os_error();
        let left = millis_until(deadline);
        if !is(&error, ERROR_PIPE_BUSY) || left == 0 {
            return Err(error);
        }
        // SAFETY: as above. The result is irrelevant: the loop tries again.
        unsafe { WaitNamedPipeW(path.as_ptr(), left) };
    }
}

/// The engine's end of the pipe. Holding one proves that this is the only
/// engine running in the session.
#[derive(Debug)]
pub struct PipeServer {
    channel: Channel,
    stop: Arc<OwnedHandle>,
}

/// Ends [`PipeServer::serve`] from another thread.
#[derive(Debug, Clone)]
pub struct Stopper(Arc<OwnedHandle>);

impl Stopper {
    /// Makes `serve` return as soon as possible. Can be called repeatedly.
    pub fn stop(&self) {
        // SAFETY: the event is kept alive by the `Arc`.
        unsafe { SetEvent(self.0.as_raw_handle()) };
    }
}

impl PipeServer {
    /// Claims `name`. Fails with [`io::ErrorKind::AlreadyExists`] when another
    /// engine owns it.
    pub fn bind(name: &str) -> io::Result<Self> {
        let path = wide(name);
        let security = SecurityDescriptor::current_user_only()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: security.0,
            bInheritHandle: 0,
        };
        // SAFETY: `path`, `attributes` and the descriptor outlive the call.
        let handle = unsafe {
            CreateNamedPipeW(
                path.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                BUFFER,
                BUFFER,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let error = io::Error::last_os_error();
            let taken = is(&error, ERROR_ACCESS_DENIED) || is(&error, ERROR_PIPE_BUSY);
            return Err(if taken {
                io::ErrorKind::AlreadyExists.into()
            } else {
                error
            });
        }
        // SAFETY: just created, with no other owner.
        let pipe = unsafe { OwnedHandle::from_raw_handle(handle) };
        let stop = Arc::new(create_event()?);
        Ok(Self {
            channel: Channel {
                pipe,
                stop: Some(Arc::clone(&stop)),
            },
            stop,
        })
    }

    /// Handle that can end [`Self::serve`].
    pub fn stopper(&self) -> Stopper {
        Stopper(Arc::clone(&self.stop))
    }

    /// Answers clients one at a time until stopped. `handler` turns a request
    /// line into a response line.
    pub fn serve(self, mut handler: impl FnMut(&[u8]) -> Vec<u8>) -> io::Result<()> {
        loop {
            match self.channel.connect() {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(()),
                // A client arrived before the call, and has already left.
                Err(error) if is(&error, ERROR_NO_DATA) => {
                    // SAFETY: the pipe is open.
                    unsafe { DisconnectNamedPipe(self.channel.pipe.as_raw_handle()) };
                    continue;
                }
                Err(error) => return Err(error),
            }
            // A misbehaving client only affects itself.
            let _ = self.converse(&mut handler);
            // SAFETY: the pipe is open.
            unsafe { DisconnectNamedPipe(self.channel.pipe.as_raw_handle()) };
        }
    }

    fn converse(&self, handler: &mut impl FnMut(&[u8]) -> Vec<u8>) -> io::Result<()> {
        let request = self
            .channel
            .read_line(MAX_REQUEST, Instant::now() + CLIENT_TIMEOUT)?;
        let response = handler(&request);
        let deadline = Instant::now() + CLIENT_TIMEOUT;
        // Disconnecting discards unread data, so wait for the client to hang up.
        // Stopping does not cut this short: "stop" itself deserves an answer.
        let farewell = Channel {
            pipe: self.channel.pipe.try_clone()?,
            stop: None,
        };
        farewell.write(&response, deadline)?;
        let _ = farewell.read(&mut [0], Some(deadline));
        Ok(())
    }
}

/// One end of a pipe opened for overlapped I/O.
#[derive(Debug)]
struct Channel {
    pipe: OwnedHandle,
    stop: Option<Arc<OwnedHandle>>,
}

impl Channel {
    fn connect(&self) -> io::Result<()> {
        // SAFETY: the pipe is open and `complete` keeps the structure alive.
        let result = self.complete(None, |pipe, io| unsafe { ConnectNamedPipe(pipe, io) });
        match result {
            // A client arrived before the call: that is a success.
            Err(error) if is(&error, ERROR_PIPE_CONNECTED) => Ok(()),
            other => other.map(drop),
        }
    }

    fn read(&self, buffer: &mut [u8], deadline: Option<Instant>) -> io::Result<usize> {
        let length = buffer.len() as u32;
        self.complete(deadline, |pipe, io| {
            // SAFETY: `complete` does not return until the system is done with
            // `buffer`, which is borrowed for the whole call.
            unsafe { ReadFile(pipe, buffer.as_mut_ptr(), length, null_mut(), io) }
        })
    }

    fn write(&self, mut data: &[u8], deadline: Instant) -> io::Result<()> {
        while !data.is_empty() {
            let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
            let written = self.complete(Some(deadline), |pipe, io| {
                // SAFETY: same reasoning as `read`.
                unsafe { WriteFile(pipe, data.as_ptr(), length, null_mut(), io) }
            })?;
            data = &data[written..];
        }
        Ok(())
    }

    /// Reads up to and including a newline, which is removed.
    fn read_line(&self, limit: usize, deadline: Instant) -> io::Result<Vec<u8>> {
        let mut line = Vec::new();
        let mut buffer = [0; BUFFER as usize];
        loop {
            let count = self.read(&mut buffer, Some(deadline))?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if let Some(end) = buffer[..count].iter().position(|&byte| byte == b'\n') {
                line.extend_from_slice(&buffer[..end]);
                return Ok(line);
            }
            line.extend_from_slice(&buffer[..count]);
            if line.len() > limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "message too long",
                ));
            }
        }
    }

    /// Runs one overlapped operation to its end.
    ///
    /// Returns [`io::ErrorKind::TimedOut`] at the deadline and
    /// [`io::ErrorKind::Interrupted`] when stopped. In every case the operation
    /// is finished or cancelled before returning, so the buffers it used are
    /// free again.
    fn complete(
        &self,
        deadline: Option<Instant>,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        let pipe = self.pipe.as_raw_handle();
        let finished = create_event()?;
        let mut operation = OVERLAPPED {
            hEvent: finished.as_raw_handle(),
            ..OVERLAPPED::default()
        };
        // All later uses go through this pointer, as the system also does.
        let operation = &raw mut operation;
        if start(pipe, operation) == 0 {
            let error = io::Error::last_os_error();
            if !is(&error, ERROR_IO_PENDING) {
                return Err(error);
            }
        }
        let handles = [
            finished.as_raw_handle(),
            self.stop
                .as_ref()
                .map_or(null_mut(), |stop| stop.as_raw_handle()),
        ];
        let count = if self.stop.is_some() { 2 } else { 1 };
        let wait = deadline.map_or(INFINITE, millis_until);
        // SAFETY: the first `count` handles are open events.
        let outcome = unsafe { WaitForMultipleObjects(count, handles.as_ptr(), 0, wait) };
        if outcome != WAIT_OBJECT_0 {
            // SAFETY: `operation` belongs to this pipe. Harmless if it has just
            // finished by itself.
            unsafe { CancelIoEx(pipe, operation) };
        }
        let mut transferred = 0;
        // SAFETY: waits until the system no longer uses `operation`.
        let done = unsafe { GetOverlappedResult(pipe, operation, &mut transferred, 1) };
        if done != 0 {
            return Ok(transferred as usize);
        }
        Err(match outcome {
            WAIT_OBJECT_0 => io::Error::last_os_error(),
            _ if outcome == WAIT_OBJECT_0 + 1 => io::ErrorKind::Interrupted.into(),
            _ => io::ErrorKind::TimedOut.into(),
        })
    }
}

fn create_event() -> io::Result<OwnedHandle> {
    // SAFETY: unnamed manual-reset event with default security.
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: just created, with no other owner.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}

fn is(error: &io::Error, code: u32) -> bool {
    error.raw_os_error() == Some(code as i32)
}

/// Milliseconds left, rounded up so that a wait never ends before its deadline.
fn millis_until(deadline: Instant) -> u32 {
    let left = deadline.saturating_duration_since(Instant::now());
    u32::try_from(left.as_micros().div_ceil(1000)).unwrap_or(INFINITE - 1)
}

/// Memory allocated by the security API.
struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

impl SecurityDescriptor {
    /// Full access for the current user and the system, none for anyone else.
    /// The default would let every local user read the pipe.
    fn current_user_only() -> io::Result<Self> {
        let sid = current_user_sid()?;
        let text = wide(&format!("D:P(A;;GA;;;SY)(A;;GA;;;{sid})"));
        let mut descriptor = null_mut();
        // SAFETY: `text` is null-terminated and `descriptor` is a live local.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if converted == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(descriptor))
        }
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion function and released once.
        unsafe { LocalFree(self.0) };
    }
}

fn current_user_sid() -> io::Result<String> {
    let token = process_token()?;
    // `u64` elements give the alignment TOKEN_USER needs; 256 bytes exceed the
    // largest possible structure plus SID (16 + 68).
    let mut buffer = [0u64; 32];
    let mut length = 0;
    // SAFETY: pointer and size describe `buffer`.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut text = null_mut();
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID pointer
    // refers to the same buffer, which is still alive.
    if unsafe {
        ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut length = 0;
    // SAFETY: `text` is a null-terminated string allocated by the call above;
    // it is copied before being released, exactly once.
    unsafe {
        while *text.add(length) != 0 {
            length += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(sid)
    }
}
