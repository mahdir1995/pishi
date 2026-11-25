//! macOS backend: a listen-only CGEventTap on its own CFRunLoop thread.
//! Needs "Input Monitoring" permission (System Settings > Privacy & Security).

use super::InputEvent;
use crate::keymap::mac_name;
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

type Ref = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

type TapCallback = extern "C" fn(Ref, u32, Ref, *mut c_void) -> Ref;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: TapCallback,
        user_info: *mut c_void,
    ) -> Ref;
    fn CGEventTapEnable(tap: Ref, enable: bool);
    fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
    fn CGEventGetFlags(event: Ref) -> u64;
    fn CGEventKeyboardGetUnicodeString(event: Ref, max_len: usize, actual_len: *mut usize, buf: *mut u16);
    fn CGEventCreate(source: Ref) -> Ref;
    fn CGEventGetLocation(event: Ref) -> CGPoint;
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFMachPortCreateRunLoopSource(alloc: Ref, port: Ref, order: isize) -> Ref;
    fn CFRunLoopGetCurrent() -> Ref;
    fn CFRunLoopAddSource(rl: Ref, source: Ref, mode: Ref);
    fn CFRunLoopRun();
    fn CFRelease(cf: Ref);
    static kCFRunLoopCommonModes: Ref;
}

const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_HEAD_INSERT: u32 = 0;
const K_CG_LISTEN_ONLY: u32 = 1;

const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const RIGHT_DOWN: u32 = 3;
const RIGHT_UP: u32 = 4;
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const FLAGS_CHANGED: u32 = 12;
const SCROLL: u32 = 22;
const OTHER_DOWN: u32 = 25;
const OTHER_UP: u32 = 26;
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const DISABLED_BY_USER: u32 = 0xFFFF_FFFF;

const FIELD_KEYCODE: u32 = 9;
const FIELD_AUTOREPEAT: u32 = 8;
const FIELD_SCROLL_DELTA_Y: u32 = 11;
const FIELD_SCROLL_POINT_DELTA_Y: u32 = 96;

struct Ctx {
    tx: Sender<InputEvent>,
    tap: AtomicPtr<c_void>,
}

fn modifier_mask(keycode: u16) -> u64 {
    match keycode {
        56 | 60 => 0x0002_0000, // shift
        59 | 62 => 0x0004_0000, // control
        58 | 61 => 0x0008_0000, // option
        54 | 55 => 0x0010_0000, // command
        57 => 0x0001_0000,      // caps lock
        _ => 0,
    }
}

/// Character the key produces in the active input source (e.g. Persian letters).
/// Skipped while Command/Control are held (shortcuts are not "typing").
unsafe fn typed_char(ev: Ref) -> Option<char> {
    if CGEventGetFlags(ev) & (0x0004_0000 | 0x0010_0000) != 0 {
        return None;
    }
    let mut buf = [0u16; 4];
    let mut len = 0usize;
    CGEventKeyboardGetUnicodeString(ev, buf.len(), &mut len, buf.as_mut_ptr());
    let c = char::decode_utf16(buf[..len.min(4)].iter().copied()).next()?.ok()?;
    (!c.is_control()).then_some(c)
}

extern "C" fn callback(_proxy: Ref, ty: u32, ev: Ref, info: *mut c_void) -> Ref {
    // SAFETY: `info` is the leaked Box<Ctx> passed to CGEventTapCreate, valid for the
    // whole process lifetime; `ev` is a valid CGEventRef for the duration of the call.
    let ctx = unsafe { &*(info as *const Ctx) };
    let send = |e| {
        let _ = ctx.tx.send(e);
    };
    unsafe {
        match ty {
            DISABLED_BY_TIMEOUT | DISABLED_BY_USER => {
                let tap = ctx.tap.load(Ordering::Relaxed);
                if !tap.is_null() {
                    CGEventTapEnable(tap, true);
                }
            }
            KEY_DOWN | KEY_UP => {
                if ty == KEY_DOWN && CGEventGetIntegerValueField(ev, FIELD_AUTOREPEAT) != 0 {
                    return ev;
                }
                let code = CGEventGetIntegerValueField(ev, FIELD_KEYCODE) as u16;
                if let Some(name) = mac_name(code) {
                    let down = ty == KEY_DOWN;
                    let ch = if down { typed_char(ev) } else { None };
                    send(InputEvent::Key { name, down, ch });
                }
            }
            FLAGS_CHANGED => {
                let code = CGEventGetIntegerValueField(ev, FIELD_KEYCODE) as u16;
                let mask = modifier_mask(code);
                if let (Some(name), true) = (mac_name(code), mask != 0) {
                    let down = CGEventGetFlags(ev) & mask != 0;
                    send(InputEvent::Key { name, down, ch: None });
                }
            }
            LEFT_DOWN | LEFT_UP => send(InputEvent::Button { button: 0, down: ty == LEFT_DOWN }),
            RIGHT_DOWN | RIGHT_UP => send(InputEvent::Button { button: 1, down: ty == RIGHT_DOWN }),
            OTHER_DOWN | OTHER_UP => send(InputEvent::Button { button: 2, down: ty == OTHER_DOWN }),
            SCROLL => {
                let mut d = CGEventGetIntegerValueField(ev, FIELD_SCROLL_DELTA_Y);
                if d == 0 {
                    d = CGEventGetIntegerValueField(ev, FIELD_SCROLL_POINT_DELTA_Y);
                }
                if d != 0 {
                    send(InputEvent::Scroll { dir: if d > 0 { 1 } else { -1 } });
                }
            }
            _ => {}
        }
    }
    ev
}

pub fn start(tx: Sender<InputEvent>) {
    std::thread::Builder::new()
        .name("pishi-input".into())
        .spawn(move || {
            let ctx: &'static Ctx = Box::leak(Box::new(Ctx { tx, tap: AtomicPtr::new(std::ptr::null_mut()) }));
            let mask: u64 = [KEY_DOWN, KEY_UP, FLAGS_CHANGED, LEFT_DOWN, LEFT_UP, RIGHT_DOWN, RIGHT_UP, OTHER_DOWN, OTHER_UP, SCROLL]
                .iter()
                .fold(0, |m, t| m | (1u64 << t));
            let mut asked = false;
            loop {
                unsafe {
                    if !CGPreflightListenEventAccess() {
                        if !asked {
                            CGRequestListenEventAccess();
                            asked = true;
                        }
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                    let tap = CGEventTapCreate(
                        K_CG_SESSION_EVENT_TAP,
                        K_CG_HEAD_INSERT,
                        K_CG_LISTEN_ONLY,
                        mask,
                        callback,
                        ctx as *const Ctx as *mut c_void,
                    );
                    if tap.is_null() {
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                    ctx.tap.store(tap, Ordering::Relaxed);
                    let src = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap, 0);
                    CFRunLoopAddSource(CFRunLoopGetCurrent(), src, kCFRunLoopCommonModes);
                    CGEventTapEnable(tap, true);
                    CFRunLoopRun(); // blocks for the life of the app
                    CFRelease(src);
                }
            }
        })
        .expect("spawn input thread");
}

/// Global cursor position in physical pixels (CG points * scale).
pub fn cursor_physical(scale: f64) -> Option<(f64, f64)> {
    unsafe {
        let ev = CGEventCreate(std::ptr::null_mut());
        if ev.is_null() {
            return None;
        }
        let p = CGEventGetLocation(ev);
        CFRelease(ev);
        Some((p.x * scale, p.y * scale))
    }
}
