use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of_val;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};

use rheo_core::{Monitor, Platform, WindowId};
use rheo_render::{Area, Attention, Color, Role, Scene, Step};
use windows::Win32::UI::Accessibility::UIA_PaneControlTypeId;
use windows_sys::Win32::Foundation::{COLORREF, GlobalFree, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BeginPaint, BitBlt, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
    DeleteObject, EndPaint, FW_NORMAL, GetDC, HBRUSH, HDC, HFONT, InvalidateRect, PAINTSTRUCT,
    ReleaseDC, SRCCOPY, SelectObject, SetBkColor, SetTextColor, TextOutW, UpdateWindow,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETLIMITTEXT, EM_SETSEL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL,
    GWLP_WNDPROC, GetWindowTextLengthW, GetWindowTextW, HWND_TOPMOST, MSG, MoveWindow, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SendMessageW, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WNDPROC, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use super::automation::{self, Shared, View, look};
use super::paint::{Canvas, Painter};
use super::preferences::preferences;
use super::strip::{
    Notice, VIEWS, WM_MOUSELEAVE, describe, halves, note, notice_exit, push, register_class,
};
use crate::{Desktop, allow_focus_change, focus, from_wide, wide};

/// Class of the window of the launcher.
pub const PALETTE_CLASS: &str = "RheoLauncher";

/// Nobody types more than this to find something.
const LONGEST: usize = 200;
const FIELD_TEXT: f32 = 18.0;
/// Space under the last element.
const MARGIN: f32 = 8.0;
/// Control character that Ctrl+Backspace produces.
const DELETE_WORD: WPARAM = 0x7F;

/// Measures of the launcher, in logical units. Its height depends on what it
/// shows.
#[derive(Debug, Clone, Copy)]
pub struct PaletteShape {
    /// Width of the window.
    pub width: f32,
    /// Place of the text field.
    pub field: Area,
}

/// Colors of the text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldColors {
    /// Text.
    pub ink: Color,
    /// Text shown while it is empty.
    pub muted: Color,
    /// Background.
    pub surface: Color,
}

/// Fills the launcher and does what the user chooses.
pub trait PaletteApp {
    /// It is about to open. Returns the device name of the monitor for it.
    fn opening(&mut self) -> Option<String>;
    /// The user changed the text.
    fn typed(&mut self, text: &str);
    /// What to show. The focused element is the selected one.
    fn palette(&self, attention: Attention) -> Scene;
    /// Colors of the text field.
    fn field_colors(&self) -> FieldColors;
    /// What the text field is for.
    fn prompt(&self) -> &'static str;
    /// The user chose a button. The launcher has closed, and the window that
    /// was in use has the focus again. Returns whether to open it once more,
    /// to say that something went wrong.
    fn choose(&mut self, id: u32) -> bool;
}

/// What the window procedures need to know.
struct Look {
    image: (HDC, i32, i32),
    ink: COLORREF,
    muted: COLORREF,
    surface: COLORREF,
    brush: HBRUSH,
    font: HFONT,
    prompt: Vec<u16>,
}

thread_local! {
    static LOOK: RefCell<Look> = const { RefCell::new(Look {
        image: (null_mut(), 0, 0),
        ink: 0,
        muted: 0,
        surface: 0,
        brush: null_mut(),
        font: null_mut(),
        prompt: Vec::new(),
    }) };
    /// The launcher, its text field, and the original procedure of the latter.
    static FIELD: Cell<(HWND, HWND, WNDPROC)> =
        const { Cell::new((null_mut(), null_mut(), None)) };
}

pub(super) struct OpenPalette {
    pub(super) window: HWND,
    field: HWND,
    shape: PaletteShape,
    canvas: Option<Canvas>,
    view: Shared,
    scene: Option<Scene>,
    attention: Attention,
    /// Result where the mouse went down.
    pressed: Option<u32>,
    open: bool,
    /// Pixels per unit.
    scale: f32,
    /// Window that had the focus before.
    before: Option<WindowId>,
}

impl OpenPalette {
    /// Prepares the launcher, out of sight.
    pub(super) fn new(shape: PaletteShape) -> io::Result<Self> {
        register_class(PALETTE_CLASS, window_proc)?;
        let (class, title, edit) = (wide(PALETTE_CLASS), wide("Rheo Launch"), wide("EDIT"));
        // SAFETY: the strings end in null and outlive the calls; null asks for
        // this executable. The attribute receives a live value with its size.
        let (window, field) = unsafe {
            let instance = GetModuleHandleW(null());
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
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
            let field = CreateWindowExW(
                0,
                edit.as_ptr(),
                null(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                0,
                0,
                1,
                1,
                window,
                null_mut(),
                instance,
                null(),
            );
            (window, field)
        };
        let problem = io::Error::last_os_error();
        let view = Arc::new(Mutex::new(View {
            window: window as isize,
            origin: (0, 0),
            size: (0, 0),
            scale: 1.0,
            name: "Rheo Launch",
            kind: UIA_PaneControlTypeId,
            elements: Vec::new(),
            focused: None,
        }));
        VIEWS.with_borrow_mut(|views| views.insert(window as isize, Arc::clone(&view)));
        let palette = Self {
            window,
            field,
            shape,
            canvas: None,
            view,
            scene: None,
            attention: Attention::default(),
            pressed: None,
            open: false,
            scale: 1.0,
            before: None,
        };
        if field.is_null() {
            return Err(problem);
        }
        // SAFETY: the field belongs to this thread, and the new procedure calls
        // the one it replaces. Null, the only value that is not a procedure, is
        // what `None` is made of.
        unsafe {
            SendMessageW(field, EM_SETLIMITTEXT, LONGEST, 0);
            let original = SetWindowLongPtrW(field, GWLP_WNDPROC, field_proc as *const () as isize);
            let original = std::mem::transmute::<isize, WNDPROC>(original);
            FIELD.set((window, field, original));
        }
        Ok(palette)
    }

    /// Opens it, or closes it if it was open.
    pub(super) fn toggle(&mut self, app: &mut impl PaletteApp, painter: &Painter) {
        if self.open {
            self.close();
            return;
        }
        // SAFETY: the window belongs to this thread; null empties it.
        unsafe { SetWindowTextW(self.field, null()) };
        app.typed("");
        self.open(app, painter);
    }

    fn open(&mut self, app: &mut impl PaletteApp, painter: &Painter) {
        let monitor = app.opening();
        let monitors = Desktop.monitors();
        let wanted = |m: &&Monitor| Some(&m.name) == monitor.as_ref();
        let monitor = monitors.iter().find(wanted);
        let Some(monitor) = monitor.or_else(|| monitors.iter().find(|m| m.primary)) else {
            return;
        };
        self.before = Desktop.foreground().filter(|id| *id != self.id());
        let area = monitor.work_area;
        let scale = monitor.dpi as f32 / 96.0 * preferences().text_scale;
        // A large text on a small monitor must not push it out of sight.
        self.scale = scale.min(area.width as f32 / self.shape.width);
        self.dress(app);
        let width = (self.shape.width * self.scale).round() as i32;
        {
            let mut view = look(&self.view);
            view.origin = (area.x + (area.width - width) / 2, area.y + area.height / 5);
            view.scale = self.scale;
        }
        self.attention = Attention::default();
        self.scene = None;
        self.open = true;
        self.draw(app, painter);
        // SAFETY: the window belongs to this thread.
        unsafe {
            ShowWindow(self.window, SW_SHOWNOACTIVATE);
            UpdateWindow(self.window);
        }
        // If Windows refuses, a click gives it the focus.
        let _ = focus(self.id());
    }

    /// Adapts the text field to the monitor, the language and the colors.
    fn dress(&self, app: &impl PaletteApp) {
        let colors = app.field_colors();
        let prompt = app.prompt();
        automation::name_window(self.field as isize, prompt);
        let family = wide("Segoe UI Variable Text");
        let pixels = |units: f32| (units * self.scale).round() as i32;
        let place = self.shape.field;
        // SAFETY: the string ends in null; the objects replaced are ours, and
        // the field stops using its font before it is deleted.
        unsafe {
            let font = CreateFontW(
                -pixels(FIELD_TEXT),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                ANTIALIASED_QUALITY.into(),
                0,
                family.as_ptr(),
            );
            SendMessageW(self.field, WM_SETFONT, font as WPARAM, 0);
            let surface = colorref(colors.surface);
            LOOK.with_borrow_mut(|look| {
                DeleteObject(look.font);
                DeleteObject(look.brush);
                look.font = font;
                look.brush = CreateSolidBrush(surface);
                look.ink = colorref(colors.ink);
                look.muted = colorref(colors.muted);
                look.surface = surface;
                look.prompt = prompt.encode_utf16().collect();
            });
            MoveWindow(
                self.field,
                pixels(place.left),
                pixels(place.top),
                pixels(place.width),
                pixels(place.height),
                1,
            );
        }
    }

    /// Hides it and returns the focus.
    fn close(&mut self) {
        if !self.open {
            return;
        }
        self.open = false;
        // Before hiding, or Windows would choose a window by itself. It fails
        // only if that window is gone, and then that choice is good enough.
        if let Some(before) = self.before.take() {
            let _ = focus(before);
        }
        self.hide();
    }

    fn hide(&mut self) {
        self.open = false;
        self.pressed = None;
        // SAFETY: the window belongs to this thread.
        unsafe { ShowWindow(self.window, SW_HIDE) };
        automation::publish(&self.view, &[], None);
    }

    pub(super) fn react(&mut self, notice: Notice, app: &mut impl PaletteApp, painter: &Painter) {
        if !self.open {
            return;
        }
        let at = |x: i32, y: i32| {
            let point = (x as f32 / self.scale, y as f32 / self.scale);
            self.scene.as_ref().and_then(|scene| scene.button_at(point))
        };
        let mut chosen = None;
        match notice {
            Notice::Pointer(x, y) => {
                self.attention.hovered = at(x, y);
                notice_exit(self.window);
            }
            Notice::PointerLeft => self.attention.hovered = None,
            Notice::Pressed(x, y) => self.pressed = at(x, y),
            Notice::Released(x, y) => {
                let released = at(x, y);
                chosen = self.pressed.take().filter(|id| Some(*id) == released);
            }
            Notice::Typed => {
                app.typed(&self.text());
                // The best result, and not whatever is now in the same row.
                self.attention.focused = None;
            }
            Notice::Key(VK_ESCAPE) => {
                self.close();
                return;
            }
            Notice::Key(VK_RETURN) => chosen = self.attention.focused,
            Notice::Key(key) => {
                let step = if key == VK_UP {
                    Step::Previous
                } else {
                    Step::Next
                };
                let scene = self.scene.as_ref();
                self.attention.focused =
                    scene.and_then(|scene| scene.step(self.attention.focused, step));
            }
            Notice::FocusOn(id) => self.attention.focused = Some(id),
            Notice::Activate(id) => chosen = Some(id),
            // It may be an old notice, from before it opened again.
            Notice::Focused(false) if Desktop.foreground() != Some(self.id()) => {
                // The user went elsewhere, and there they stay.
                self.hide();
                return;
            }
            _ => {}
        }
        if let Some(id) = chosen {
            // What opens now may take the focus, as this process could.
            allow_focus_change();
            self.close();
            if app.choose(id) {
                self.open(app, painter);
            }
            return;
        }
        self.draw(app, painter);
    }

    fn id(&self) -> WindowId {
        WindowId(self.window as isize)
    }

    fn text(&self) -> String {
        let mut text = [0u16; LONGEST + 1];
        // SAFETY: the buffer is live and its size is announced.
        unsafe { GetWindowTextW(self.field, text.as_mut_ptr(), text.len() as i32) };
        from_wide(&text)
    }

    /// Draws it again if what it shows has changed.
    pub(super) fn draw(&mut self, app: &impl PaletteApp, painter: &Painter) {
        if !self.open {
            return;
        }
        let mut scene = app.palette(self.attention);
        // There is always something selected, so that Enter is enough. If the
        // list changes by itself, it is still the same thing.
        let before = self.scene.as_ref().zip(self.attention.focused);
        let before = before.and_then(|(scene, id)| scene.element(id));
        let same = before.and_then(|before| {
            let mut elements = scene.elements.iter();
            elements.find(|now| now.role == Role::Button && now.name == before.name)
        });
        let selected = same.map(|element| element.id).or(self.attention.focused);
        let selected = selected.filter(|id| scene.has_button(*id));
        let selected = selected.or_else(|| scene.step(None, Step::First));
        if selected != self.attention.focused {
            self.attention.focused = selected;
            scene = app.palette(self.attention);
        }
        if self.scene.as_ref() == Some(&scene) {
            return;
        }
        if self.paint(&scene, painter).is_err() {
            // The next change tries again.
            self.scene = None;
            return;
        }
        automation::publish(&self.view, &scene.elements, self.attention.focused);
        self.scene = Some(scene);
    }

    fn paint(&mut self, scene: &Scene, painter: &Painter) -> io::Result<()> {
        let bottoms = scene.elements.iter().map(|element| element.area.bottom());
        let height = bottoms.fold(self.shape.field.bottom(), f32::max) + MARGIN;
        let pixels = |units: f32| (units * self.scale).round() as i32;
        let size = (pixels(self.shape.width), pixels(height));
        LOOK.with_borrow_mut(|look| look.image = (null_mut(), 0, 0));
        let canvas = match self.canvas.take().filter(|canvas| canvas.size() == size) {
            Some(canvas) => canvas,
            None => Canvas::new(size.0, size.1)?,
        };
        painter
            .draw(&canvas, scene, self.scale)
            .map_err(io::Error::other)?;
        LOOK.with_borrow_mut(|look| look.image = (canvas.dc(), size.0, size.1));
        self.canvas = Some(canvas);
        let (x, y) = {
            let mut view = look(&self.view);
            view.size = size;
            view.origin
        };
        let flags = SWP_NOACTIVATE;
        // SAFETY: the window belongs to this thread.
        unsafe {
            SetWindowPos(self.window, HWND_TOPMOST, x, y, size.0, size.1, flags);
            InvalidateRect(self.window, null(), 0);
        }
        Ok(())
    }
}

impl Drop for OpenPalette {
    fn drop(&mut self) {
        VIEWS.with_borrow_mut(|views| views.remove(&(self.window as isize)));
        // SAFETY: created by this thread and destroyed once, the window before
        // what it uses to draw itself.
        unsafe {
            DestroyWindow(self.window);
            LOOK.with_borrow_mut(|look| {
                look.image = (null_mut(), 0, 0);
                DeleteObject(std::mem::replace(&mut look.font, null_mut()));
                DeleteObject(std::mem::replace(&mut look.brush, null_mut()));
            });
        }
        FIELD.set((null_mut(), null_mut(), None));
    }
}

/// Keeps the keys of the text field that are for the list. Returns whether
/// this message was one.
pub(super) fn intercept(message: &MSG) -> bool {
    let (window, field, _) = FIELD.get();
    if field.is_null() || message.hwnd != field {
        return false;
    }
    match (message.message, message.wParam) {
        (WM_KEYDOWN, key) => {
            // SAFETY: plain value.
            let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
            let key = match key as u16 {
                VK_TAB if shift => VK_UP,
                VK_TAB => VK_DOWN,
                key @ (VK_UP | VK_DOWN | VK_RETURN | VK_ESCAPE) => key,
                _ => return false,
            };
            push(window as isize, Notice::Key(key));
            true
        }
        (WM_CHAR, DELETE_WORD) => {
            delete_word(field);
            true
        }
        _ => false,
    }
}

/// Deletes the word before the cursor, as other text fields do.
fn delete_word(field: HWND) {
    let mut text = [0u16; LONGEST + 1];
    let (mut start, mut end) = (0u32, 0u32);
    // SAFETY: the buffer is live and its size is announced, and so are the two
    // numbers that the message fills in.
    unsafe {
        GetWindowTextW(field, text.as_mut_ptr(), text.len() as i32);
        let place = (&raw mut start) as WPARAM;
        SendMessageW(field, EM_GETSEL, place, (&raw mut end) as LPARAM);
    }
    if start == end {
        let space = u16::from(b' ');
        let before = &text[..(end as usize).min(LONGEST)];
        let last = before.iter().rposition(|unit| *unit != space);
        let gap = last.and_then(|last| before[..last].iter().rposition(|unit| *unit == space));
        start = gap.map_or(0, |gap| gap as u32 + 1);
    }
    let nothing = [0u16];
    // SAFETY: the string ends in null.
    unsafe {
        SendMessageW(field, EM_SETSEL, start as WPARAM, end as LPARAM);
        SendMessageW(field, EM_REPLACESEL, 1, nothing.as_ptr() as LPARAM);
    }
}

/// Copies a text. Only from the thread of the launcher, whose window has to own
/// it.
pub fn copy_text(text: &str) -> io::Result<()> {
    const CF_UNICODETEXT: u32 = 13;
    let units = wide(text);
    // SAFETY: the memory has room for the text, and it is ours until the
    // clipboard accepts it. The clipboard is closed if it was opened.
    unsafe {
        if OpenClipboard(FIELD.get().0) == 0 {
            return Err(io::Error::last_os_error());
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&units[..]));
        let place = GlobalLock(memory);
        let mut copied = false;
        if !place.is_null() {
            std::ptr::copy_nonoverlapping(units.as_ptr(), place.cast(), units.len());
            GlobalUnlock(memory);
            copied = !SetClipboardData(CF_UNICODETEXT, memory).is_null();
        }
        let outcome = if copied {
            Ok(())
        } else {
            let problem = io::Error::last_os_error();
            GlobalFree(memory);
            Err(problem)
        };
        CloseClipboard();
        outcome
    }
}

/// `0x00BBGGRR`, as GDI wants it.
fn colorref(color: Color) -> COLORREF {
    let [_, red, green, blue] = color.rgb.to_be_bytes();
    u32::from_le_bytes([red, green, blue, 0])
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
        WM_CLOSE => return note(Notice::Key(VK_ESCAPE)),
        WM_COMMAND if (wparam >> 16) as u32 == EN_CHANGE => {
            // The text shown while it is empty does not go away by itself.
            // SAFETY: any handle value is accepted.
            unsafe { InvalidateRect(lparam as HWND, null(), 1) };
            return note(Notice::Typed);
        }
        WM_SETFOCUS => {
            // SAFETY: any handle value is accepted.
            unsafe { SetFocus(FIELD.get().1) };
            return 0;
        }
        WM_ACTIVATE if wparam as u32 & 0xFFFF == WA_INACTIVE => {
            note(Notice::Focused(false));
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            note(Notice::Refresh);
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let (image, width, height) = LOOK.with_borrow(|look| look.image);
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: `paint` is live, and the image is kept while it is here.
            unsafe {
                let dc = BeginPaint(hwnd, &mut paint);
                BitBlt(dc, 0, 0, width, height, image, 0, 0, SRCCOPY);
                EndPaint(hwnd, &paint);
            }
            return 0;
        }
        WM_CTLCOLOREDIT => {
            let dc = wparam as HDC;
            return LOOK.with_borrow(|look| {
                // SAFETY: Windows lends the device context for this.
                unsafe {
                    SetTextColor(dc, look.ink);
                    SetBkColor(dc, look.surface);
                }
                look.brush as LRESULT
            });
        }
        _ => {}
    }
    if let Some(answer) = describe(hwnd, message, wparam, lparam) {
        return answer;
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// The text field of Windows, which also says what it is for while empty.
unsafe extern "system" fn field_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (_, _, original) = FIELD.get();
    // SAFETY: forwards the arguments received from Windows unchanged, to the
    // procedure that this one replaced.
    let result = unsafe { CallWindowProcW(original, hwnd, message, wparam, lparam) };
    // SAFETY: any handle value is accepted.
    if message == WM_PAINT && unsafe { GetWindowTextLengthW(hwnd) } == 0 {
        LOOK.with_borrow(|look| {
            // SAFETY: the device context is released, with its original font.
            unsafe {
                let dc = GetDC(hwnd);
                let previous = SelectObject(dc, look.font);
                SetTextColor(dc, look.muted);
                SetBkColor(dc, look.surface);
                TextOutW(dc, 1, 0, look.prompt.as_ptr(), look.prompt.len() as i32);
                SelectObject(dc, previous);
                ReleaseDC(hwnd, dc);
            }
        });
    }
    result
}
