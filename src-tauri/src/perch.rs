//! Where the cat's window must go so that the lounging cat lies on top of another
//! window's top edge. All values in physical pixels.
//!
//! The cat lies down on a window when it is dropped near that window's top edge
//! (`dropped_on`), and then rides along with the window.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// In the 300x220 artboard the lounging cat's belly touches y = 155 and its body spans
/// x = 46..266 (head on the left, tail on the right).
const CONTACT_Y: f64 = 155.0 / 220.0;
const SPAN_L: f64 = 46.0 / 300.0;
const SPAN_R: f64 = 266.0 / 300.0;
const CENTRE: f64 = 150.0 / 300.0;

/// `target`: the window to lie on. `cat`: the cat window's size (only w/h used).
/// `screen`: the monitor that contains the target's top edge.
/// Returns the cat window's top-left, or None when there is no room above the window
/// (e.g. it is maximised) or the window is too small to lie on.
#[allow(dead_code)]
pub fn target(target: R, cat_w: f64, cat_h: f64, screen: R) -> Option<(f64, f64)> {
    at(target, cat_w, cat_h, screen, None)
}

/// Like `target`, but `off_x` = where the cat was dropped (cat x minus window x): it lies
/// down right there, only nudged so its whole body stays on the window.
pub fn at(target: R, cat_w: f64, cat_h: f64, screen: R, off_x: Option<f64>) -> Option<(f64, f64)> {
    if target.w < cat_w * 0.75 || target.h < cat_h * 0.5 {
        return None;
    }
    let y = target.y - cat_h * CONTACT_Y;
    if y < screen.y {
        return None; // the cat's head would be off the top of the screen
    }
    // where it was dropped, or a bit right of the middle; keep the whole body on the window
    let mut x = match off_x {
        Some(o) => target.x + o,
        None => target.x + target.w * 0.58 - cat_w * CENTRE,
    };
    let min_x = target.x + 6.0 - cat_w * SPAN_L;
    let max_x = target.x + target.w - 6.0 - cat_w * SPAN_R;
    if min_x <= max_x {
        x = x.clamp(min_x, max_x);
    }
    // and on the screen
    x = x.clamp(screen.x - cat_w * SPAN_L, screen.x + screen.w - cat_w * SPAN_R);
    Some((x.round(), y.round()))
}

/// The window (index into `wins`, front to back) whose top edge the cat was dropped near.
/// `cat` = the cat window's rectangle. `near` = how far (px) the belly line may be from the edge.
pub fn dropped_on(cat: R, wins: &[R], near: f64) -> Option<usize> {
    let belly = cat.y + cat.h * CONTACT_Y;
    let body_cx = cat.x + cat.w * (SPAN_L + SPAN_R) / 2.0;
    wins.iter().position(|w| {
        w.w >= cat.w * 0.75 && w.h >= cat.h * 0.5 && (belly - w.y).abs() <= near && body_cx >= w.x && body_cx <= w.x + w.w
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: R = R { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };

    #[test]
    fn lies_on_the_top_edge() {
        let win = R { x: 200.0, y: 300.0, w: 800.0, h: 500.0 };
        let (x, y) = target(win, 300.0, 220.0, SCREEN).unwrap();
        // belly line exactly on the window's top edge
        assert_eq!(y + 220.0 * CONTACT_Y, 300.0);
        // whole body over the window
        assert!(x + 300.0 * SPAN_L >= 200.0 && x + 300.0 * SPAN_R <= 1000.0);
    }

    #[test]
    fn no_room_above_a_maximised_window() {
        let win = R { x: 0.0, y: 25.0, w: 1440.0, h: 875.0 };
        assert_eq!(target(win, 300.0, 220.0, SCREEN), None);
    }

    #[test]
    fn small_windows_are_skipped_and_retina_scales() {
        assert_eq!(target(R { x: 100.0, y: 400.0, w: 150.0, h: 300.0 }, 300.0, 220.0, SCREEN), None);
        // 2x display: everything doubles
        let a = target(R { x: 200.0, y: 300.0, w: 800.0, h: 500.0 }, 300.0, 220.0, SCREEN).unwrap();
        let b = target(R { x: 400.0, y: 600.0, w: 1600.0, h: 1000.0 }, 600.0, 440.0, R { x: 0.0, y: 0.0, w: 2880.0, h: 1800.0 }).unwrap();
        assert_eq!((a.0 * 2.0, a.1 * 2.0), b);
    }

    #[test]
    fn dropped_near_a_top_edge() {
        let a = R { x: 200.0, y: 300.0, w: 800.0, h: 500.0 };
        let b = R { x: 900.0, y: 500.0, w: 400.0, h: 300.0 };
        // belly line 30 px above a's top edge, body over a
        let cat = R { x: 400.0, y: 300.0 - 220.0 * CONTACT_Y - 30.0, w: 300.0, h: 220.0 };
        assert_eq!(dropped_on(cat, &[a, b], 60.0), Some(0));
        // too far above
        let high = R { y: cat.y - 100.0, ..cat };
        assert_eq!(dropped_on(high, &[a, b], 60.0), None);
        // near b's edge, not a's
        let on_b = R { x: 960.0, y: 500.0 - 220.0 * CONTACT_Y + 10.0, w: 300.0, h: 220.0 };
        assert_eq!(dropped_on(on_b, &[a, b], 60.0), Some(1));
        // lies down where it was dropped
        let (x, y) = at(a, 300.0, 220.0, SCREEN, Some(cat.x - a.x)).unwrap();
        assert_eq!((x, y + 220.0 * CONTACT_Y), (400.0, 300.0));
        // dropped hanging off the right end: nudged back onto the window
        let (x, _) = at(a, 300.0, 220.0, SCREEN, Some(700.0)).unwrap();
        assert!(x + 300.0 * SPAN_R <= 1000.0);
    }

    #[test]
    fn narrow_window_still_works_and_stays_on_screen() {
        let win = R { x: 1250.0, y: 400.0, w: 240.0, h: 300.0 };
        let (x, _) = target(win, 300.0, 220.0, SCREEN).unwrap();
        assert!(x + 300.0 * SPAN_R <= 1440.0);
    }
}
