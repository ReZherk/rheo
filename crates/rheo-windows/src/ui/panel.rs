use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::mem::size_of_val;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};

use rheo_core::{Monitor, Platform, Rect, WindowId};
use rheo_render::{Attention, Color, Role, Scene, Step, contrast};
use windows::Win32::UI::Accessibility::{UIA_PaneControlTypeId, UIA_WindowControlTypeId};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, SRCCOPY, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_DOWN, VK_END, VK_ESCAPE, VK_F10, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IsIconic, SW_HIDE, SW_RESTORE,
    SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    SetWindowTextW, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_PAINT,
    WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_SYSKEYDOWN, WS_CAPTION, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
};

use super::automation::{self, Shared, View, look};
use super::paint::{Canvas, Painter};
use super::preferences::preferences;
use super::strip::{
    Notice, VIEWS, WM_MOUSELEAVE, describe, halves, is_repeated_press, note, notice_exit,
    register_class, wheel_steps,
};
use crate::{Desktop, allow_focus_change, focus, wide};

/// Class of the window of the panels of the bar.
pub const PANEL_CLASS: &str = "RheoPanel";
/// Class of the window of the settings.
pub const SETTINGS_CLASS: &str = "RheoSettings";

/// The user closes and minimizes it, but its size is always the same.
const WINDOW_STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

/// Space around the contents, and from the panel to what is near it.
const MARGIN: f32 = 8.0;
const GAP: f32 = 4.0;
/// What an arrow and a step of the wheel add to a slider.
const ARROW: i32 = 5;
const WHEEL: i32 = 2;

/// Fills a panel, or the window of the settings, and does what the user chooses.
pub trait PanelApp {
    /// What to show, or `None` if there is no longer anything.
    fn panel(&self, attention: Attention) -> Option<Scene>;
    /// What the panel is, for screen readers.
    fn panel_name(&self) -> &'static str;
    /// Whether the panel remains open after using a button.
    fn keeps_panel(&self, id: u32) -> bool;
    /// The user chose a button. Unless the panel remains open, it has closed
    /// and the window that was in use has the focus again.
    fn press(&mut self, id: u32);
    /// The user moved a slider. It is not `done` while the mouse holds it.
    fn slide(&mut self, id: u32, amount: u8, done: bool);
    /// The user pressed a key. Returns whether it was waiting for one, and
    /// then it does nothing else.
    fn key(&mut self, _code: u16) -> bool {
        false
    }
}

/// Size of the window of the settings, in logical units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowShape {
    /// Width without borders.
    pub width: f32,
    /// Height without borders or title.
    pub height: f32,
}

/// What is different in a window of its own.
struct Frame {
    shape: WindowShape,
    /// Of its monitor.
    dpi: u32,
    /// It is already where it has to be, and from there the user moves it.
    placed: bool,
}

/// The button from which a panel hangs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Anchor {
    pub(super) strip: isize,
    pub(super) id: u32,
    /// Middle and bottom of the button, in pixels, or its top if the panel
    /// goes above.
    pub(super) point: (i32, i32),
    pub(super) above: bool,
    /// Of the monitor.
    pub(super) bounds: Rect,
    /// Pixels per unit, if it fits under the button.
    pub(super) most: f32,
    /// Pixels per unit in use.
    pub(super) scale: f32,
    /// Width of the panel, in units.
    pub(super) width: f32,
}

thread_local! {
    /// What each window shows.
    static IMAGES: RefCell<BTreeMap<isize, (HDC, i32, i32)>> = const { RefCell::new(BTreeMap::new()) };
}

pub(super) struct OpenPanel {
    pub(super) window: HWND,
    canvas: Option<Canvas>,
    view: Shared,
    scene: Option<Scene>,
    attention: Attention,
    /// Button where the mouse went down.
    pressed: Option<u32>,
    /// Slider that the mouse is moving.
    dragged: Option<u32>,
    anchor: Option<Anchor>,
    /// Window that had the focus before.
    before: Option<WindowId>,
    /// Only in a window that does not hang from a bar.
    frame: Option<Frame>,
}

impl OpenPanel {
    /// Prepares the panel, out of sight.
    pub(super) fn new() -> io::Result<Self> {
        Self::create(None)
    }

    /// Prepares a window of its own, out of sight.
    pub(super) fn window(shape: WindowShape) -> io::Result<Self> {
        Self::create(Some(Frame {
            shape,
            dpi: 96,
            placed: false,
        }))
    }

    fn create(frame: Option<Frame>) -> io::Result<Self> {
        let (class, extended, style, kind) = match frame {
            None => (
                PANEL_CLASS,
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                WS_POPUP,
                UIA_PaneControlTypeId,
            ),
            Some(_) => (SETTINGS_CLASS, 0, WINDOW_STYLE, UIA_WindowControlTypeId),
        };
        register_class(class, window_proc)?;
        let (class, title) = (wide(class), wide("Rheo"));
        // SAFETY: the strings end in null and outlive the calls; null asks for
        // this executable. The attribute receives a live value with its size.
        let window = unsafe {
            let window = CreateWindowExW(
                extended,
                class.as_ptr(),
                title.as_ptr(),
                style,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error());
            }
            let corners = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const corners).cast(),
                size_of_val(&corners) as u32,
            );
            window
        };
        let view = Arc::new(Mutex::new(View {
            window: window as isize,
            origin: (0, 0),
            size: (0, 0),
            scale: 1.0,
            name: "Rheo",
            kind,
            elements: Vec::new(),
            focused: None,
        }));
        VIEWS.with_borrow_mut(|views| views.insert(window as isize, Arc::clone(&view)));
        Ok(Self {
            window,
            canvas: None,
            view,
            scene: None,
            attention: Attention::default(),
            pressed: None,
            dragged: None,
            anchor: None,
            before: None,
            frame,
        })
    }

    /// Opens a window of its own on the monitor of the mouse, or brings it to
    /// the front.
    pub(super) fn open_window(&mut self, app: &impl PanelApp, painter: &Painter) {
        if self.anchor.is_none() && !self.start_window(app, painter) {
            return;
        }
        // SAFETY: the window belongs to this thread.
        unsafe {
            let minimized = IsIconic(self.window) != 0;
            ShowWindow(self.window, if minimized { SW_RESTORE } else { SW_SHOW });
            UpdateWindow(self.window);
        }
        // If Windows refuses, the taskbar shows that it is there.
        let _ = focus(self.id());
    }

    /// Returns whether there is something to show.
    fn start_window(&mut self, app: &impl PanelApp, painter: &Painter) -> bool {
        let monitors = Desktop.monitors();
        let cursor = Desktop.cursor();
        let here = monitors
            .iter()
            .find(|monitor| cursor.is_some_and(|point| holds(monitor.bounds, point)));
        let Some(monitor) = here.or(monitors.first()) else {
            return false;
        };
        let Some(frame) = &mut self.frame else {
            return false;
        };
        frame.dpi = monitor.dpi;
        frame.placed = false;
        let (scale, width) = (fit(frame.shape, monitor), frame.shape.width);
        let room = monitor.work_area;
        self.attention = Attention::default();
        self.scene = None;
        self.anchor = Some(Anchor {
            strip: 0,
            id: 0,
            point: (room.x + room.width / 2, room.y + room.height / 2),
            above: false,
            bounds: room,
            most: scale,
            scale,
            width,
        });
        let name = app.panel_name();
        {
            let mut view = look(&self.view);
            view.scale = scale;
            view.name = name;
        }
        let title = wide(name);
        // SAFETY: the window belongs to this thread and the text ends in null.
        unsafe { SetWindowTextW(self.window, title.as_ptr()) };
        self.draw(app, painter);
        if self.scene.is_none() {
            self.hide();
        }
        self.scene.is_some()
    }

    /// The window is now on a monitor with another scale.
    fn rescale(&mut self, dpi: u32, (x, y): (i32, i32)) {
        let (Some(frame), Some(anchor)) = (&mut self.frame, &mut self.anchor) else {
            return;
        };
        if frame.dpi == dpi {
            return;
        }
        let center = (x + anchor.bounds.width / 4, y + anchor.bounds.height / 4);
        let monitors = Desktop.monitors();
        let mut alike = monitors.iter().filter(|monitor| monitor.dpi == dpi);
        let Some(monitor) = alike
            .clone()
            .find(|monitor| holds(monitor.bounds, center))
            .or_else(|| alike.next())
        else {
            return;
        };
        frame.dpi = dpi;
        anchor.scale = fit(frame.shape, monitor);
        look(&self.view).scale = anchor.scale;
        self.scene = None;
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE;
        // Where Windows proposes, or it could return to the other monitor.
        // SAFETY: the window belongs to this thread.
        unsafe { SetWindowPos(self.window, null_mut(), x, y, 0, 0, flags) };
    }

    /// Button from which it hangs, if it is open.
    pub(super) fn anchor(&self) -> Option<(isize, u32)> {
        self.anchor.map(|anchor| (anchor.strip, anchor.id))
    }

    /// Opens it. `before` is who gets the focus when it closes. With the
    /// keyboard, the first button has the focus from the start.
    pub(super) fn open(
        &mut self,
        app: &impl PanelApp,
        painter: &Painter,
        anchor: Anchor,
        before: Option<WindowId>,
        keyboard: bool,
    ) {
        self.forget_mouse();
        self.attention = Attention::default();
        self.scene = None;
        self.anchor = Some(anchor);
        self.before = before;
        {
            let mut view = look(&self.view);
            view.scale = anchor.scale;
            view.name = app.panel_name();
        }
        if keyboard {
            let scene = app.panel(self.attention);
            self.attention.focused = scene.and_then(|scene| scene.step(None, Step::First));
        }
        self.draw(app, painter);
        if self.scene.is_none() {
            self.hide();
            return;
        }
        // SAFETY: the window belongs to this thread.
        unsafe {
            ShowWindow(self.window, SW_SHOWNOACTIVATE);
            UpdateWindow(self.window);
        }
        // If Windows refuses, the button of the bar still closes it.
        let _ = focus(self.id());
    }

    /// Hides it and returns the focus.
    pub(super) fn close(&mut self) {
        if self.anchor.is_none() {
            return;
        }
        // Before hiding, or Windows would choose a window by itself. It fails
        // only if that window is gone, and then that choice is good enough.
        if let Some(before) = self.before.take() {
            let _ = focus(before);
        }
        self.hide();
    }

    /// Hides it and leaves the focus wherever it is.
    pub(super) fn hide(&mut self) {
        if self.anchor.take().is_none() {
            return;
        }
        self.forget_mouse();
        // SAFETY: the window belongs to this thread.
        unsafe { ShowWindow(self.window, SW_HIDE) };
        automation::publish(&self.view, &[], None);
        if self.frame.is_some() {
            // It is large and seldom used.
            self.forget_image();
            self.canvas = None;
        }
    }

    fn forget_image(&self) {
        IMAGES.with_borrow_mut(|images| images.remove(&(self.window as isize)));
    }

    fn forget_mouse(&mut self) {
        self.pressed = None;
        if self.dragged.take().is_some() {
            // SAFETY: no arguments.
            unsafe { ReleaseCapture() };
        }
    }

    /// Returns whether the user pressed a button, so that what is shown may be
    /// another thing now.
    pub(super) fn react(
        &mut self,
        notice: Notice,
        app: &mut impl PanelApp,
        painter: &Painter,
    ) -> bool {
        let Some(Anchor { scale, .. }) = self.anchor else {
            return false;
        };
        let at = |x: i32, y: i32| {
            let point = (x as f32 / scale, y as f32 / scale);
            self.scene.as_ref().and_then(|scene| scene.button_at(point))
        };
        let mut chosen = None;
        if let Notice::Key(key) = notice
            && app.key(key)
        {
            self.draw(app, painter);
            return true;
        }
        match notice {
            Notice::Pointer(x, y) => {
                if let Some(id) = self.dragged {
                    self.drag(id, x, scale, app, false);
                } else {
                    self.attention.hovered = at(x, y);
                    notice_exit(self.window);
                }
            }
            Notice::PointerLeft => self.attention.hovered = None,
            Notice::Pressed(x, y) => {
                let id = at(x, y);
                if let Some(id) = id.filter(|id| self.amount(*id).is_some()) {
                    // The mouse may leave the window without letting it go.
                    // SAFETY: the window belongs to this thread.
                    unsafe { SetCapture(self.window) };
                    self.dragged = Some(id);
                    self.drag(id, x, scale, app, false);
                } else {
                    self.pressed = id;
                }
            }
            Notice::Released(x, y) => {
                let released = at(x, y);
                if let Some(id) = self.dragged {
                    self.drag(id, x, scale, app, true);
                }
                chosen = self.pressed.filter(|id| Some(*id) == released);
                self.forget_mouse();
            }
            // Where there are several it would not be clear which one moves.
            Notice::Wheel(steps, ..) if self.frame.is_none() => {
                let all = self.scene.iter().flat_map(|scene| &scene.elements);
                let mut sliders = all.filter(|element| matches!(element.role, Role::Slider(_)));
                let only = sliders.next().filter(|_| sliders.next().is_none());
                let only = only.map(|element| element.id);
                let pointed = self.attention.hovered;
                let pointed = pointed.filter(|id| self.amount(*id).is_some());
                if let Some(id) = pointed.or(only) {
                    self.push(id, steps.saturating_mul(WHEEL), app);
                }
            }
            Notice::Key(VK_ESCAPE) | Notice::Dismiss => {
                self.close();
                return false;
            }
            Notice::Key(key) => chosen = self.key(key, app),
            Notice::FocusOn(id) => self.attention.focused = Some(id),
            Notice::Activate(id) => chosen = Some(id),
            Notice::Slide(id, amount) => app.slide(id, amount, true),
            Notice::Moved(x, y) if self.frame.is_some() => look(&self.view).origin = (x, y),
            Notice::Scale(dpi, x, y) => self.rescale(dpi, (x, y)),
            // It may be an old notice, from before it opened again.
            Notice::Focused(false) if self.frame.is_some() => {}
            Notice::Focused(false) if Desktop.foreground() != Some(self.id()) => {
                // The user went elsewhere, and there they stay.
                self.hide();
                return false;
            }
            _ => {}
        }
        // Sliders are not pressed.
        let chosen = chosen.filter(|id| self.amount(*id).is_none());
        if let Some(id) = chosen {
            if !app.keeps_panel(id) {
                // What opens now may take the focus, as this process could.
                allow_focus_change();
                self.close();
                app.press(id);
                return true;
            }
            let before = app.panel_name();
            app.press(id);
            if app.panel_name() != before {
                // Another panel, with other buttons in the same places.
                let keyboard = self.attention.focused.is_some();
                self.attention = Attention::default();
                let scene = app.panel(self.attention).filter(|_| keyboard);
                self.attention.focused = scene.and_then(|scene| scene.step(None, Step::First));
                look(&self.view).name = app.panel_name();
            }
        }
        self.draw(app, painter);
        chosen.is_some()
    }

    /// Returns the button that the key activates, if any.
    fn key(&mut self, key: u16, app: &mut impl PanelApp) -> Option<u32> {
        let focused = self.attention.focused;
        if let Some(id) = focused.filter(|id| self.amount(*id).is_some()) {
            let change = match key {
                VK_LEFT => -ARROW,
                VK_RIGHT => ARROW,
                VK_HOME => -100,
                VK_END => 100,
                _ => 0,
            };
            if change != 0 {
                self.push(id, change, app);
                return None;
            }
        }
        // SAFETY: plain value.
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
        let step = match key {
            VK_TAB if shift => Step::Previous,
            VK_DOWN | VK_RIGHT | VK_TAB => Step::Next,
            VK_UP | VK_LEFT => Step::Previous,
            VK_HOME => Step::First,
            VK_END => Step::Last,
            VK_RETURN | VK_SPACE => return focused,
            _ => return None,
        };
        self.attention.focused = self.scene.as_ref()?.step(focused, step);
        None
    }

    /// Current amount of a slider.
    fn amount(&self, id: u32) -> Option<u8> {
        match self.scene.as_ref()?.element(id)?.role {
            Role::Slider(amount) => Some(amount),
            _ => None,
        }
    }

    /// Adds something to a slider.
    fn push(&self, id: u32, change: i32, app: &mut impl PanelApp) {
        if let Some(amount) = self.amount(id) {
            let amount = i32::from(amount).saturating_add(change).clamp(0, 100);
            app.slide(id, amount as u8, true);
        }
    }

    /// Takes a slider to where the mouse is.
    fn drag(&self, id: u32, x: i32, scale: f32, app: &mut impl PanelApp, done: bool) {
        let slider = self.scene.as_ref().and_then(|scene| scene.element(id));
        if let Some(amount) = slider.map(|slider| slider.amount_at(x as f32 / scale)) {
            app.slide(id, amount, done);
        }
    }

    fn id(&self) -> WindowId {
        WindowId(self.window as isize)
    }

    /// Draws it again if what it shows has changed.
    pub(super) fn draw(&mut self, app: &impl PanelApp, painter: &Painter) {
        let Some(mut anchor) = self.anchor else {
            return;
        };
        let Some(mut scene) = app.panel(self.attention) else {
            self.close();
            return;
        };
        // The button that had the focus may be gone.
        if let Some(id) = self.attention.focused
            && !scene.has_button(id)
        {
            self.attention.focused = scene.step(None, Step::First);
            scene = app.panel(self.attention).unwrap_or(scene);
        }
        if self.scene.as_ref() == Some(&scene) {
            return;
        }
        if self.frame.is_none() {
            // A long panel on a small screen has to be smaller.
            let room = if anchor.above {
                anchor.point.1 - anchor.bounds.y
            } else {
                anchor.bounds.bottom() - anchor.point.1
            };
            anchor.scale = anchor.most.min(room as f32 / (length(&scene) + 2.0 * GAP));
            look(&self.view).scale = anchor.scale;
            self.anchor = Some(anchor);
        }
        if self.paint(&scene, anchor, painter).is_err() {
            // The next change tries again.
            self.scene = None;
            return;
        }
        automation::publish(&self.view, &scene.elements, self.attention.focused);
        self.scene = Some(scene);
    }

    fn paint(&mut self, scene: &Scene, anchor: Anchor, painter: &Painter) -> io::Result<()> {
        let Anchor {
            point,
            above,
            bounds,
            scale,
            width,
            ..
        } = anchor;
        let height = match &self.frame {
            Some(frame) => frame.shape.height,
            None => length(scene),
        };
        let pixels = |units: f32| (units * scale).round() as i32;
        let size = (pixels(width), pixels(height));
        self.forget_image();
        let canvas = match self.canvas.take().filter(|canvas| canvas.size() == size) {
            Some(canvas) => canvas,
            None => Canvas::new(size.0, size.1)?,
        };
        painter
            .draw(&canvas, scene, scale)
            .map_err(io::Error::other)?;
        let image = (canvas.dc(), size.0, size.1);
        IMAGES.with_borrow_mut(|images| images.insert(self.window as isize, image));
        self.canvas = Some(canvas);
        if self.frame.is_some() {
            self.place(anchor, size, scene.background);
            return Ok(());
        }
        // By the button, without leaving the monitor.
        let right = bounds.right() - pixels(MARGIN) - size.0;
        let left = bounds.x + pixels(MARGIN);
        let origin = (
            (point.0 - size.0 / 2).min(right).max(left),
            if above {
                point.1 - pixels(GAP) - size.1
            } else {
                point.1 + pixels(GAP)
            },
        );
        {
            let mut view = look(&self.view);
            view.size = size;
            view.origin = origin;
        }
        let (x, y) = origin;
        // SAFETY: the window belongs to this thread.
        unsafe {
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                x,
                y,
                size.0,
                size.1,
                SWP_NOACTIVATE,
            );
            InvalidateRect(self.window, null(), 0);
        }
        Ok(())
    }

    /// Gives a window of its own the size of its contents and their color. The
    /// first time, it also puts it in the middle of the monitor.
    fn place(&mut self, anchor: Anchor, size: (i32, i32), background: Color) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        let mut outer = RECT {
            right: size.0,
            bottom: size.1,
            ..Default::default()
        };
        let light = Color::rgb(0xFFFFFF);
        let dark = Color::rgb(0x000000);
        let on_dark = contrast(background, light) > contrast(background, dark);
        let [_, red, green, blue] = background.rgb.to_be_bytes();
        let caption = u32::from_le_bytes([red, green, blue, 0]);
        let ink = if on_dark { light.rgb } else { dark.rgb };
        let attributes = [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(on_dark)),
            (DWMWA_CAPTION_COLOR, caption),
            (DWMWA_TEXT_COLOR, ink),
        ];
        // SAFETY: live locals with their sizes, and a window of this thread.
        unsafe {
            for (attribute, value) in attributes {
                let size = size_of_val(&value) as u32;
                DwmSetWindowAttribute(
                    self.window,
                    attribute as u32,
                    (&raw const value).cast(),
                    size,
                );
            }
            AdjustWindowRectExForDpi(&mut outer, WINDOW_STYLE, 0, 0, frame.dpi);
            let (width, height) = (outer.right - outer.left, outer.bottom - outer.top);
            let (x, y) = (anchor.point.0 - width / 2, anchor.point.1 - height / 2);
            let (x, y) = (x.max(anchor.bounds.x), y.max(anchor.bounds.y));
            let mut flags = SWP_NOACTIVATE | SWP_NOZORDER;
            if frame.placed {
                flags |= SWP_NOMOVE;
            }
            SetWindowPos(self.window, null_mut(), x, y, width, height, flags);
            InvalidateRect(self.window, null(), 0);
        }
        frame.placed = true;
        look(&self.view).size = size;
    }
}

/// Pixels per unit that a window has on a monitor: as Windows says, unless it
/// would not fit.
fn fit(shape: WindowShape, monitor: &Monitor) -> f32 {
    const TITLE: f32 = 40.0;
    let usual = monitor.dpi as f32 / 96.0 * preferences().text_scale;
    let room = monitor.work_area;
    usual
        .min(room.width as f32 / shape.width)
        .min(room.height as f32 / (shape.height + TITLE))
}

/// Height of a panel, in units.
fn length(scene: &Scene) -> f32 {
    let bottoms = scene.elements.iter().map(|element| element.area.bottom());
    bottoms.fold(0.0, f32::max) + MARGIN
}

pub(super) fn holds(area: Rect, (x, y): (i32, i32)) -> bool {
    (area.x..area.right()).contains(&x) && (area.y..area.bottom()).contains(&y)
}

impl Drop for OpenPanel {
    fn drop(&mut self) {
        VIEWS.with_borrow_mut(|views| views.remove(&(self.window as isize)));
        // SAFETY: created by this thread and destroyed once, before the image
        // that it shows.
        unsafe { DestroyWindow(self.window) };
        self.forget_image();
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let note = |notice| note(hwnd, notice);
    let (x, y) = halves(lparam);
    match message {
        WM_MOUSEMOVE => return note(Notice::Pointer(x, y)),
        WM_MOUSELEAVE => return note(Notice::PointerLeft),
        WM_LBUTTONDOWN => return note(Notice::Pressed(x, y)),
        WM_LBUTTONUP => return note(Notice::Released(x, y)),
        WM_MOUSEWHEEL => return note(Notice::Wheel(wheel_steps(wparam), x, y)),
        // Held down, Enter would press whatever comes next too.
        WM_KEYDOWN if is_repeated_press(wparam, lparam) => return 0,
        WM_KEYDOWN => return note(Notice::Key(wparam as u16)),
        // Windows keeps it for the menus, and here there are none.
        WM_SYSKEYDOWN if wparam as u16 == VK_F10 => return note(Notice::Key(VK_F10)),
        // Closing this window alone would leave the bar without panels.
        WM_CLOSE => return note(Notice::Dismiss),
        WM_ACTIVATE if wparam as u32 & 0xFFFF == WA_INACTIVE => {
            note(Notice::Focused(false));
        }
        // The place of the contents, without the title.
        WM_MOVE => {
            note(Notice::Moved(x, y));
        }
        WM_DPICHANGED if lparam != 0 => {
            // SAFETY: with this message comes the rectangle that Windows proposes.
            let proposed = unsafe { *(lparam as *const RECT) };
            let dpi = wparam as u32 & 0xFFFF;
            return note(Notice::Scale(dpi, proposed.left, proposed.top));
        }
        // Without bars nobody else would notice.
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            note(Notice::Refresh);
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let image = IMAGES.with_borrow(|images| images.get(&(hwnd as isize)).copied());
            let (image, width, height) = image.unwrap_or((null_mut(), 0, 0));
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: `paint` is live, and the image is kept while it is here.
            unsafe {
                let dc = BeginPaint(hwnd, &mut paint);
                BitBlt(dc, 0, 0, width, height, image, 0, 0, SRCCOPY);
                EndPaint(hwnd, &paint);
            }
            return 0;
        }
        _ => {}
    }
    if let Some(answer) = describe(hwnd, message, wparam, lparam) {
        return answer;
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
