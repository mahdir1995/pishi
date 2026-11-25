//! Windows backend: low-level keyboard + mouse hooks on a dedicated thread
//! with its own message loop. Hook procs only map and forward; they never block.

use super::InputEvent;
use crate::keymap::win_name;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, SetWindowsHookExW, TranslateMessage, KBDLLHOOKSTRUCT, MSG,
    MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL,
};

static TX: OnceLock<Sender<InputEvent>> = OnceLock::new();

const WM_KEYDOWN: usize = 0x0100;
const WM_KEYUP: usize = 0x0101;
const WM_SYSKEYDOWN: usize = 0x0104;
const WM_SYSKEYUP: usize = 0x0105;
const WM_LBUTTONDOWN: usize = 0x0201;
const WM_LBUTTONUP: usize = 0x0202;
const WM_RBUTTONDOWN: usize = 0x0204;
const WM_RBUTTONUP: usize = 0x0205;
const WM_MBUTTONDOWN: usize = 0x0207;
const WM_MBUTTONUP: usize = 0x0208;
const WM_MOUSEWHEEL: usize = 0x020A;
const LLKHF_EXTENDED: u32 = 0x01;

#[inline]
fn send(e: InputEvent) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(e);
    }
}

/// Character for this key in the foreground app's keyboard layout (e.g. Persian).
/// Flag 0x4 = don't touch the kernel keyboard state, so dead keys keep working.
unsafe fn typed_char(vk: u32, scan: u32) -> Option<char> {
    let held = |k: i32| GetAsyncKeyState(k) < 0;
    if held(0x11) || held(0x5B) || held(0x5C) {
        return None; // Ctrl / Win shortcuts are not typing
    }
    let mut state = [0u8; 256];
    if held(0x10) {
        state[0x10] = 0x80;
    }
    if held(0x12) && held(0x11) {
        state[0x11] = 0x80;
        state[0x12] = 0x80;
    }
    state[0x14] = (GetKeyState(0x14) & 1) as u8;
    let tid = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
    let hkl = GetKeyboardLayout(tid);
    let mut buf = [0u16; 8];
    let n = ToUnicodeEx(vk, scan, state.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0x4, hkl);
    if n <= 0 {
        return None;
    }
    let c = char::decode_utf16(buf[..n as usize].iter().copied()).next()?.ok()?;
    (!c.is_control()).then_some(c)
}

unsafe extern "system" fn keyboard_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        let k = &*(l as *const KBDLLHOOKSTRUCT);
        let down = matches!(w, WM_KEYDOWN | WM_SYSKEYDOWN);
        let up = matches!(w, WM_KEYUP | WM_SYSKEYUP);
        if down || up {
            if let Some(name) = win_name(k.scanCode, k.flags & LLKHF_EXTENDED != 0) {
                let ch = if down { typed_char(k.vkCode, k.scanCode) } else { None };
                send(InputEvent::Key { name, down, ch });
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, w, l)
}

unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        match w {
            WM_LBUTTONDOWN | WM_LBUTTONUP => send(InputEvent::Button { button: 0, down: w == WM_LBUTTONDOWN }),
            WM_RBUTTONDOWN | WM_RBUTTONUP => send(InputEvent::Button { button: 1, down: w == WM_RBUTTONDOWN }),
            WM_MBUTTONDOWN | WM_MBUTTONUP => send(InputEvent::Button { button: 2, down: w == WM_MBUTTONDOWN }),
            WM_MOUSEWHEEL => {
                let m = &*(l as *const MSLLHOOKSTRUCT);
                let delta = (m.mouseData >> 16) as u16 as i16;
                if delta != 0 {
                    send(InputEvent::Scroll { dir: if delta > 0 { 1 } else { -1 } });
                }
            }
            _ => {}
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, w, l)
}

pub fn start(tx: Sender<InputEvent>) {
    let _ = TX.set(tx);
    std::thread::Builder::new()
        .name("pishi-input".into())
        .spawn(|| unsafe {
            let hmod = GetModuleHandleW(std::ptr::null());
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0);
            let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
            if kb.is_null() || ms.is_null() {
                eprintln!("pishi: failed to install input hooks");
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn input thread");
}

/// Global cursor position in physical pixels (process is per-monitor DPI aware).
pub fn cursor_physical(_scale: f64) -> Option<(f64, f64)> {
    let mut p = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut p) } != 0 {
        Some((p.x as f64, p.y as f64))
    } else {
        None
    }
}
