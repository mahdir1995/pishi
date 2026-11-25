use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const COATS: &[(&str, &str)] = &[
    ("ginger", "Ginger"),
    ("black", "Midnight"),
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

/// Pupil offset for the eyes, from global cursor + window geometry (physical px).
/// Returns (x, y) in -100..=100 and `near` (pupils dilate).
pub fn eye_vector(cursor: (f64, f64), win_pos: (i32, i32), win_size: (u32, u32)) -> (i8, i8, u8) {
    // eyes sit at (150, 80) of the 300x220 artboard
    let cx = win_pos.0 as f64 + win_size.0 as f64 * 0.5;
    let cy = win_pos.1 as f64 + win_size.1 as f64 * (80.0 / 220.0);
    let dx = cursor.0 - cx;
    let dy = cursor.1 - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 1.0 {
        return (0, 0, 1);
    }
    // artboard px -> physical px (covers retina and the mini size)
    let unit = (win_size.0 as f64 / 300.0).max(0.1);
    let k = (dist / (160.0 * unit)).min(1.0) * 100.0;
    let x = (dx / dist * k).round().clamp(-100.0, 100.0) as i8;
    let y = (dy / dist * k).round().clamp(-100.0, 100.0) as i8;
    let near = (dist < 110.0 * unit) as u8;
    (x, y, near)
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

        std::fs::write(Settings::path(&dir), b"garbage").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn eyes_follow_cursor() {
        let pos = (1000, 500);
        let size = (300, 220);
        let center = (1150.0, 580.0);
        assert_eq!(eye_vector(center, pos, size), (0, 0, 1));
        let (x, y, near) = eye_vector((3000.0, 580.0), pos, size);
        assert_eq!((x, y, near), (100, 0, 0));
        let (x, y, _) = eye_vector((1150.0, 0.0), pos, size);
        assert_eq!((x, y), (0, -100));
        let (x, _, near) = eye_vector((1190.0, 580.0), pos, size);
        assert!(x > 0 && x < 100);
        assert_eq!(near, 1);
        // retina: same logical geometry at 2x gives same answer
        let a = eye_vector((1190.0, 580.0), pos, size);
        let b = eye_vector((2380.0, 1160.0), (2000, 1000), (600, 440));
        assert_eq!(a, b);
    }
}
