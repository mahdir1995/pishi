//! The cat's tiny keyboard layout and the mapping from physical key codes
//! (macOS virtual keycodes / Windows scan codes) to keys on that layout.
//! Physical codes are used so the cat presses the same *position* regardless
//! of the active keyboard language (English, Persian, ...).

use serde::Serialize;
use std::sync::OnceLock;

pub const LEFT: u8 = 0;
pub const RIGHT: u8 = 1;

#[derive(Serialize, Clone, Copy, Debug)]
pub struct KeyDef {
    pub name: &'static str,
    pub label: &'static str,
    /// left edge in key units (row width = 15u)
    pub x: f32,
    pub row: u8,
    pub w: f32,
    pub hand: u8,
}

type RowSpec = &'static [(&'static str, &'static str, f32, u8)];

const L: u8 = LEFT;
const R: u8 = RIGHT;

const ROWS: [RowSpec; 5] = [
    &[
        ("grave", "`", 1.0, L), ("1", "1", 1.0, L), ("2", "2", 1.0, L), ("3", "3", 1.0, L),
        ("4", "4", 1.0, L), ("5", "5", 1.0, L), ("6", "6", 1.0, R), ("7", "7", 1.0, R),
        ("8", "8", 1.0, R), ("9", "9", 1.0, R), ("0", "0", 1.0, R), ("minus", "-", 1.0, R),
        ("equal", "=", 1.0, R), ("backspace", "", 2.0, R),
    ],
    &[
        ("tab", "", 1.5, L), ("q", "Q", 1.0, L), ("w", "W", 1.0, L), ("e", "E", 1.0, L),
        ("r", "R", 1.0, L), ("t", "T", 1.0, L), ("y", "Y", 1.0, R), ("u", "U", 1.0, R),
        ("i", "I", 1.0, R), ("o", "O", 1.0, R), ("p", "P", 1.0, R), ("lbracket", "[", 1.0, R),
        ("rbracket", "]", 1.0, R), ("backslash", "\\", 1.5, R),
    ],
    &[
        ("caps", "", 1.75, L), ("a", "A", 1.0, L), ("s", "S", 1.0, L), ("d", "D", 1.0, L),
        ("f", "F", 1.0, L), ("g", "G", 1.0, L), ("h", "H", 1.0, R), ("j", "J", 1.0, R),
        ("k", "K", 1.0, R), ("l", "L", 1.0, R), ("semicolon", ";", 1.0, R), ("quote", "'", 1.0, R),
        ("enter", "", 2.25, R),
    ],
    &[
        ("lshift", "", 2.25, L), ("z", "Z", 1.0, L), ("x", "X", 1.0, L), ("c", "C", 1.0, L),
        ("v", "V", 1.0, L), ("b", "B", 1.0, L), ("n", "N", 1.0, R), ("m", "M", 1.0, R),
        ("comma", ",", 1.0, R), ("period", ".", 1.0, R), ("slash", "/", 1.0, R),
        ("rshift", "", 2.75, R),
    ],
    &[
        ("lctrl", "", 1.25, L), ("lalt", "", 1.25, L), ("lmeta", "", 1.25, L),
        ("space", "", 5.75, L), ("rmeta", "", 1.25, R), ("ralt", "", 1.25, R),
        ("left", "", 1.0, R), ("updown", "", 1.0, R), ("right", "", 1.0, R),
    ],
];

pub fn layout() -> &'static [KeyDef] {
    static LAYOUT: OnceLock<Vec<KeyDef>> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        let mut v = Vec::with_capacity(70);
        for (row, spec) in ROWS.iter().enumerate() {
            let mut x = 0.0f32;
            for &(name, label, w, hand) in spec.iter() {
                v.push(KeyDef { name, label, x, row: row as u8, w, hand });
                x += w;
            }
        }
        v
    })
}

/// Index of a key on the layout, by name.
pub fn id_of(name: &str) -> Option<u8> {
    layout().iter().position(|k| k.name == name).map(|i| i as u8)
}

pub fn hand_of(id: u8) -> u8 {
    layout().get(id as usize).map(|k| k.hand).unwrap_or(LEFT)
}

/// macOS virtual keycode (kCGKeyboardEventKeycode) -> layout key name.
#[allow(dead_code)]
pub fn mac_name(code: u16) -> Option<&'static str> {
    Some(match code {
        0 => "a", 1 => "s", 2 => "d", 3 => "f", 4 => "h", 5 => "g", 6 => "z", 7 => "x",
        8 => "c", 9 => "v", 10 => "grave", 11 => "b", 12 => "q", 13 => "w", 14 => "e",
        15 => "r", 16 => "y", 17 => "t", 18 => "1", 19 => "2", 20 => "3", 21 => "4",
        22 => "6", 23 => "5", 24 => "equal", 25 => "9", 26 => "7", 27 => "minus", 28 => "8",
        29 => "0", 30 => "rbracket", 31 => "o", 32 => "u", 33 => "lbracket", 34 => "i",
        35 => "p", 36 => "enter", 37 => "l", 38 => "j", 39 => "quote", 40 => "k",
        41 => "semicolon", 42 => "backslash", 43 => "comma", 44 => "slash", 45 => "n",
        46 => "m", 47 => "period", 48 => "tab", 49 => "space", 50 => "grave",
        51 => "backspace", 53 => "grave", 54 => "rmeta", 55 => "lmeta", 56 => "lshift",
        57 => "caps", 58 => "lalt", 59 => "lctrl", 60 => "rshift", 61 => "ralt", 62 => "ralt",
        76 => "enter", 117 => "backspace",
        // function keys -> number row
        122 => "1", 120 => "2", 99 => "3", 118 => "4", 96 => "5", 97 => "6", 98 => "7",
        100 => "8", 101 => "9", 109 => "0", 103 => "minus", 111 => "equal",
        // keypad digits
        82 => "0", 83 => "1", 84 => "2", 85 => "3", 86 => "4", 87 => "5", 88 => "6",
        89 => "7", 91 => "8", 92 => "9",
        // navigation
        123 | 115 => "left", 124 | 119 => "right", 125 | 126 | 116 | 121 => "updown",
        _ => return None,
    })
}

/// Windows scan code (set 1) + extended flag -> layout key name.
#[allow(dead_code)]
pub fn win_name(scan: u32, ext: bool) -> Option<&'static str> {
    if ext {
        return Some(match scan {
            0x1C => "enter", 0x1D => "ralt", 0x38 => "ralt", 0x35 => "slash",
            0x48 | 0x50 | 0x49 | 0x51 => "updown", 0x4B | 0x47 => "left", 0x4D | 0x4F => "right",
            0x53 => "backspace", 0x5B => "lmeta", 0x5C => "rmeta",
            _ => return None,
        });
    }
    Some(match scan {
        0x01 | 0x29 => "grave",
        0x02 => "1", 0x03 => "2", 0x04 => "3", 0x05 => "4", 0x06 => "5", 0x07 => "6",
        0x08 => "7", 0x09 => "8", 0x0A => "9", 0x0B => "0", 0x0C => "minus", 0x0D => "equal",
        0x0E => "backspace", 0x0F => "tab",
        0x10 => "q", 0x11 => "w", 0x12 => "e", 0x13 => "r", 0x14 => "t", 0x15 => "y",
        0x16 => "u", 0x17 => "i", 0x18 => "o", 0x19 => "p", 0x1A => "lbracket", 0x1B => "rbracket",
        0x1C => "enter", 0x1D => "lctrl",
        0x1E => "a", 0x1F => "s", 0x20 => "d", 0x21 => "f", 0x22 => "g", 0x23 => "h",
        0x24 => "j", 0x25 => "k", 0x26 => "l", 0x27 => "semicolon", 0x28 => "quote",
        0x2A => "lshift", 0x2B => "backslash", 0x56 => "lshift",
        0x2C => "z", 0x2D => "x", 0x2E => "c", 0x2F => "v", 0x30 => "b", 0x31 => "n",
        0x32 => "m", 0x33 => "comma", 0x34 => "period", 0x35 => "slash", 0x36 => "rshift",
        0x38 => "lalt", 0x39 => "space", 0x3A => "caps",
        // F1..F10, F11, F12 -> number row
        0x3B => "1", 0x3C => "2", 0x3D => "3", 0x3E => "4", 0x3F => "5", 0x40 => "6",
        0x41 => "7", 0x42 => "8", 0x43 => "9", 0x44 => "0", 0x57 => "minus", 0x58 => "equal",
        // numpad (non-extended)
        0x47 => "7", 0x48 => "8", 0x49 => "9", 0x4B => "4", 0x4C => "5", 0x4D => "6",
        0x4F => "1", 0x50 => "2", 0x51 => "3", 0x52 => "0",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_15_units_wide() {
        for r in 0..5u8 {
            let w: f32 = layout().iter().filter(|k| k.row == r).map(|k| k.w).sum();
            assert!((w - 15.0).abs() < 1e-4, "row {r} is {w}u");
        }
    }

    #[test]
    fn names_are_unique_and_fit_u8() {
        let l = layout();
        assert!(l.len() < 255);
        for (i, k) in l.iter().enumerate() {
            assert_eq!(id_of(k.name), Some(i as u8), "duplicate {}", k.name);
        }
    }

    #[test]
    fn every_mapped_code_exists_in_layout() {
        for c in 0u16..256 {
            if let Some(n) = mac_name(c) {
                assert!(id_of(n).is_some(), "mac {c} -> {n}");
            }
        }
        for c in 0u32..256 {
            for ext in [false, true] {
                if let Some(n) = win_name(c, ext) {
                    assert!(id_of(n).is_some(), "win {c:#x} -> {n}");
                }
            }
        }
    }

    #[test]
    fn touch_typing_hands() {
        for n in ["q", "a", "z", "5", "t", "g", "b", "space", "lshift"] {
            assert_eq!(hand_of(id_of(n).unwrap()), LEFT, "{n}");
        }
        for n in ["y", "h", "n", "6", "p", "enter", "rshift", "left"] {
            assert_eq!(hand_of(id_of(n).unwrap()), RIGHT, "{n}");
        }
    }

    #[test]
    fn platforms_agree_on_physical_keys() {
        // Same physical key on mac and windows -> same layout key
        assert_eq!(mac_name(12), win_name(0x10, false)); // Q
        assert_eq!(mac_name(0), win_name(0x1E, false)); // A
        assert_eq!(mac_name(49), win_name(0x39, false)); // Space
        assert_eq!(mac_name(123), win_name(0x4B, true)); // Left arrow
        assert_eq!(win_name(0x4B, false), Some("4")); // numpad 4, not arrow
    }
}
