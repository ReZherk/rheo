use std::cell::Cell;
use std::io;
use std::mem::size_of_val;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};

use rheo_core::{Platform, Rect, WindowId};
use rheo_render::{Attention, Role, Scene, Step};
use windows::Win32::UI::Accessibility::UIA_PaneControlTypeId;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, SRCCOPY, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::automation::{self, Shared, View, look};
use super::paint::{Canvas, Painter};
use super::strip::{
    Notice, VIEWS, WM_MOUSELEAVE, describe, halves, note, notice_exit, register_class, wheel_steps,
};
use crate::{Desktop, allow_focus_change, focus, wide};

/// Class of the window of the panels of the bar.
pub const PANEL_CLASS: &str = "RheoPanel";

/// Space around the contents, and from the panel to what is near it.
const MARGIN: f32 = 8.0;
const GAP: f32 = 4.0;
/// What an arrow and a step of the wheel add to a slider.
const ARROW: i32 = 5;
const WHEEL: i32 = 2;

/// Fills the panel that drops down from a bar, and does what the user chooses.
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
    /// The user moved a slider.
    fn slide(&mut self, id: u32, amount: u8);
}

/// The button from which a panel hangs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Anchor {
    pub(super) strip: isize,
    pub(super) id: u32,
    /// Middle and bottom of the button, in pixels.
    pub(super) point: (i32, i32),
    /// Of the monitor.
    pub(super) bounds: Rect,
    /// Pixels per unit.
    pub(super) scale: f32,
    /// Width of the panel, in units.
    pub(super) width: f32,
}

thread_local! {
    /// What the window shows.
    static IMAGE: Cell<(HDC, i32, i32)> = const { Cell::new((null_mut(), 0, 0)) };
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
}

impl OpenPanel {
    /// Prepares the panel, out of sight.
    pub(super) fn new() -> io::Result<Self> {
        register_class(PANEL_CLASS, window_proc)?;
        let (class, title) = (wide(PANEL_CLASS), wide("Rheo"));
        // SAFETY: the strings end in null and outlive the calls; null asks for
        // this executable. The attribute receives a live value with its size.
        let window = unsafe {
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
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
            kind: UIA_PaneControlTypeId,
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
        })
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
        match notice {
            Notice::Pointer(x, y) => {
                if let Some(id) = self.dragged {
                    self.drag(id, x, scale, app);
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
                    self.drag(id, x, scale, app);
                } else {
                    self.pressed = id;
                }
            }
            Notice::Released(x, y) => {
                let released = at(x, y);
                chosen = self.pressed.filter(|id| Some(*id) == released);
                self.forget_mouse();
            }
            Notice::Wheel(steps, ..) => {
                let mut all = self.scene.iter().flat_map(|scene| &scene.elements);
                let slider = all.find(|element| matches!(element.role, Role::Slider(_)));
                if let Some(id) = slider.map(|element| element.id) {
                    self.push(id, steps.saturating_mul(WHEEL), app);
                }
            }
            Notice::Key(VK_ESCAPE) => {
                self.close();
                return false;
            }
            Notice::Key(key) => chosen = self.key(key, app),
            Notice::FocusOn(id) => self.attention.focused = Some(id),
            Notice::Activate(id) => chosen = Some(id),
            Notice::Slide(id, amount) => app.slide(id, amount),
            // It may be an old notice, from before it opened again.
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
            app.press(id);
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
            app.slide(id, amount as u8);
        }
    }

    /// Takes a slider to where the mouse is.
    fn drag(&self, id: u32, x: i32, scale: f32, app: &mut impl PanelApp) {
        let slider = self.scene.as_ref().and_then(|scene| scene.element(id));
        if let Some(amount) = slider.map(|slider| slider.amount_at(x as f32 / scale)) {
            app.slide(id, amount);
        }
    }

    fn id(&self) -> WindowId {
        WindowId(self.window as isize)
    }

    /// Draws it again if what it shows has changed.
    pub(super) fn draw(&mut self, app: &impl PanelApp, painter: &Painter) {
        let Some(anchor) = self.anchor else {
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
            bounds,
            scale,
            width,
            ..
        } = anchor;
        let bottoms = scene.elements.iter().map(|element| element.area.bottom());
        let height = bottoms.fold(0.0, f32::max) + MARGIN;
        let pixels = |units: f32| (units * scale).round() as i32;
        let size = (pixels(width), pixels(height));
        IMAGE.set((null_mut(), 0, 0));
        let canvas = match self.canvas.take().filter(|canvas| canvas.size() == size) {
            Some(canvas) => canvas,
            None => Canvas::new(size.0, size.1)?,
        };
        painter
            .draw(&canvas, scene, scale)
            .map_err(io::Error::other)?;
        IMAGE.set((canvas.dc(), size.0, size.1));
        self.canvas = Some(canvas);
        // Under the button, without leaving the monitor.
        let right = bounds.right() - pixels(MARGIN) - size.0;
        let left = bounds.x + pixels(MARGIN);
        let origin = (
            (point.0 - size.0 / 2).min(right).max(left),
            point.1 + pixels(GAP),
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
}

impl Drop for OpenPanel {
    fn drop(&mut self) {
        VIEWS.with_borrow_mut(|views| views.remove(&(self.window as isize)));
        // SAFETY: created by this thread and destroyed once, before the image
        // that it shows.
        unsafe { DestroyWindow(self.window) };
        IMAGE.set((null_mut(), 0, 0));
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
        WM_KEYDOWN => return note(Notice::Key(wparam as u16)),
        // Closing this window alone would leave the bar without panels.
        WM_CLOSE => return note(Notice::Key(VK_ESCAPE)),
        WM_ACTIVATE if wparam as u32 & 0xFFFF == WA_INACTIVE => {
            note(Notice::Focused(false));
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let (image, width, height) = IMAGE.get();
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
