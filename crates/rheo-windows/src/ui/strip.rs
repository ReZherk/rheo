use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rheo_core::{Monitor, Platform, Rect, WindowId};
use rheo_render::{Attention, Element, Scene, Step};
use windows::Win32::Foundation as com;
use windows::Win32::UI::Accessibility::UiaReturnRawElementProvider;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::UiaRootObjectId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED,
    ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA, SHAppBarMessage,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_BOTTOM, HWND_TOPMOST,
    IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PBT_APMPOWERSTATUSCHANGE, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT, RegisterClassExW,
    RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowPos, ShowWindow, WM_ACTIVATE, WM_APP, WM_CLOSE,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_GETOBJECT, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_POWERBROADCAST, WM_SETFOCUS, WM_SETTINGCHANGE,
    WM_SYSCOLORCHANGE, WM_TIMECHANGE, WM_WINDOWPOSCHANGED, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::automation::{self, Shared, View, look};
use super::paint::{Canvas, Painter};
use super::preferences::preferences;
use crate::{Desktop, Process, Signal, focus, wide};

/// Class of the windows of the bar.
pub const STRIP_CLASS: &str = "RheoBar";

const WM_APPBAR: u32 = WM_APP + 1;
const WM_NOTICE: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Changes come in groups; looking once at all of them is enough.
const GATHER: Duration = Duration::from_millis(15);

/// A bar at the top of a monitor.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// Device name of the monitor.
    pub monitor: String,
    /// Width in logical units.
    pub width: f32,
}

/// Fills the bars and reacts to them.
pub trait StripApp {
    /// Looks again at everything that the bars show. Returns whether they have
    /// to continue.
    fn refresh(&mut self) -> bool;
    /// What to show on a bar. `measure` says how wide a text is.
    fn scene(&self, strip: &Strip, attention: Attention, measure: &dyn Fn(&str) -> f32) -> Scene;
    /// The user activated a button.
    fn activate(&mut self, strip: &Strip, id: u32);
}

/// Something that happened to a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Notice {
    Pointer(i32, i32),
    PointerLeft,
    Pressed(i32, i32),
    Released(i32, i32),
    Key(u16),
    Focused(bool),
    /// Asked by a screen reader, as is the next one.
    FocusOn(u32),
    Activate(u32),
    /// Another bar, such as the taskbar, has changed.
    Reposition,
    /// An application covers the monitor, or no longer does.
    Covered(bool),
    /// The time, the battery, the colors...
    Refresh,
    /// Monitors, scales or text size may have changed.
    Rebuild,
    /// Explorer has restarted and does not remember the bars.
    Explorer,
    Close,
}

thread_local! {
    // Windows calls the window procedure also in the middle of other calls.
    // It only writes down what happened, and the loop deals with it later.
    static NOTICES: RefCell<VecDeque<(isize, Notice)>> = const { RefCell::new(VecDeque::new()) };
    static VIEWS: RefCell<BTreeMap<isize, Shared>> = const { RefCell::new(BTreeMap::new()) };
    static EXPLORER_STARTED: u32 = {
        let name = wide("TaskbarCreated");
        // SAFETY: the string ends in null.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    };
}

/// Leaves a notice from outside of the window procedure, and wakes the loop.
pub(super) fn push(window: isize, notice: Notice) {
    NOTICES.with_borrow_mut(|notices| notices.push_back((window, notice)));
    // SAFETY: any handle value is accepted.
    unsafe { PostMessageW(window as HWND, WM_NOTICE, 0, 0) };
}

/// Shows a bar `height` units high on every monitor, until `app` or the engine
/// end. `changed` says that there is something new to show.
pub fn run_strips(
    app: &mut impl StripApp,
    height: f32,
    changed: &Signal,
    engine: &Process,
) -> io::Result<()> {
    let _com = Com::start();
    let painter = Painter::new().map_err(io::Error::other)?;
    register_class()?;
    if !app.refresh() {
        return Ok(());
    }
    let mut strips = open_all(height, app, &painter)?;
    let outcome = attend(app, height, changed, engine, &painter, &mut strips);
    close_all(&mut strips);
    outcome
}

fn attend(
    app: &mut impl StripApp,
    height: f32,
    changed: &Signal,
    engine: &Process,
    painter: &Painter,
    strips: &mut Vec<OpenStrip>,
) -> io::Result<()> {
    loop {
        let mut refresh = match wait(changed, engine)? {
            Woken::EngineEnded => return Ok(()),
            Woken::Changed => {
                thread::sleep(GATHER);
                true
            }
            Woken::Minute => true,
            Woken::Message => false,
        };
        dispatch();
        let (mut rebuild, mut explorer) = (false, false);
        while let Some((window, notice)) = NOTICES.with_borrow_mut(VecDeque::pop_front) {
            match notice {
                Notice::Refresh => refresh = true,
                Notice::Rebuild => rebuild = true,
                Notice::Explorer => explorer = true,
                Notice::Close => return Ok(()),
                _ => {
                    let mut all = strips.iter_mut();
                    if let Some(strip) = all.find(|strip| strip.window as isize == window)
                        && let Some(id) = strip.react(notice)
                    {
                        app.activate(&strip.what, id);
                        refresh = true;
                    }
                }
            }
        }
        if refresh && !app.refresh() {
            return Ok(());
        }
        if explorer {
            strips.iter().for_each(OpenStrip::reserve);
        }
        if rebuild && !strips.iter().map(|s| &s.place).eq(&wanted(height)) {
            close_all(strips);
            *strips = open_all(height, app, painter)?;
        }
        if refresh || strips.iter().any(|strip| strip.stale) {
            for strip in strips.iter_mut() {
                strip.draw(app, painter);
            }
        }
    }
}

enum Woken {
    EngineEnded,
    Changed,
    Minute,
    Message,
}

/// Sleeps until there is something to do.
fn wait(changed: &Signal, engine: &Process) -> io::Result<Woken> {
    const ENGINE: u32 = WAIT_OBJECT_0;
    const CHANGED: u32 = WAIT_OBJECT_0 + 1;
    const MESSAGE: u32 = WAIT_OBJECT_0 + 2;
    let handles = [engine.handle(), changed.handle()];
    // Every time zone in use differs from this clock in whole minutes.
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let elapsed = now.unwrap_or_default().as_millis() % 60_000;
    // A bit later, so as not to wake just before the minute changes.
    let rest = 60_000 - elapsed as u32 + 20;
    // SAFETY: the handles are open while their owners live.
    let woken = unsafe {
        MsgWaitForMultipleObjectsEx(
            handles.len() as u32,
            handles.as_ptr(),
            rest,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        )
    };
    match woken {
        ENGINE => Ok(Woken::EngineEnded),
        CHANGED => Ok(Woken::Changed),
        MESSAGE => Ok(Woken::Message),
        WAIT_FAILED => Err(io::Error::last_os_error()),
        _ => Ok(Woken::Minute),
    }
}

fn dispatch() {
    let mut message = MSG::default();
    // SAFETY: `message` is a live local.
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        // SAFETY: filled in by PeekMessageW.
        unsafe { DispatchMessageW(&message) };
    }
}

/// Where a bar has to be.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    monitor: String,
    bounds: Rect,
    /// Pixels per unit.
    scale: f32,
    /// In pixels.
    height: i32,
}

fn wanted(height: f32) -> Vec<Place> {
    let text_scale = preferences().text_scale;
    let place = |monitor: Monitor| {
        let scale = monitor.dpi as f32 / 96.0 * text_scale;
        Place {
            monitor: monitor.name,
            bounds: monitor.bounds,
            scale,
            height: (height * scale).round() as i32,
        }
    };
    let mut places: Vec<Place> = Desktop.monitors().into_iter().map(place).collect();
    places.sort_by(|a, b| a.monitor.cmp(&b.monitor));
    places
}

fn open_all(height: f32, app: &impl StripApp, painter: &Painter) -> io::Result<Vec<OpenStrip>> {
    let strips: io::Result<Vec<_>> = wanted(height).into_iter().map(OpenStrip::open).collect();
    let mut strips = strips?;
    for strip in &mut strips {
        strip.draw(app, painter);
    }
    // Last, because Windows takes its time to rearrange the desktop.
    strips.iter().for_each(OpenStrip::reserve);
    Ok(strips)
}

fn close_all(strips: &mut Vec<OpenStrip>) {
    for strip in strips.iter() {
        // SAFETY: the window belongs to this thread.
        unsafe { ShowWindow(strip.window, SW_HIDE) };
    }
    strips.clear();
}

struct OpenStrip {
    window: HWND,
    what: Strip,
    place: Place,
    canvas: Canvas,
    view: Shared,
    scene: Option<Scene>,
    attention: Attention,
    /// Button where the mouse went down.
    pressed: Option<u32>,
    /// It has to be drawn again.
    stale: bool,
    /// Window that had the focus before the bar.
    before: Option<WindowId>,
}

impl OpenStrip {
    fn open(place: Place) -> io::Result<Self> {
        let Rect { x, y, width, .. } = place.bounds;
        let canvas = Canvas::new(width, place.height)?;
        let (class, title) = (wide(STRIP_CLASS), wide("Rheo"));
        // SAFETY: the strings end in null and outlive the call; null asks for
        // this executable.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                x,
                y,
                width,
                place.height,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let view = Arc::new(Mutex::new(View {
            window: window as isize,
            origin: (x, y),
            size: (width, place.height),
            scale: place.scale,
            name: "Rheo",
            elements: Vec::new(),
            focused: None,
        }));
        VIEWS.with_borrow_mut(|views| views.insert(window as isize, Arc::clone(&view)));
        Ok(Self {
            window,
            what: Strip {
                monitor: place.monitor.clone(),
                width: width as f32 / place.scale,
            },
            place,
            canvas,
            view,
            scene: None,
            attention: Attention::default(),
            pressed: None,
            stale: true,
            before: None,
        })
    }

    fn tell_shell(&self, message: u32, data: &mut APPBARDATA) {
        data.cbSize = size_of::<APPBARDATA>() as u32;
        data.hWnd = self.window;
        // SAFETY: `data` is live and announces its own size.
        unsafe { SHAppBarMessage(message, data) };
    }

    /// Asks Windows for the space of the bar. Windows takes it back as soon as
    /// the window disappears, also if this process is killed.
    fn reserve(&self) {
        let mut data = APPBARDATA {
            uCallbackMessage: WM_APPBAR,
            ..Default::default()
        };
        self.tell_shell(ABM_NEW, &mut data);
        self.reposition();
    }

    fn reposition(&self) {
        let Rect { x, y, width, .. } = self.place.bounds;
        let height = self.place.height;
        let mut data = APPBARDATA {
            uEdge: ABE_TOP,
            ..Default::default()
        };
        data.rc.left = x;
        data.rc.top = y;
        data.rc.right = x + width;
        data.rc.bottom = y + height;
        // Another bar may have taken the edge already.
        self.tell_shell(ABM_QUERYPOS, &mut data);
        data.rc.bottom = data.rc.top + height;
        self.tell_shell(ABM_SETPOS, &mut data);
        let top = data.rc.top;
        let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        // SAFETY: the window belongs to this thread.
        unsafe { SetWindowPos(self.window, HWND_TOPMOST, x, top, width, height, flags) };
        look(&self.view).origin = (x, top);
    }

    /// Returns the button that the user activated, if any.
    fn react(&mut self, notice: Notice) -> Option<u32> {
        let mut attention = self.attention;
        let mut activated = None;
        let at = |x: i32, y: i32| {
            let point = (x as f32 / self.place.scale, y as f32 / self.place.scale);
            self.scene.as_ref().and_then(|scene| scene.button_at(point))
        };
        match notice {
            Notice::Pointer(x, y) => {
                attention.hovered = at(x, y);
                self.notice_exit();
            }
            Notice::PointerLeft => attention.hovered = None,
            Notice::Pressed(x, y) => self.pressed = at(x, y),
            Notice::Released(x, y) => {
                let released = at(x, y);
                activated = self.pressed.take().filter(|id| Some(*id) == released);
            }
            Notice::Activate(id) => activated = Some(id),
            Notice::FocusOn(id) => {
                self.remember_focus();
                if focus(WindowId(self.window as isize)).is_ok() {
                    attention.focused = Some(id);
                }
            }
            Notice::Focused(true) => {
                let first = |scene: &Scene| scene.step(None, Step::First);
                let first = self.scene.as_ref().and_then(first);
                attention.focused = attention.focused.or(first);
            }
            Notice::Focused(false) => attention.focused = None,
            Notice::Key(key) => activated = self.key(key, &mut attention),
            Notice::Covered(covered) => {
                let order = if covered { HWND_BOTTOM } else { HWND_TOPMOST };
                let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
                // SAFETY: the window belongs to this thread.
                unsafe { SetWindowPos(self.window, order, 0, 0, 0, 0, flags) };
            }
            Notice::Reposition => self.reposition(),
            // These are for all the bars, and the loop deals with them.
            Notice::Refresh | Notice::Rebuild | Notice::Explorer | Notice::Close => {}
        }
        if attention != self.attention {
            self.attention = attention;
            self.stale = true;
        }
        activated
    }

    /// Returns the button that the key activates, if any.
    fn key(&mut self, key: u16, attention: &mut Attention) -> Option<u32> {
        // SAFETY: plain value.
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
        let step = match key {
            VK_TAB if shift => Step::Previous,
            VK_RIGHT | VK_DOWN | VK_TAB => Step::Next,
            VK_LEFT | VK_UP => Step::Previous,
            VK_HOME => Step::First,
            VK_END => Step::Last,
            VK_RETURN | VK_SPACE => return attention.focused,
            VK_ESCAPE => {
                // It fails only if that window is gone, and nothing is lost.
                if let Some(before) = self.before.take() {
                    let _ = focus(before);
                }
                return None;
            }
            _ => return None,
        };
        attention.focused = self.scene.as_ref()?.step(attention.focused, step);
        None
    }

    /// Remembers who has the focus, to give it back with Escape.
    fn remember_focus(&mut self) {
        let Some(current) = Desktop.foreground() else {
            return;
        };
        if !VIEWS.with_borrow(|views| views.contains_key(&current.0)) {
            self.before = Some(current);
        }
    }

    /// Asks Windows to say when the mouse leaves.
    fn notice_exit(&self) {
        let mut request = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.window,
            dwHoverTime: 0,
        };
        // SAFETY: `request` is live and announces its own size.
        unsafe { TrackMouseEvent(&mut request) };
    }

    fn draw(&mut self, app: &impl StripApp, painter: &Painter) {
        self.remember_focus();
        self.stale = false;
        let measure = |text: &str| painter.measure(text);
        let mut scene = app.scene(&self.what, self.attention, &measure);
        // The button that had the focus may be gone.
        if let Some(id) = self.attention.focused
            && !scene.has_button(id)
        {
            self.attention.focused = scene.step(None, Step::First);
            scene = app.scene(&self.what, self.attention, &measure);
        }
        if self.scene.as_ref() == Some(&scene) {
            return;
        }
        let drawn = painter.draw(&self.canvas, &scene, self.place.scale);
        if drawn.is_err() || self.canvas.show(self.window).is_err() {
            // The previous image stays until the next change tries again.
            self.scene = None;
            return;
        }
        if self.scene.is_none() {
            // SAFETY: the window belongs to this thread.
            unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
        }
        let (renamed, refocused) = {
            let mut view = look(&self.view);
            let same = |a: &Element, b: &Element| a.id == b.id && a.name == b.name;
            let renamed = view.elements.len() != scene.elements.len()
                || !(view.elements.iter().zip(&scene.elements)).all(|(a, b)| same(a, b));
            let refocused = view.focused != self.attention.focused;
            view.elements.clone_from(&scene.elements);
            view.focused = self.attention.focused;
            (renamed, refocused)
        };
        self.scene = Some(scene);
        if renamed {
            automation::contents_changed(&self.view);
        }
        if refocused {
            automation::focus_changed(&self.view);
        }
    }
}

impl Drop for OpenStrip {
    fn drop(&mut self) {
        self.tell_shell(ABM_REMOVE, &mut APPBARDATA::default());
        VIEWS.with_borrow_mut(|views| views.remove(&(self.window as isize)));
        // SAFETY: created by this thread and destroyed once.
        unsafe { DestroyWindow(self.window) };
    }
}

/// COM, which UI Automation needs on the thread of the windows.
struct Com(bool);

impl Com {
    fn start() -> Self {
        // SAFETY: the reserved argument is null. This thread is ours.
        Self(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the call above.
            unsafe { CoUninitialize() };
        }
    }
}

fn register_class() -> io::Result<()> {
    let class = wide(STRIP_CLASS);
    // SAFETY: null asks for this executable and for the cursors of Windows.
    let (instance, cursor) =
        unsafe { (GetModuleHandleW(null()), LoadCursorW(null_mut(), IDC_ARROW)) };
    let description = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: cursor,
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // SAFETY: `description` and `class` outlive the call.
    if unsafe { RegisterClassExW(&description) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Signed halves of a message parameter.
fn halves(parameter: LPARAM) -> (i32, i32) {
    let half = |shift: u32| i32::from((parameter >> shift) as u16 as i16);
    (half(0), half(16))
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let note = |notice| -> LRESULT {
        NOTICES.with_borrow_mut(|notices| notices.push_back((hwnd as isize, notice)));
        0
    };
    let tell_shell = |message| {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            ..Default::default()
        };
        // SAFETY: `data` is live and announces its own size.
        unsafe { SHAppBarMessage(message, &mut data) };
    };
    let (x, y) = halves(lparam);
    match message {
        WM_MOUSEMOVE => return note(Notice::Pointer(x, y)),
        WM_MOUSELEAVE => return note(Notice::PointerLeft),
        WM_LBUTTONDOWN => return note(Notice::Pressed(x, y)),
        WM_LBUTTONUP => return note(Notice::Released(x, y)),
        WM_KEYDOWN => return note(Notice::Key(wparam as u16)),
        WM_SETFOCUS => return note(Notice::Focused(true)),
        WM_KILLFOCUS => return note(Notice::Focused(false)),
        // A click must not take the focus from the application in use.
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_CLOSE => return note(Notice::Close),
        WM_NOTICE => return 0,
        WM_APPBAR => {
            return match wparam as u32 {
                ABN_POSCHANGED => note(Notice::Reposition),
                ABN_FULLSCREENAPP => note(Notice::Covered(lparam != 0)),
                _ => 0,
            };
        }
        WM_ACTIVATE => tell_shell(ABM_ACTIVATE),
        WM_WINDOWPOSCHANGED => tell_shell(ABM_WINDOWPOSCHANGED),
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            note(Notice::Rebuild);
        }
        WM_SETTINGCHANGE => {
            note(Notice::Refresh);
            note(Notice::Rebuild);
        }
        WM_TIMECHANGE | WM_SYSCOLORCHANGE => {
            note(Notice::Refresh);
        }
        WM_POWERBROADCAST if wparam as u32 == PBT_APMPOWERSTATUSCHANGE => {
            note(Notice::Refresh);
        }
        WM_GETOBJECT if lparam as i32 == UiaRootObjectId => {
            let view = VIEWS.with_borrow(|views| views.get(&(hwnd as isize)).cloned());
            if let Some(view) = view {
                let root = automation::root(&view);
                let window = com::HWND(hwnd);
                let (wparam, lparam) = (com::WPARAM(wparam), com::LPARAM(lparam));
                // SAFETY: forwards what Windows sent, with a live provider.
                return unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &root) }.0;
            }
        }
        _ if message == EXPLORER_STARTED.with(|id| *id) => return note(Notice::Explorer),
        _ => {}
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
