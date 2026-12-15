use std::cell::RefCell;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rheo_core::{PlatformEvent, WindowId};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EVENT_OBJECT_CLOAKED,
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, GetMessageW,
    MSG, OBJID_WINDOW, PBT_APMRESUMEAUTOMATIC, PostThreadMessageW, RegisterClassExW,
    SPI_SETWORKAREA, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUIT, WM_SETTINGCHANGE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::wide;

/// Event ranges to subscribe to. Narrow on purpose: `LOCATIONCHANGE` and
/// `NAMECHANGE` fire constantly and would wake the engine for nothing.
const RANGES: [(u32, u32); 5] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), // includes SHOW
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

/// How long Windows may wait for a clean exit when the session ends.
const SESSION_END_GRACE: Duration = Duration::from_secs(2);

/// Something reported by an [`EventSource`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceEvent {
    /// The desktop changed.
    Platform(PlatformEvent),
    /// The user is signing out or shutting down; exit now.
    SessionEnding,
    /// The source stopped; no more events will arrive.
    Stopped,
}

type Sink = Box<dyn Fn(SourceEvent)>;

thread_local! {
    // Win32 callbacks take no context argument, but they always run on the
    // thread that subscribed.
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

fn emit(event: SourceEvent) {
    SINK.with_borrow(|sink| {
        if let Some(sink) = sink {
            sink(event);
        }
    });
}

/// Dedicated thread that listens to the desktop. Stops when dropped.
#[derive(Debug)]
pub struct EventSource {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl EventSource {
    /// Starts listening. `sink` runs on the listening thread and must return
    /// quickly: send the event elsewhere and do the work there.
    pub fn start(sink: impl Fn(SourceEvent) + Send + 'static) -> io::Result<Self> {
        let (ready, started) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("rheo-events".into())
            .spawn(move || {
                SINK.set(Some(Box::new(sink)));
                match Subscription::new() {
                    Ok(_subscription) => {
                        // SAFETY: no arguments.
                        let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
                        pump();
                    }
                    Err(error) => {
                        let _ = ready.send(Err(error));
                    }
                }
                emit(SourceEvent::Stopped);
            })?;
        let thread_id = started
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("the event thread ended unexpectedly")))?;
        Ok(Self {
            thread_id,
            thread: Some(thread),
        })
    }
}

impl Drop for EventSource {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            // SAFETY: plain values. If the thread already ended this fails,
            // and the join below returns at once.
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
            let _ = thread.join();
        }
    }
}

fn pump() {
    let mut message = MSG::default();
    // SAFETY: `message` is a live local. Zero means WM_QUIT, -1 an error.
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        // SAFETY: `message` was filled in by GetMessageW.
        unsafe { DispatchMessageW(&message) };
    }
}

/// Hooks and hidden window, released on the thread that created them.
struct Subscription {
    window: HWND,
    hooks: Vec<HWINEVENTHOOK>,
}

impl Subscription {
    fn new() -> io::Result<Self> {
        let mut subscription = Self {
            window: create_window()?,
            hooks: Vec::new(),
        };
        for (first, last) in RANGES {
            // SAFETY: `on_win_event` matches the required signature and is
            // never unloaded; out-of-context hooks take a null module.
            let hook = unsafe {
                SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(on_win_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if hook.is_null() {
                return Err(io::Error::other("Windows refused to report window events"));
            }
            subscription.hooks.push(hook);
        }
        Ok(subscription)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        for hook in &self.hooks {
            // SAFETY: created by this thread and released once.
            unsafe { UnhookWinEvent(*hook) };
        }
        // SAFETY: as above.
        unsafe { DestroyWindow(self.window) };
    }
}

/// Creates the window that receives system broadcasts. It is never shown, but
/// it must be top-level: message-only windows do not get broadcasts.
fn create_window() -> io::Result<HWND> {
    let class = wide("RheoEventWindow");
    // SAFETY: null asks for the current executable.
    let instance = unsafe { GetModuleHandleW(null()) };
    let description = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // SAFETY: `description` and `class` outlive both calls. Registering twice
    // in a process fails harmlessly: the existing class is reused.
    let window = unsafe {
        RegisterClassExW(&description);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(window)
    }
}

unsafe extern "system" fn on_win_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        emit(SourceEvent::Platform(PlatformEvent::ForegroundChanged));
    } else if event == EVENT_SYSTEM_MOVESIZEEND {
        emit(SourceEvent::Platform(PlatformEvent::WindowDragged(
            WindowId(hwnd as isize),
        )));
    } else if object == OBJID_WINDOW && child == 0 && !hwnd.is_null() {
        emit(SourceEvent::Platform(PlatformEvent::WindowChanged(
            WindowId(hwnd as isize),
        )));
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let changed = match message {
        WM_DISPLAYCHANGE | WM_DPICHANGED => true,
        WM_SETTINGCHANGE => wparam as u32 == SPI_SETWORKAREA,
        WM_POWERBROADCAST => wparam as u32 == PBT_APMRESUMEAUTOMATIC,
        WM_ENDSESSION if wparam != 0 => {
            emit(SourceEvent::SessionEnding);
            // Windows may kill the process as soon as this returns. The engine
            // normally exits well before the grace period ends.
            thread::sleep(SESSION_END_GRACE);
            return 0;
        }
        _ => false,
    };
    if changed {
        emit(SourceEvent::Platform(PlatformEvent::DesktopChanged));
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
