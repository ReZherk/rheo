use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rheo_core::{Monitor, Platform, Rect, WindowId};
use rheo_render::{Attention, Scene, Step};
use windows::Win32::Foundation as com;
use windows::Win32::UI::Accessibility::{UIA_ToolBarControlTypeId, UiaReturnRawElementProvider};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::INFINITE;
use windows_sys::Win32::UI::Accessibility::UiaRootObjectId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_APPS, VK_DOWN, VK_END, VK_ESCAPE,
    VK_F10, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA, SHAppBarMessage,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_BOTTOM, HWND_TOPMOST,
    IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PBT_APMPOWERSTATUSCHANGE, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT, RegisterClassExW,
    RegisterWindowMessageW, SC_CLOSE, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage, WM_ACTIVATE, WM_APP,
    WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_GETOBJECT, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST,
    WM_RBUTTONUP, WM_SETFOCUS, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_SYSCOMMAND, WM_SYSKEYDOWN,
    WM_TIMECHANGE, WM_WINDOWPOSCHANGED, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::automation::{self, Shared, View, look};
use super::guide::{self, Glance, OpenGuide};
use super::paint::{Canvas, Painter};
use super::palette::{self, OpenPalette, PaletteApp, PaletteShape};
use super::panel::{Anchor, OpenPanel, PanelApp, WindowShape, holds};
use super::preferences::preferences;
use crate::{Desktop, Process, Signal, focus, wide};

/// Class of the windows of the bar.
pub const STRIP_CLASS: &str = "RheoBar";
/// Class of the window of the dock.
pub const DOCK_CLASS: &str = "RheoDock";

const WM_APPBAR: u32 = WM_APP + 1;
const WM_NOTICE: u32 = WM_APP + 2;
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;

/// Changes come in groups; looking once at all of them is enough.
const GATHER: Duration = Duration::from_millis(15);

/// A bar at the top of a monitor, or the dock.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// Device name of the monitor.
    pub monitor: String,
    /// Width in logical units.
    pub width: f32,
    /// It is the dock, at the bottom.
    pub dock: bool,
}

/// Sizes of the bars, the panels and the dock, in logical units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripShape {
    /// Height of the bars.
    pub height: f32,
    /// Width of the panels.
    pub panel_width: f32,
    /// The dock.
    pub dock: DockShape,
}

/// Size of the dock, in logical units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockShape {
    /// Height of everything that it may draw.
    pub height: f32,
    /// Part of it that windows leave free.
    pub reserved: f32,
}

/// Fills the bars and reacts to them.
pub trait StripApp {
    /// Looks again at everything that the bars show. Returns what is wanted
    /// from now on.
    fn refresh(&mut self) -> Wanted;
    /// What to show on a bar. `measure` says how wide a text is.
    fn scene(&self, strip: &Strip, attention: Attention, measure: &dyn Fn(&str) -> f32) -> Scene;
    /// The user activated a button, or asked for its menu. Returns whether to
    /// show a panel under it, which [`PanelApp`] then fills.
    fn activate(&mut self, strip: &Strip, id: u32, menu: bool) -> bool;
    /// The user turned the wheel of the mouse over a button. Up is positive.
    fn wheel(&mut self, strip: &Strip, id: u32, steps: i32);
    /// The engine wants the control center on a monitor, with a bar or without
    /// it. [`PanelApp`] fills it. Returns the button it would hang from.
    fn control(&mut self, monitor: &str) -> u32;
    /// The panel is no longer open.
    fn panel_closed(&mut self);
    /// The shortcuts that there are, to be read at a glance.
    fn guide(&mut self) -> Option<Glance>;
}

/// Has the contents of the window of the settings.
pub trait WindowApp {
    /// The window is about to open, or to come to the front.
    fn window_opening(&mut self);
    /// What fills it.
    fn window(&mut self) -> &mut impl PanelApp;
}

/// What the engine wants from this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// The bars, the dock or both, with the launcher in reserve.
    Strips {
        /// A bar on every monitor.
        bars: bool,
        /// The dock on the main one.
        dock: bool,
    },
    /// Only the launcher, in reserve.
    Launcher,
    /// Nothing more: it has to end.
    Nothing,
}

/// How the engine wakes this process.
#[derive(Debug)]
pub struct Signals {
    /// There is something new to show.
    pub changed: Signal,
    /// The launcher has to open, or to close.
    pub launcher: Signal,
    /// The control center has to open, or to close.
    pub control: Signal,
    /// The guide of shortcuts has to appear.
    pub guide: Signal,
    /// The guide of shortcuts has to go.
    pub guide_end: Signal,
    /// The window of the settings has to open.
    pub settings: Signal,
}

/// Something that happened to a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Notice {
    /// The user closed the window, not what is in it.
    Dismiss,
    Pointer(i32, i32),
    PointerLeft,
    Pressed(i32, i32),
    Released(i32, i32),
    /// The other button of the mouse, already released.
    Menu(i32, i32),
    /// Steps of the wheel, up being positive, and where.
    Wheel(i32, i32, i32),
    Key(u16),
    /// The text field has another text.
    Typed,
    Focused(bool),
    /// Asked by a screen reader, as is the next one.
    FocusOn(u32),
    Activate(u32),
    /// Asked by a screen reader: the amount of a slider.
    Slide(u32, u8),
    /// Where the contents of the window are now.
    Moved(i32, i32),
    /// Another scale, in dots per inch, and where Windows proposes to be.
    Scale(u32, i32, i32),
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
    pub(super) static VIEWS: RefCell<BTreeMap<isize, Shared>> = const { RefCell::new(BTreeMap::new()) };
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

/// Shows a bar on every monitor, the dock and the launcher when the engine says,
/// until there is nothing more to do or the engine ends.
pub fn run_ui(
    app: &mut (impl StripApp + PaletteApp + PanelApp + WindowApp),
    strip: StripShape,
    shape: PaletteShape,
    window: WindowShape,
    signals: &Signals,
    engine: &Process,
) -> io::Result<()> {
    let _com = Com::start();
    let painter = Painter::new().map_err(io::Error::other)?;
    register_class(STRIP_CLASS, window_proc)?;
    register_class(DOCK_CLASS, window_proc)?;
    guide::register()?;
    let mut surfaces = Surfaces {
        height: strip.height,
        dock: strip.dock,
        panel_width: strip.panel_width,
        painter,
        strips: Vec::new(),
        palette: OpenPalette::new(shape)?,
        panel: OpenPanel::new()?,
        window: OpenPanel::window(window)?,
        guide: None,
    };
    let outcome = surfaces.attend(app, signals, engine);
    close_all(&mut surfaces.strips);
    outcome
}

struct Surfaces {
    /// Of the bars.
    height: f32,
    dock: DockShape,
    panel_width: f32,
    painter: Painter,
    strips: Vec<OpenStrip>,
    palette: OpenPalette,
    panel: OpenPanel,
    /// The one of the settings.
    window: OpenPanel,
    guide: Option<OpenGuide>,
}

impl Surfaces {
    fn attend(
        &mut self,
        app: &mut (impl StripApp + PaletteApp + PanelApp + WindowApp),
        signals: &Signals,
        engine: &Process,
    ) -> io::Result<()> {
        let (mut refresh, mut toggle, mut settings, mut control) = (true, false, false, false);
        let mut panel_open = false;
        // What was wanted the last time.
        let (mut bars, mut dock) = (false, false);
        loop {
            let mut rebuild = false;
            while let Some((window, notice)) = NOTICES.with_borrow_mut(VecDeque::pop_front) {
                match notice {
                    Notice::Refresh => refresh = true,
                    Notice::Rebuild => rebuild = true,
                    Notice::Explorer => self.strips.iter().for_each(OpenStrip::reserve),
                    Notice::Close => return Ok(()),
                    _ if window == self.palette.window as isize => {
                        self.palette.react(notice, app, &self.painter);
                    }
                    _ if window == self.panel.window as isize => {
                        refresh |= self.panel.react(notice, app, &self.painter);
                    }
                    _ if window == self.window.window as isize => {
                        refresh |= self.window.react(notice, app.window(), &self.painter);
                    }
                    _ => refresh |= self.attend_strip(window, notice, app),
                }
            }
            if refresh {
                let now = match app.refresh() {
                    Wanted::Nothing => return Ok(()),
                    Wanted::Launcher => (false, false),
                    Wanted::Strips { bars, dock } => (bars, dock),
                };
                rebuild |= now != (bars, dock);
                (bars, dock) = now;
            }
            if rebuild || ((bars || dock) && self.strips.is_empty()) {
                let mut places = Vec::new();
                if bars {
                    places = wanted(self.height);
                }
                if dock {
                    places.extend(dock_place(self.dock));
                }
                self.rearrange(places, app)?;
            }
            if settings {
                app.window_opening();
                self.window.open_window(app.window(), &self.painter);
            }
            if control {
                self.toggle_control(app);
            }
            if toggle {
                self.palette.toggle(app, &self.painter);
            }
            if refresh || self.strips.iter().any(|strip| strip.stale) {
                for strip in &mut self.strips {
                    strip.draw(app, &self.painter);
                }
                self.palette.draw(app, &self.painter);
                self.panel.draw(app, &self.painter);
                self.window.draw(app.window(), &self.painter);
            }
            let was_open = std::mem::replace(&mut panel_open, self.panel.anchor().is_some());
            if was_open && !panel_open {
                app.panel_closed();
            }
            (refresh, toggle, settings, control) = match wait(signals, engine, bars)? {
                Woken::EngineEnded => return Ok(()),
                Woken::Changed => {
                    thread::sleep(GATHER);
                    (true, false, false, false)
                }
                // It asks by itself for what it needs.
                Woken::Launcher => (false, true, false, false),
                Woken::Settings => (true, false, true, false),
                Woken::Control => (true, false, false, true),
                Woken::Guide(true) => {
                    self.show_guide(app);
                    (false, false, false, false)
                }
                Woken::Guide(false) => {
                    self.guide = None;
                    (false, false, false, false)
                }
                Woken::Minute => (true, false, false, false),
                Woken::Message => (false, false, false, false),
            };
            dispatch();
        }
    }
}

impl Surfaces {
    /// Closes the bars that are no longer wanted and opens those that are
    /// missing. The others remain, so that windows do not move for nothing.
    fn rearrange(&mut self, places: Vec<Place>, app: &impl StripApp) -> io::Result<()> {
        let all = std::mem::take(&mut self.strips).into_iter();
        let (kept, mut closed): (Vec<_>, Vec<_>) =
            all.partition(|strip| places.contains(&strip.place));
        self.strips = kept;
        let is_open = |place: &Place| self.strips.iter().any(|strip| strip.place == *place);
        let missing: Vec<Place> = places.into_iter().filter(|p| !is_open(p)).collect();
        // Without bars, a panel may still be open by itself.
        if !closed.is_empty() || (!missing.is_empty() && !self.strips.is_empty()) {
            self.panel.hide();
        }
        close_all(&mut closed);
        self.strips.extend(open_all(missing, app, &self.painter)?);
        Ok(())
    }

    /// Returns whether something may have changed.
    fn attend_strip(
        &mut self,
        window: isize,
        notice: Notice,
        app: &mut (impl StripApp + PanelApp),
    ) -> bool {
        let mut all = self.strips.iter_mut();
        let Some(strip) = all.find(|strip| strip.window as isize == window) else {
            return false;
        };
        let (id, menu) = match strip.react(notice) {
            None => return false,
            Some(Reaction::Wheel(id, steps)) => {
                app.wheel(&strip.what, id, steps);
                return true;
            }
            Some(Reaction::Press(id)) => (id, false),
            Some(Reaction::Menu(id)) => (id, true),
        };
        if self.panel.anchor() == Some((window, id)) {
            self.panel.close();
            return true;
        }
        if !app.activate(&strip.what, id, menu) {
            self.panel.hide();
            return true;
        }
        let Some(anchor) = strip.anchor(id, self.panel_width) else {
            return true;
        };
        let keyboard = strip.attention.focused.is_some();
        strip.remember_focus();
        let before = strip.before;
        self.panel
            .open(app, &self.painter, anchor, before, keyboard);
        true
    }
}

impl Surfaces {
    /// Shows the shortcuts where the mouse is. If it fails, they are still in
    /// the settings.
    fn show_guide(&mut self, app: &mut impl StripApp) {
        let monitors = Desktop.monitors();
        let cursor = Desktop.cursor();
        let mut all = monitors.iter();
        let here = all.find(|monitor| cursor.is_some_and(|point| holds(monitor.bounds, point)));
        if let (Some(monitor), Some(glance)) = (here.or(monitors.first()), app.guide()) {
            self.guide = OpenGuide::open(&glance, monitor, &self.painter).ok();
        }
    }

    /// Opens the control center where the mouse is, or closes it.
    fn toggle_control(&mut self, app: &mut (impl StripApp + PanelApp)) {
        let cursor = Desktop.cursor();
        let places = wanted(self.height);
        let mut all = places.iter();
        let here = all.find(|place| cursor.is_some_and(|point| holds(place.bounds, point)));
        let Some(place) = here.or(places.first()) else {
            return;
        };
        let open = self.panel.anchor();
        let button = app.control(&place.monitor);
        if open.is_some_and(|(_, id)| id == button) {
            self.panel.close();
            return;
        }
        let mut strips = self.strips.iter_mut();
        let strip = strips.find(|strip| !strip.what.dock && strip.place.monitor == place.monitor);
        let mut before = Desktop.foreground().filter(|id| !is_ours(*id));
        let mut top = place.bounds.y;
        let mut anchor = None;
        if let Some(strip) = strip {
            strip.remember_focus();
            before = strip.before;
            top = look(&strip.view).origin.1 + strip.place.height;
            anchor = strip.anchor(button, self.panel_width);
        }
        // Without its button, in the corner where it would be.
        let anchor = anchor.unwrap_or(Anchor {
            strip: 0,
            id: button,
            point: (place.bounds.right(), top),
            above: false,
            bounds: place.bounds,
            most: place
                .scale
                .min(place.bounds.width as f32 / self.panel_width),
            scale: place.scale,
            width: self.panel_width,
        });
        self.panel.open(app, &self.painter, anchor, before, true);
    }
}

/// Whether a window belongs to the bar or to anything that opens from it.
fn is_ours(id: WindowId) -> bool {
    VIEWS.with_borrow(|views| views.contains_key(&id.0))
}

/// What the user did to a button of a bar.
enum Reaction {
    Press(u32),
    Menu(u32),
    Wheel(u32, i32),
}

enum Woken {
    EngineEnded,
    Changed,
    Launcher,
    Settings,
    Control,
    /// Whether it appears or goes.
    Guide(bool),
    Minute,
    Message,
}

/// Sleeps until there is something to do. Only the bars have a clock.
fn wait(signals: &Signals, engine: &Process, clock: bool) -> io::Result<Woken> {
    const ENGINE: u32 = WAIT_OBJECT_0;
    const CHANGED: u32 = WAIT_OBJECT_0 + 1;
    const LAUNCHER: u32 = WAIT_OBJECT_0 + 2;
    const SETTINGS: u32 = WAIT_OBJECT_0 + 3;
    const CONTROL: u32 = WAIT_OBJECT_0 + 4;
    // In this order: if both wait, it appears and goes.
    const GUIDE: u32 = WAIT_OBJECT_0 + 5;
    const GUIDE_END: u32 = WAIT_OBJECT_0 + 6;
    const MESSAGE: u32 = WAIT_OBJECT_0 + 7;
    let handles = [
        engine.handle(),
        signals.changed.handle(),
        signals.launcher.handle(),
        signals.settings.handle(),
        signals.control.handle(),
        signals.guide.handle(),
        signals.guide_end.handle(),
    ];
    // Every time zone in use differs from this clock in whole minutes.
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let elapsed = now.unwrap_or_default().as_millis() % 60_000;
    // A bit later, so as not to wake just before the minute changes.
    let rest = if clock {
        60_000 - elapsed as u32 + 20
    } else {
        INFINITE
    };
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
        LAUNCHER => Ok(Woken::Launcher),
        SETTINGS => Ok(Woken::Settings),
        CONTROL => Ok(Woken::Control),
        GUIDE => Ok(Woken::Guide(true)),
        GUIDE_END => Ok(Woken::Guide(false)),
        MESSAGE => Ok(Woken::Message),
        WAIT_FAILED => Err(io::Error::last_os_error()),
        _ => Ok(Woken::Minute),
    }
}

fn dispatch() {
    let mut message = MSG::default();
    // SAFETY: `message` is a live local.
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        if palette::intercept(&message) {
            continue;
        }
        // SAFETY: filled in by PeekMessageW.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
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
    /// Part of it that windows leave free, also in pixels.
    reserved: i32,
    dock: bool,
}

fn wanted(height: f32) -> Vec<Place> {
    let text_scale = preferences().text_scale;
    let place = |monitor: Monitor| {
        let scale = monitor.dpi as f32 / 96.0 * text_scale;
        let height = (height * scale).round() as i32;
        Place {
            monitor: monitor.name,
            bounds: monitor.bounds,
            scale,
            height,
            reserved: height,
            dock: false,
        }
    };
    let mut places: Vec<Place> = Desktop.monitors().into_iter().map(place).collect();
    places.sort_by(|a, b| a.monitor.cmp(&b.monitor));
    places
}

/// Where the dock goes: at the bottom of the main monitor.
fn dock_place(shape: DockShape) -> Option<Place> {
    let monitor = Desktop.monitors().into_iter().find(|one| one.primary)?;
    let scale = monitor.dpi as f32 / 96.0 * preferences().text_scale;
    let pixels = |units: f32| (units * scale).round() as i32;
    Some(Place {
        monitor: monitor.name,
        bounds: monitor.bounds,
        scale,
        height: pixels(shape.height),
        reserved: pixels(shape.reserved),
        dock: true,
    })
}

fn open_all(
    places: Vec<Place>,
    app: &impl StripApp,
    painter: &Painter,
) -> io::Result<Vec<OpenStrip>> {
    let strips: io::Result<Vec<_>> = places.into_iter().map(OpenStrip::open).collect();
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
    /// Something full screen is in front.
    covered: bool,
    /// Window that had the focus before the bar.
    before: Option<WindowId>,
}

impl OpenStrip {
    fn open(place: Place) -> io::Result<Self> {
        let Rect { x, width, .. } = place.bounds;
        let (class, y) = if place.dock {
            (DOCK_CLASS, place.bounds.bottom() - place.height)
        } else {
            (STRIP_CLASS, place.bounds.y)
        };
        let canvas = Canvas::new(width, place.height)?;
        let (class, title) = (wide(class), wide("Rheo"));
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
            name: if place.dock { "Dock" } else { "Rheo" },
            kind: UIA_ToolBarControlTypeId,
            elements: Vec::new(),
            focused: None,
        }));
        VIEWS.with_borrow_mut(|views| views.insert(window as isize, Arc::clone(&view)));
        Ok(Self {
            window,
            what: Strip {
                monitor: place.monitor.clone(),
                width: width as f32 / place.scale,
                dock: place.dock,
            },
            place,
            canvas,
            view,
            scene: None,
            attention: Attention::default(),
            pressed: None,
            stale: true,
            covered: false,
            before: None,
        })
    }

    /// Where a panel hangs from a button, if it is in sight.
    fn anchor(&self, id: u32, width: f32) -> Option<Anchor> {
        let area = self.scene.as_ref()?.element(id)?.area;
        let scale = self.place.scale;
        let (x, y) = look(&self.view).origin;
        let most = scale.min(self.place.bounds.width as f32 / width);
        let edge = if self.place.dock {
            (area.top * scale) as i32
        } else {
            self.place.height
        };
        Some(Anchor {
            strip: self.window as isize,
            id,
            point: (
                x + ((area.left + area.width / 2.0) * scale) as i32,
                y + edge,
            ),
            above: self.place.dock,
            bounds: self.place.bounds,
            most,
            scale: most,
            width,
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
        let Place {
            bounds,
            height,
            reserved,
            dock,
            ..
        } = self.place;
        let Rect { x, y, width, .. } = bounds;
        let mut data = APPBARDATA {
            uEdge: if dock { ABE_BOTTOM } else { ABE_TOP },
            ..Default::default()
        };
        data.rc.left = x;
        data.rc.right = x + width;
        if dock {
            data.rc.top = bounds.bottom() - reserved;
            data.rc.bottom = bounds.bottom();
        } else {
            data.rc.top = y;
            data.rc.bottom = y + reserved;
        }
        // Another bar, such as the taskbar, may have taken the edge already.
        self.tell_shell(ABM_QUERYPOS, &mut data);
        if dock {
            data.rc.top = data.rc.bottom - reserved;
        } else {
            data.rc.bottom = data.rc.top + reserved;
        }
        self.tell_shell(ABM_SETPOS, &mut data);
        let top = if dock {
            data.rc.bottom - height
        } else {
            data.rc.top
        };
        let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        // SAFETY: the window belongs to this thread.
        unsafe { SetWindowPos(self.window, self.depth(), x, top, width, height, flags) };
        look(&self.view).origin = (x, top);
    }

    fn depth(&self) -> HWND {
        if self.covered {
            HWND_BOTTOM
        } else {
            HWND_TOPMOST
        }
    }

    /// Returns what the user did to a button, if anything.
    fn react(&mut self, notice: Notice) -> Option<Reaction> {
        let mut attention = self.attention;
        let mut activated = None;
        let mut other = None;
        let at = |x: i32, y: i32| {
            let point = (x as f32 / self.place.scale, y as f32 / self.place.scale);
            self.scene.as_ref().and_then(|scene| scene.button_at(point))
        };
        match notice {
            Notice::Pointer(x, y) => {
                attention.hovered = at(x, y);
                notice_exit(self.window);
            }
            Notice::PointerLeft => attention.hovered = None,
            Notice::Pressed(x, y) => self.pressed = at(x, y),
            Notice::Released(x, y) => {
                let released = at(x, y);
                activated = self.pressed.take().filter(|id| Some(*id) == released);
            }
            Notice::Menu(x, y) => other = at(x, y).map(Reaction::Menu),
            Notice::Wheel(steps, x, y) => {
                // This notice comes with a place on the screen.
                let (left, top) = look(&self.view).origin;
                let id = at(x - left, y - top);
                other = id.map(|id| Reaction::Wheel(id, steps));
            }
            Notice::Key(VK_APPS) => other = attention.focused.map(Reaction::Menu),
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
                self.covered = covered;
                let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
                // SAFETY: the window belongs to this thread.
                unsafe { SetWindowPos(self.window, self.depth(), 0, 0, 0, 0, flags) };
            }
            Notice::Reposition => self.reposition(),
            // These are for all the bars, and the loop deals with them.
            Notice::Refresh | Notice::Rebuild | Notice::Explorer | Notice::Close => {}
            // Bars have no text field and no sliders, and only Windows moves them.
            Notice::Typed | Notice::Slide(..) | Notice::Moved(..) | Notice::Scale(..) => {}
            Notice::Dismiss => {}
        }
        if attention != self.attention {
            self.attention = attention;
            self.stale = true;
        }
        other.or(activated.map(Reaction::Press))
    }

    /// Returns the button that the key activates, if any.
    fn key(&mut self, key: u16, attention: &mut Attention) -> Option<u32> {
        let shift = is_shift_held();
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
        if !is_ours(current) {
            self.before = Some(current);
        }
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
        automation::publish(&self.view, &scene.elements, self.attention.focused);
        self.scene = Some(scene);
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

/// Asks Windows to say when the mouse leaves a window.
pub(super) fn notice_exit(window: HWND) {
    let mut request = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: `request` is live and announces its own size.
    unsafe { TrackMouseEvent(&mut request) };
}

/// Function that receives the messages of a window.
type Procedure = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

pub(super) fn register_class(name: &str, procedure: Procedure) -> io::Result<()> {
    let class = wide(name);
    // SAFETY: null asks for this executable and for the cursors of Windows.
    let (instance, cursor) =
        unsafe { (GetModuleHandleW(null()), LoadCursorW(null_mut(), IDC_ARROW)) };
    let description = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(procedure),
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
pub(super) fn halves(parameter: LPARAM) -> (i32, i32) {
    let half = |shift: u32| i32::from((parameter >> shift) as u16 as i16);
    (half(0), half(16))
}

/// Steps of the wheel of the mouse. Precise wheels send fractions of a step,
/// which add up until they make one.
pub(super) fn wheel_steps(parameter: WPARAM) -> i32 {
    const STEP: i32 = 120;
    thread_local! {
        static REST: Cell<i32> = const { Cell::new(0) };
    }
    let turned = i32::from((parameter >> 16) as u16 as i16);
    // What was left from turning the other way does not count.
    let before = REST.get();
    let rest = if before.signum() == -turned.signum() {
        turned
    } else {
        before + turned
    };
    REST.set(rest % STEP);
    rest / STEP
}

fn is_shift_held() -> bool {
    // SAFETY: plain value.
    unsafe { GetKeyState(i32::from(VK_SHIFT)) < 0 }
}

/// Whether Enter or the space bar is still down from before.
pub(super) fn is_repeated_press(key: WPARAM, details: LPARAM) -> bool {
    details & (1 << 30) != 0 && matches!(key as u16, VK_RETURN | VK_SPACE)
}

/// Writes down a notice from inside of a window procedure.
pub(super) fn note(window: HWND, notice: Notice) -> LRESULT {
    NOTICES.with_borrow_mut(|notices| notices.push_back((window as isize, notice)));
    0
}

/// Answers a screen reader that asks what is in a window.
pub(super) fn describe(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    if message != WM_GETOBJECT || lparam as i32 != UiaRootObjectId {
        return None;
    }
    let view = VIEWS.with_borrow(|views| views.get(&(hwnd as isize)).cloned())?;
    let root = automation::root(&view);
    let window = com::HWND(hwnd);
    let (wparam, lparam) = (com::WPARAM(wparam), com::LPARAM(lparam));
    // SAFETY: forwards what Windows sent, with a live provider.
    Some(unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &root) }.0)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let note = |notice| note(hwnd, notice);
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
        WM_RBUTTONUP => return note(Notice::Menu(x, y)),
        WM_MOUSEWHEEL => return note(Notice::Wheel(wheel_steps(wparam), x, y)),
        // Held down, it would turn things on and off again and again.
        WM_KEYDOWN if is_repeated_press(wparam, lparam) => return 0,
        WM_KEYDOWN => return note(Notice::Key(wparam as u16)),
        WM_SYSKEYDOWN if wparam as u16 == VK_F10 && is_shift_held() => {
            return note(Notice::Key(VK_APPS));
        }
        // With Alt+F4. The bar is turned off in other places.
        WM_SYSCOMMAND if wparam as u32 & 0xFFF0 == SC_CLOSE => return 0,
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
        _ if message == EXPLORER_STARTED.with(|id| *id) => return note(Notice::Explorer),
        _ => {}
    }
    if let Some(answer) = describe(hwnd, message, wparam, lparam) {
        return answer;
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
