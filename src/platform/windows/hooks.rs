use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LBUTTON, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::keys::{Key, KeyTracker, Verdict};
use crate::unlock::PointerEvent;

const MOUSE_BUTTONS: [VIRTUAL_KEY; 5] = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];
/// Shift, Ctrl and Alt without a side. The hook reports only the left and right codes.
const SIDELESS_MODIFIERS: [VIRTUAL_KEY; 3] = [VK_SHIFT, VK_CONTROL, VK_MENU];

pub enum InputEvent {
    Keys { held: HashSet<u16> },
    Pointer(PointerEvent),
    CtrlAltDel,
}

struct State {
    blocking: bool,
    keys: KeyTracker,
    buttons: KeyTracker,
    unlock_button_rects: Vec<RECT>,
    sink: Sender<InputEvent>,
}

/// Windows calls the hook functions without any context of ours, so their state has to be reachable from a static.
static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Blocks keyboard and mouse from `install` until `release`. Dropping it, or the process ending, removes the hooks.
pub struct Hooks {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Hooks {
    pub fn install(sink: Sender<InputEvent>) -> Result<Self> {
        // The hooks get a thread that does nothing else: when a hook answers late, Windows lets the input through and in the end drops the hook.
        let (ready, installed) = channel();
        let thread = thread::spawn(move || {
            let hooks = InstalledHooks::new();
            // Only now, so that no key-up falls between the snapshot and the hooks. Windows calls them from the message loop below, so they never run without a state.
            let held_buttons = MOUSE_BUTTONS.map(|button| button.0).into_iter().filter(|button| is_down(*button)).collect();
            *STATE.lock().unwrap() = Some(State { blocking: true, keys: KeyTracker::new(held_keys()), buttons: KeyTracker::new(held_buttons), unlock_button_rects: Vec::new(), sink });
            // SAFETY: takes no pointers.
            let thread_id = unsafe { GetCurrentThreadId() };
            let _ = ready.send(hooks.as_ref().map(|_| thread_id).map_err(Clone::clone));
            if hooks.is_ok() {
                run_message_loop();
            }
        });
        let thread_id = installed.recv().expect("the hook thread reports before it ends")?;
        Ok(Self { thread_id, thread: Some(thread) })
    }

    /// Where holding the left button counts as holding the unlock button, in screen coordinates.
    pub fn set_unlock_button_rects(&self, rects: Vec<RECT>) {
        with_state(|state| state.unlock_button_rects = rects);
    }

    /// Lets input through again, except the rest of any key or button press that began during the lock.
    pub fn release(&self) {
        with_state(|state| {
            state.blocking = false;
            state.keys.stop_swallowing();
            state.buttons.stop_swallowing();
        });
    }

    pub fn all_swallowed_released(&self) -> bool {
        with_state(|state| state.keys.all_swallowed_released() && state.buttons.all_swallowed_released()).unwrap_or(true)
    }

    /// Virtual-key codes, mouse buttons included, that were pressed during the lock and have not come up yet.
    pub fn unreleased(&self) -> Vec<u16> {
        with_state(|state| [state.keys.unreleased(), state.buttons.unreleased()].concat()).unwrap_or_default()
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: takes no pointers. If it fails there is no loop to wait for, and joining would hang.
        let asked_to_quit = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let (Ok(()), Some(thread)) = (asked_to_quit, self.thread.take()) {
            let _ = thread.join();
        }
    }
}

struct InstalledHooks {
    keyboard: HHOOK,
    mouse: HHOOK,
    desktop_switch: HWINEVENTHOOK,
}

impl InstalledHooks {
    fn new() -> Result<Self> {
        // SAFETY: the callbacks match the signature Windows expects for each hook and live as long as the program.
        unsafe {
            let module = GetModuleHandleW(None)?;
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_keyboard), Some(module.into()), 0)?;
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), Some(module.into()), 0).inspect_err(|_| {
                let _ = UnhookWindowsHookEx(keyboard);
            })?;
            let desktop_switch = SetWinEventHook(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH, None, Some(on_desktop_switch), 0, 0, WINEVENT_OUTOFCONTEXT);
            Ok(Self { keyboard, mouse, desktop_switch })
        }
    }
}

impl Drop for InstalledHooks {
    fn drop(&mut self) {
        // SAFETY: the handles came from `new`, and this runs on the thread that created them.
        unsafe {
            let _ = UnhookWindowsHookEx(self.keyboard);
            let _ = UnhookWindowsHookEx(self.mouse);
            let _ = UnhookWinEvent(self.desktop_switch);
        }
    }
}

fn run_message_loop() {
    let mut message = MSG::default();
    // SAFETY: `message` outlives each call. The result is -1 on error, which must end the loop as well.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {}
}

fn with_state<T>(action: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.lock().unwrap().as_mut().map(action)
}

/// The keyboard keys that are down right now, by the codes the hook reports too.
pub fn held_keys() -> HashSet<u16> {
    let is_key = |code: &u16| !MOUSE_BUTTONS.contains(&VIRTUAL_KEY(*code)) && !SIDELESS_MODIFIERS.contains(&VIRTUAL_KEY(*code));
    (0x01..=0xFE).filter(is_key).filter(|key| is_down(*key)).collect()
}

fn is_down(key: u16) -> bool {
    // SAFETY: takes no pointers. The top bit, which makes the value negative, means the key is down.
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

/// `None` for the Shift that Windows lets go and presses again around a numpad key: the real one stays down all the while.
fn physical_key(event: &KBDLLHOOKSTRUCT) -> Option<Key> {
    const FAKE_SHIFTS: [u32; 2] = [0x22A, 0x236];
    if FAKE_SHIFTS.contains(&event.scanCode) {
        return None;
    }
    let code = event.vkCode as u16;
    let place = match (event.scanCode as u16) & 0xFF {
        // Input made by programs may come without a scan code.
        0 => 0x8000 | code,
        // The same scan code with this flag is another key, as numpad 6 and Right are.
        scan if event.flags.contains(LLKHF_EXTENDED) => 0x100 | scan,
        scan => scan,
    };
    Some(Key { place, code })
}

fn button(code: u16) -> Key {
    Key { place: code, code }
}

unsafe extern "system" fn on_keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for a non-negative code Windows passes a pointer to this struct, valid during the call.
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let verdict = with_state(|state| {
            let verdict = match physical_key(event) {
                Some(key) if event.flags.contains(LLKHF_UP) => state.keys.up(key),
                Some(key) => state.keys.down(key),
                None => state.keys.untracked(),
            };
            let _ = state.sink.send(InputEvent::Keys { held: state.keys.held() });
            if state.keys.ctrl_alt_del_held() {
                let _ = state.sink.send(InputEvent::CtrlAltDel);
            }
            verdict
        });
        // Windows acts on Win+L before asking the hook, and then counts the L as down although its key-down was swallowed. Swallowing the key-up as well would leave it down for good.
        let windows_waits_for_it = event.flags.contains(LLKHF_UP) && is_down(event.vkCode as u16);
        if verdict == Some(Verdict::Swallow) && !windows_waits_for_it {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on exactly what Windows handed in.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for a non-negative code Windows passes a pointer to this struct, valid during the call.
        let event = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if with_state(|state| state.mouse(wparam.0 as u32, event)) == Some(Verdict::Swallow) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on exactly what Windows handed in.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Runs when the Ctrl+Alt+Del, lock or UAC screen comes or goes. Key-ups on those screens never reach the hook.
unsafe extern "system" fn on_desktop_switch(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with_state(|state| {
        state.keys.forget_keys();
        state.buttons.forget_keys();
        let _ = state.sink.send(InputEvent::Keys { held: HashSet::new() });
        let _ = state.sink.send(InputEvent::Pointer(PointerEvent::Up));
    });
}

impl State {
    fn mouse(&mut self, message: u32, event: &MSLLHOOKSTRUCT) -> Verdict {
        let x_button = if event.mouseData >> 16 == 1 { VK_XBUTTON1.0 } else { VK_XBUTTON2.0 };
        match message {
            WM_MOUSEMOVE => {
                let _ = self.sink.send(InputEvent::Pointer(PointerEvent::Move { inside: self.on_unlock_button(event.pt) }));
                Verdict::Pass
            }
            WM_LBUTTONDOWN => {
                // Windows marks the clicks it makes out of touch and pen input with this signature.
                let synthesized = event.dwExtraInfo & 0xFFFF_FF00 == 0xFF51_5700;
                let _ = self.sink.send(InputEvent::Pointer(PointerEvent::Down { inside: self.on_unlock_button(event.pt), synthesized }));
                self.buttons.down(button(VK_LBUTTON.0))
            }
            WM_LBUTTONUP => {
                let _ = self.sink.send(InputEvent::Pointer(PointerEvent::Up));
                self.buttons.up(button(VK_LBUTTON.0))
            }
            WM_RBUTTONDOWN => self.buttons.down(button(VK_RBUTTON.0)),
            WM_RBUTTONUP => self.buttons.up(button(VK_RBUTTON.0)),
            WM_MBUTTONDOWN => self.buttons.down(button(VK_MBUTTON.0)),
            WM_MBUTTONUP => self.buttons.up(button(VK_MBUTTON.0)),
            WM_XBUTTONDOWN => self.buttons.down(button(x_button)),
            WM_XBUTTONUP => self.buttons.up(button(x_button)),
            _ if self.blocking => Verdict::Swallow,
            _ => Verdict::Pass,
        }
    }

    fn on_unlock_button(&self, point: POINT) -> bool {
        self.unlock_button_rects.iter().any(|button| (button.left..button.right).contains(&point.x) && (button.top..button.bottom).contains(&point.y))
    }
}
