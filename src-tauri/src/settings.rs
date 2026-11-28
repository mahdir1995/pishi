use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const COATS: &[(&str, &str)] = &[
    ("ginger", "Ginger"),
    ("black", "Midnight"),
    ("noir", "Noir"),
    ("white", "Snow"),
    ("gray", "Smoke"),
    ("siamese", "Siamese"),
    ("tuxedo", "Tuxedo"),
    ("cream", "Cream"),
    ("blue", "Russian Blue"),
    ("cocoa", "Cocoa"),
    ("calico", "Calico"),
    ("sakura", "Sakura"),
    ("mint", "Mint"),
];

pub const OPACITIES: &[u8] = &[100, 85, 70, 50, 30];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub coat: String,
    pub privacy: bool,
    pub locked: bool,
    pub eyes: bool,
    pub green: bool,
    pub mini: bool,
    pub on_top: bool,
    /// "sit" (at the keyboard) or "lounge" (lying on its side along the keyboard's edge)
    pub pose: String,
    /// the welcome guide was dismissed
    pub onboarded: bool,
    /// lie on top of the active window automatically
    pub perch: bool,
    /// gets tired on a long typing streak (lifts its paw, thumps, lies down, misses keys)
    pub tired: bool,
    pub opacity: u8,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            coat: "ginger".into(),
            privacy: false,
            locked: false,
            eyes: true,
            green: false,
            mini: false,
            on_top: true,
            pose: "sit".into(),
            onboarded: false,
            perch: true,
            tired: true,
            opacity: 100,
            x: None,
            y: None,
        }
    }
}

impl Settings {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: &Path) -> Self {
        let mut s: Settings = std::fs::read(Self::path(dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let tmp = dir.join("settings.json.tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(tmp, Self::path(dir));
            }
        }
    }

    pub fn sanitize(&mut self) {
        if !COATS.iter().any(|(id, _)| *id == self.coat) {
            self.coat = "ginger".into();
        }
        self.opacity = self.opacity.clamp(20, 100);
        if self.pose != "sit" && self.pose != "lounge" {
            self.pose = "sit".into();
        }
    }

    /// Logical window size
    pub fn size(&self) -> (f64, f64) {
        if self.mini {
            (180.0, 132.0)
        } else {
            (300.0, 220.0)
        }
    }
}

/// Global cursor (physical px) -> logical px relative to the window's top-left corner,
/// i.e. the same space as CSS pixels inside the webview.
pub fn to_local(cursor: (f64, f64), win_pos: (i32, i32), scale: f64) -> (i32, i32) {
    let s = if scale > 0.1 { scale } else { 1.0 };
    let x = ((cursor.0 - win_pos.0 as f64) / s).round().clamp(-50_000.0, 50_000.0) as i32;
    let y = ((cursor.1 - win_pos.1 as f64) / s).round().clamp(-50_000.0, 50_000.0) as i32;
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_and_sanitize() {
        let dir = std::env::temp_dir().join(format!("pishi-test-{}", std::process::id()));
        let mut s = Settings::default();
        s.coat = "siamese".into();
        s.opacity = 70;
        s.x = Some(10);
        s.save(&dir);
        assert_eq!(Settings::load(&dir), s);

        std::fs::write(Settings::path(&dir), br#"{"coat":"nope","opacity":3,"extra":1}"#).unwrap();
        let l = Settings::load(&dir);
        assert_eq!(l.coat, "ginger");
        assert_eq!(l.opacity, 20);
        assert!(l.eyes);
        assert!(l.tired, "settings from older versions get the tired animation on");

        std::fs::write(Settings::path(&dir), b"garbage").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cursor_to_window_local() {
        assert_eq!(to_local((1150.0, 580.0), (1000, 500), 1.0), (150, 80));
        // retina: physical px are halved into logical px
        assert_eq!(to_local((2300.0, 1160.0), (2000, 1000), 2.0), (150, 80));
        // cursor left of / above the window -> negative
        assert_eq!(to_local((900.0, 400.0), (1000, 500), 1.0), (-100, -100));
        assert_eq!(to_local((10.0, 10.0), (0, 0), 0.0), (10, 10));
    }
}
