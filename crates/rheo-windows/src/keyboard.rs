use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rheo_input::{Chord, Filter, Hold, HoldStep, Key, Modifiers, Verdict};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT,
    MOD_CONTROL, MOD_SHIFT, MOD_WIN, RegisterHotKey, SendInput, UnregisterHotKey, VK_CONTROL,
    VK_LMENU, VK_LWIN, VK_RMENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, KillTimer, LLKHF_UP, MSG, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_APP, WM_HOTKEY, WM_TIMER,
};

/// Marks the keys that Rheo presses, so that it does not react to them.
const OURS: usize = 0x5248_454F;

/// A code that no keyboard produces and no application reacts to. Rheo presses
/// it after hiding a shortcut, for two reasons:
///
/// - Windows saw the modifier but not the key. Without another key in between,
///   releasing it would open the Start menu or the menu bar.
/// - Only who receives an official hotkey may change the focus. This key is
///   registered as one, so that Windows hands us that right.
const NEUTRAL_KEY: u16 = 0xE8;

/// A shortcut that could not run by then is forgotten: late, it would surprise.
const PATIENCE: Duration = Duration::from_millis(500);

/// While the guide is in sight, how often to look whether SUPER is still down.
const GLANCE: Duration = Duration::from_millis(250);

/// What the user wants with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardEvent {
    /// A shortcut was pressed.
    Shortcut(Chord),
    /// SUPER is held alone, or no longer is.
    Guide(bool),
}

enum Command {
    Listen(BTreeSet<Chord>, Option<Duration>, Sender<io::Result<()>>),
    Release,
    Quit,
}

/// Dedicated thread that runs shortcuts. It only sees the keyboard between
/// `listen` and `release`, and Windows removes it if the process dies.
#[derive(Debug)]
pub struct Keyboard {
    control: KeyboardRelease,
    slowest: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

/// Gives the keyboard back from any thread, even if the engine is stuck.
#[derive(Debug, Clone)]
pub struct KeyboardRelease {
    commands: Sender<Command>,
    thread_id: u32,
}

impl KeyboardRelease {
    /// Stops intercepting keys.
    pub fn release(&self) {
        self.send(Command::Release);
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            // SAFETY: plain values; it fails if the thread is gone.
            unsafe { PostThreadMessageW(self.thread_id, WM_APP, 0, 0) };
        }
    }
}

impl Keyboard {
    /// Starts the thread, which does not look at the keyboard yet. `sink`
    /// receives what happens, runs on that thread and must return at once.
    pub fn start(sink: impl Fn(KeyboardEvent) + Send + 'static) -> io::Result<Self> {
        let (commands, received) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let slowest = Arc::new(AtomicU64::new(0));
        let measured = Arc::clone(&slowest);
        let thread = thread::Builder::new()
            .name("rheo-keyboard".into())
            .spawn(move || {
                let mut message = MSG::default();
                // SAFETY: `message` is a live local. Asking creates the queue,
                // without which nobody could wake this thread.
                unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
                // SAFETY: the pseudo-handle of this thread is always valid.
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
                STATE.set(Some(State {
                    filter: Filter::default(),
                    sink: Box::new(sink),
                    slowest: measured,
                    granted: Vec::new(),
                    pending: Vec::new(),
                    hold: Hold::default(),
                    patience: None,
                    timer: 0,
                }));
                // SAFETY: no arguments.
                if ready.send(unsafe { GetCurrentThreadId() }).is_ok() {
                    run(&received);
                }
            })?;
        let thread_id = started
            .recv()
            .map_err(|_| io::Error::other("the keyboard thread ended unexpectedly"))?;
        Ok(Self {
            control: KeyboardRelease {
                commands,
                thread_id,
            },
            slowest,
            thread: Some(thread),
        })
    }

    /// Intercepts these shortcuts, and no others, until told otherwise.
    /// Repeating it also recovers from Windows having removed the hook. After
    /// holding SUPER alone for `guide`, it says so.
    pub fn listen(&self, chords: BTreeSet<Chord>, guide: Option<Duration>) -> io::Result<()> {
        let (reply, answer) = mpsc::channel();
        self.control.send(Command::Listen(chords, guide, reply));
        answer
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("the keyboard thread is gone")))
    }

    /// Handle to stop intercepting from another thread.
    pub fn control(&self) -> KeyboardRelease {
        self.control.clone()
    }

    /// Longest time taken to decide about a key, in microseconds. Windows
    /// tolerates up to a second.
    pub fn slowest_us(&self) -> u64 {
        self.slowest.load(Ordering::Relaxed)
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        self.control.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct State {
    filter: Filter,
    sink: Box<dyn Fn(KeyboardEvent)>,
    slowest: Arc<AtomicU64>,
    /// Combinations of modifiers for which the neutral key is our hotkey.
    granted: Vec<Modifiers>,
    /// Shortcuts waiting for that hotkey to arrive.
    pending: Vec<(Chord, Instant)>,
    hold: Hold,
    /// How long SUPER has to be held to show the guide, if ever.
    patience: Option<Duration>,
    /// The one that measures it, or 0.
    timer: usize,
}

impl State {
    /// Registers the neutral key with every combination in use. Failing only
    /// means that Windows may refuse to change the focus.
    fn register(&mut self, chords: &BTreeSet<Chord>) {
        self.unregister();
        for Chord { modifiers, .. } in chords {
            if self.granted.contains(modifiers) {
                continue;
            }
            let (id, flags) = (hotkey_id(*modifiers), hotkey_flags(*modifiers));
            // SAFETY: plain values; null means this thread.
            if unsafe { RegisterHotKey(null_mut(), id, flags, u32::from(NEUTRAL_KEY)) } != 0 {
                self.granted.push(*modifiers);
            }
        }
    }

    fn unregister(&mut self) {
        self.pending.clear();
        for modifiers in self.granted.drain(..) {
            // SAFETY: registered by this thread.
            unsafe { UnregisterHotKey(null_mut(), hotkey_id(modifiers)) };
        }
    }

    /// The hotkey arrived: whoever was waiting may run.
    fn run_pending(&mut self) {
        for (chord, pressed) in self.pending.drain(..) {
            if pressed.elapsed() < PATIENCE {
                (self.sink)(KeyboardEvent::Shortcut(chord));
            }
        }
    }

    fn set_timer(&mut self, time: Option<Duration>) {
        if self.timer != 0 {
            // SAFETY: created below by this thread.
            unsafe { KillTimer(null_mut(), self.timer) };
            self.timer = 0;
        }
        if let Some(time) = time {
            // SAFETY: without a window, the messages arrive to this thread.
            self.timer = unsafe { SetTimer(null_mut(), 0, time.as_millis() as u32, None) };
        }
    }

    /// Does what holding SUPER asks for. Returns whether the guide appears.
    fn follow(&mut self, step: HoldStep) -> bool {
        match step {
            HoldStep::Wait => self.set_timer(self.patience),
            HoldStep::Forget => self.set_timer(None),
            HoldStep::Show => {
                self.set_timer(Some(GLANCE));
                (self.sink)(KeyboardEvent::Guide(true));
                return true;
            }
            HoldStep::Hide => {
                self.set_timer(None);
                (self.sink)(KeyboardEvent::Guide(false));
            }
        }
        false
    }

    /// The timer has rung. It goes on ringing until it is told to stop.
    fn look(&mut self, timer: usize) -> bool {
        if timer != self.timer {
            return false;
        }
        match self.hold.elapsed(is_super_held()) {
            None | Some(HoldStep::Wait) => false,
            Some(step) => self.follow(step),
        }
    }
}

fn is_super_held() -> bool {
    // SAFETY: accepts any key code.
    let held = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    held(VK_LWIN) || held(VK_RWIN)
}

/// The same value Windows uses for the modifiers also serves as identifier.
fn hotkey_id(modifiers: Modifiers) -> i32 {
    hotkey_flags(modifiers) as i32
}

pub(crate) fn hotkey_flags(modifiers: Modifiers) -> u32 {
    let Modifiers {
        logo,
        ctrl,
        alt,
        shift,
    } = modifiers;
    [
        (logo, MOD_WIN),
        (ctrl, MOD_CONTROL),
        (alt, MOD_ALT),
        (shift, MOD_SHIFT),
    ]
    .iter()
    .filter(|(held, _)| *held)
    .fold(0, |all, (_, flag)| all | flag)
}

thread_local! {
    // The callback takes no context, but always runs on the thread that
    // installed the hook.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state(action: impl FnOnce(&mut State)) {
    STATE.with_borrow_mut(|state| state.as_mut().map(action));
}

fn run(commands: &Receiver<Command>) {
    let mut hook: Option<Hook> = None;
    let mut message = MSG::default();
    // SAFETY: `message` is a live local. Hook callbacks also run in here.
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if message.message == WM_HOTKEY {
            with_state(State::run_pending);
        }
        if message.message == WM_TIMER {
            let mut appears = false;
            with_state(|state| appears = state.look(message.wParam));
            if appears {
                // Or releasing SUPER would open the Start menu.
                press_neutral_key();
            }
        }
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Listen(chords, guide, reply) => {
                    with_state(|state| {
                        state.register(&chords);
                        state.filter.set_chords(chords);
                        state.patience = guide;
                    });
                    // The old one, if any, goes after the new one arrives, so
                    // that no key escapes in between.
                    let outcome = Hook::install().map(|new| hook = Some(new));
                    if outcome.is_err() {
                        // Nobody would do what the old one intercepts.
                        hook = None;
                    }
                    let _ = reply.send(outcome);
                }
                Command::Release => {
                    hook = None;
                    with_state(|state| {
                        state.unregister();
                        // Nobody will see them go up.
                        state.filter.forget_held();
                        if let Some(step) = state.hold.reset() {
                            state.follow(step);
                        }
                    });
                }
                Command::Quit => return,
            }
        }
    }
}

struct Hook(HHOOK);

impl Hook {
    fn install() -> io::Result<Self> {
        // SAFETY: `on_key` has the required signature and is never unloaded;
        // null asks for the current executable.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(on_key),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(hook))
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: created by this thread and released once. It fails
        // harmlessly if Windows had already removed it.
        unsafe { UnhookWindowsHookEx(self.0) };
    }
}

/// Runs for every key pressed in the session. It must be quick, and must not
/// store or log what it sees.
unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: with a non-negative code, `lparam` points to this structure.
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != OURS && intercept(event) {
            return 1;
        }
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Whether to hide the event from everybody else.
fn intercept(event: &KBDLLHOOKSTRUCT) -> bool {
    let started = Instant::now();
    let Ok(code) = u8::try_from(event.vkCode) else {
        return false;
    };
    let down = event.flags & LLKHF_UP == 0;
    let verdict = STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        if state.hold.is_repetition(Key(code), down) {
            return Some(Verdict::Swallow);
        }
        if state.patience.is_some()
            && let Some(step) = state.hold.handle(Key(code), down)
        {
            state.follow(step);
        }
        let verdict = state.filter.handle(Key(code), down, modifiers);
        if let Verdict::Run(chord) = verdict {
            if state.granted.contains(&chord.modifiers) {
                state.pending.push((chord, started));
            } else {
                (state.sink)(KeyboardEvent::Shortcut(chord));
            }
        }
        Some(verdict)
    });
    if let Some(Verdict::Run(_)) = verdict {
        // Outside the borrow above: this calls `on_key` again.
        press_neutral_key();
    }
    let elapsed = started.elapsed().as_micros() as u64;
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            state.slowest.fetch_max(elapsed, Ordering::Relaxed);
        }
    });
    matches!(verdict, Some(Verdict::Run(_) | Verdict::Swallow))
}

/// Modifiers as Windows sees them now. Tracking them here instead would fail
/// when the release is lost, e.g. because it happened on the lock screen.
fn modifiers() -> Option<Modifiers> {
    // SAFETY: accepts any key code.
    let held = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    if held(VK_RMENU) {
        return None;
    }
    Some(Modifiers {
        logo: is_super_held(),
        ctrl: held(VK_CONTROL),
        alt: held(VK_LMENU),
        shift: held(VK_SHIFT),
    })
}

fn press_neutral_key() {
    let event = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: NEUTRAL_KEY,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OURS,
            },
        },
    };
    let events = [event(0), event(KEYEVENTF_KEYUP)];
    // SAFETY: the array is live, and its length and element size are right.
    unsafe { SendInput(2, events.as_ptr(), size_of::<INPUT>() as i32) };
}
