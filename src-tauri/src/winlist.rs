//! The visible app windows, front to back (used to find the active window to lie on).
//!
//! Units: macOS = points (top-left of the main display); Windows = physical pixels.

#[derive(Clone, Copy, Debug)]
pub struct RawWin {
    pub id: u64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}


// ------------------------------------------------------------------------- macOS
#[cfg(target_os = "macos")]
mod imp {
    use super::RawWin;
    use std::ffi::c_void;

    type Ref = *const c_void;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct CGSize {
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Ref;
        fn CGRectMakeWithDictionaryRepresentation(dict: Ref, rect: *mut CGRect) -> bool;
        static kCGWindowNumber: Ref;
        static kCGWindowLayer: Ref;
        static kCGWindowBounds: Ref;
        static kCGWindowOwnerPID: Ref;
        static kCGWindowAlpha: Ref;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(array: Ref) -> isize;
        fn CFArrayGetValueAtIndex(array: Ref, idx: isize) -> Ref;
        fn CFDictionaryGetValue(dict: Ref, key: Ref) -> Ref;
        fn CFNumberGetValue(number: Ref, the_type: isize, value_ptr: *mut c_void) -> bool;
        fn CFRelease(cf: Ref);
    }

    const ON_SCREEN_ONLY: u32 = 1 << 0;
    const EXCLUDE_DESKTOP: u32 = 1 << 4;
    const CF_SINT64: isize = 4;
    const CF_FLOAT64: isize = 6;

    unsafe fn num_i64(dict: Ref, key: Ref) -> Option<i64> {
        let v = CFDictionaryGetValue(dict, key);
        if v.is_null() {
            return None;
        }
        let mut out: i64 = 0;
        CFNumberGetValue(v, CF_SINT64, &mut out as *mut i64 as *mut c_void).then_some(out)
    }
    unsafe fn num_f64(dict: Ref, key: Ref) -> Option<f64> {
        let v = CFDictionaryGetValue(dict, key);
        if v.is_null() {
            return None;
        }
        let mut out: f64 = 0.0;
        CFNumberGetValue(v, CF_FLOAT64, &mut out as *mut f64 as *mut c_void).then_some(out)
    }

    /// Normal app windows (layer 0), front to back. Window bounds need no
    /// Screen Recording permission (only window titles would).
    pub fn windows() -> Vec<RawWin> {
        let me = std::process::id() as i64;
        let mut out = Vec::new();
        unsafe {
            let arr = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0);
            if arr.is_null() {
                return out;
            }
            for i in 0..CFArrayGetCount(arr) {
                let d = CFArrayGetValueAtIndex(arr, i);
                if d.is_null() {
                    continue;
                }
                if num_i64(d, kCGWindowLayer) != Some(0) || num_i64(d, kCGWindowOwnerPID) == Some(me) {
                    continue;
                }
                if num_f64(d, kCGWindowAlpha).map_or(false, |a| a < 0.05) {
                    continue;
                }
                let b = CFDictionaryGetValue(d, kCGWindowBounds);
                let mut r = CGRect::default();
                if b.is_null() || !CGRectMakeWithDictionaryRepresentation(b, &mut r) {
                    continue;
                }
                let id = num_i64(d, kCGWindowNumber).unwrap_or(i as i64) as u64;
                out.push(RawWin { id, x: r.origin.x, y: r.origin.y, w: r.size.w, h: r.size.h });
            }
            CFRelease(arr);
        }
        out
    }

}

// ------------------------------------------------------------------------- Windows
#[cfg(windows)]
mod imp {
    use super::RawWin;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE,
        GW_OWNER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    struct Ctx {
        me: u32,
        out: Vec<RawWin>,
    }

    unsafe fn class_is(hwnd: HWND, names: &[&str]) -> bool {
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return false;
        }
        let s = String::from_utf16_lossy(&buf[..n as usize]);
        names.iter().any(|x| *x == s)
    }

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp as *mut Ctx);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        if GetWindowTextLengthW(hwnd) == 0 || class_is(hwnd, &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"]) {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == ctx.me {
            return 1;
        }
        let mut cloaked: u32 = 0;
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
        if cloaked != 0 {
            return 1; // on another virtual desktop / suspended UWP app
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // the visible frame, without the invisible resize borders
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32) != 0 {
            GetWindowRect(hwnd, &mut r);
        }
        ctx.out.push(RawWin {
            id: hwnd as usize as u64,
            x: r.left as f64,
            y: r.top as f64,
            w: (r.right - r.left) as f64,
            h: (r.bottom - r.top) as f64,
        });
        1
    }

    /// Top-level app windows, front to back (EnumWindows walks the Z order).
    pub fn windows() -> Vec<RawWin> {
        let mut ctx = Ctx { me: unsafe { GetCurrentProcessId() }, out: Vec::new() };
        unsafe {
            EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM);
        }
        ctx.out
    }

}

// ------------------------------------------------------------------------- others (dev only)
#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::RawWin;
    pub fn windows() -> Vec<RawWin> {
        Vec::new()
    }
}

pub use imp::windows;
