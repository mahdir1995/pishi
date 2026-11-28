#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod input;
mod keymap;
mod perch;
mod settings;
mod updater;
mod winlist;

use input::InputEvent;
use keymap::KeyDef;
use serde::Serialize;
use settings::{to_local, Settings, COATS, OPACITIES};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};

#[cfg(target_os = "macos")]
const MOD: &str = "Ctrl+Option";
#[cfg(not(target_os = "macos"))]
const MOD: &str = "Ctrl+Alt";

struct Geo {
    x: AtomicI32,
    y: AtomicI32,
    w: AtomicU32,
    h: AtomicU32,
    scale_milli: AtomicU32,
}

struct Handles {
    menu: Menu<Wry>,
    privacy: CheckMenuItem<Wry>,
    locked: CheckMenuItem<Wry>,
    eyes: CheckMenuItem<Wry>,
    green: CheckMenuItem<Wry>,
    mini: CheckMenuItem<Wry>,
    on_top: CheckMenuItem<Wry>,
    perch: CheckMenuItem<Wry>,
    tired: CheckMenuItem<Wry>,
    sit: CheckMenuItem<Wry>,
    lounge: CheckMenuItem<Wry>,
    coats: Vec<(&'static str, CheckMenuItem<Wry>)>,
    opacity: Vec<(u8, CheckMenuItem<Wry>)>,
    update: MenuItem<Wry>,
}

struct AppState {
    dir: PathBuf,
    settings: Mutex<Settings>,
    privacy: AtomicBool,
    eyes: AtomicBool,
    dirty: AtomicBool,
    geo: Geo,
    menu: Mutex<Option<Handles>>,
    perch: Mutex<PerchState>,
    /// left mouse button held (a drag of the cat is still going on)
    mouse_down: AtomicBool,
    /// a newer release found on GitHub
    update: Mutex<Option<updater::Found>>,
    updating: AtomicBool,
}

const REPO: &str = "mahdir1995/pishi";

/// Lying on another app's window (after being dropped near its top edge).
#[derive(Default)]
struct PerchState {
    perched: bool,
    /// window we are lying on
    on: u64,
    /// where along that window's top edge it lies (cat x - window x, physical px)
    off_x: f64,
    /// the user moved the cat by hand: check where it was dropped once the drag ends
    drop_at: Option<Instant>,
    /// when we last moved the cat window ourselves (Moved events right after are ours)
    moved_at: Option<Instant>,
}

#[derive(Serialize)]
struct Init {
    layout: &'static [KeyDef],
    settings: Settings,
}

#[tauri::command]
fn get_init(state: tauri::State<AppState>) -> Init {
    Init { layout: keymap::layout(), settings: state.settings.lock().unwrap().clone() }
}

#[tauri::command]
fn show_menu(window: WebviewWindow, state: tauri::State<AppState>) {
    let menu = state.menu.lock().unwrap().as_ref().map(|h| h.menu.clone());
    if let Some(m) = menu {
        let _ = window.popup_menu(&m);
    }
}

/// The welcome guide: a normal window (the cat's own window is too small for it).
fn open_guide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("guide") {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    if let Ok(w) = WebviewWindowBuilder::new(app, "guide", WebviewUrl::App("guide.html".into()))
        .title("Welcome to Pishi")
        .inner_size(500.0, 800.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .center()
        .focused(true)
        .build()
    {
        let _ = w.set_focus();
    }
}

#[tauri::command]
fn guide_done(app: AppHandle) {
    {
        let st = app.state::<AppState>();
        let mut s = st.settings.lock().unwrap();
        s.onboarded = true;
        s.save(&st.dir);
    }
    if let Some(w) = app.get_webview_window("guide") {
        let _ = w.close();
    }
}

#[allow(clippy::type_complexity)]
fn build_menu<R: Runtime, M: Manager<R>>(app: &M, s: &Settings) -> tauri::Result<(Menu<R>, [CheckMenuItem<R>; 10], Vec<(&'static str, CheckMenuItem<R>)>, Vec<(u8, CheckMenuItem<R>)>, MenuItem<R>)> {
    let privacy = CheckMenuItem::with_id(app, "privacy", format!("Privacy mode   {MOD}+P"), true, s.privacy, None::<&str>)?;
    let locked = CheckMenuItem::with_id(app, "locked", format!("Lock (click-through)   {MOD}+L"), true, s.locked, None::<&str>)?;
    let eyes = CheckMenuItem::with_id(app, "eyes", "Eyes follow mouse", true, s.eyes, None::<&str>)?;
    let tired = CheckMenuItem::with_id(app, "tired", "Gets tired when typing a lot", true, s.tired, None::<&str>)?;
    let mini = CheckMenuItem::with_id(app, "mini", "Mini size", true, s.mini, None::<&str>)?;
    let green = CheckMenuItem::with_id(app, "green", "Green screen", true, s.green, None::<&str>)?;
    let on_top = CheckMenuItem::with_id(app, "on_top", "Always on top", true, s.on_top, None::<&str>)?;
    let sit = CheckMenuItem::with_id(app, "pose:sit", "Sitting at the keyboard", true, s.pose == "sit", None::<&str>)?;
    let lounge = CheckMenuItem::with_id(app, "pose:lounge", "Lounging on its side", true, s.pose == "lounge", None::<&str>)?;
    let perch = CheckMenuItem::with_id(app, "perch", "Lie on a window when dropped on its top edge", true, s.perch, None::<&str>)?;
    let pose_menu = Submenu::with_id_and_items(app, "pose", "Pose", true, &[&sit, &lounge, &perch])?;

    let coats: Vec<(&'static str, CheckMenuItem<R>)> = COATS
        .iter()
        .map(|(id, label)| Ok((*id, CheckMenuItem::with_id(app, format!("coat:{id}"), *label, true, s.coat == *id, None::<&str>)?)))
        .collect::<tauri::Result<_>>()?;
    let coat_refs: Vec<&dyn IsMenuItem<R>> = coats.iter().map(|(_, c)| c as &dyn IsMenuItem<R>).collect();
    let coat_menu = Submenu::with_id_and_items(app, "coats", "Coat", true, &coat_refs)?;

    let opacity: Vec<(u8, CheckMenuItem<R>)> = OPACITIES
        .iter()
        .map(|o| Ok((*o, CheckMenuItem::with_id(app, format!("op:{o}"), format!("{o}%"), true, s.opacity == *o, None::<&str>)?)))
        .collect::<tauri::Result<_>>()?;
    let op_refs: Vec<&dyn IsMenuItem<R>> = opacity.iter().map(|(_, c)| c as &dyn IsMenuItem<R>).collect();
    let op_menu = Submenu::with_id_and_items(app, "opacity", "Opacity", true, &op_refs)?;

    let reset = MenuItem::with_id(app, "reset", "Move to corner", true, None::<&str>)?;
    let guide = MenuItem::with_id(app, "guide", "Welcome guide…", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "Check for updates…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Pishi", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[&pose_menu, &coat_menu, &op_menu, &mini, &on_top, &sep1, &eyes, &tired, &privacy, &locked, &green, &sep2, &reset, &guide, &update, &sep3, &quit],
    )?;
    Ok((menu, [privacy, locked, eyes, green, mini, on_top, sit, lounge, perch, tired], coats, opacity, update))
}

fn sync_menu(h: &Handles, s: &Settings) {
    let _ = h.privacy.set_checked(s.privacy);
    let _ = h.locked.set_checked(s.locked);
    let _ = h.eyes.set_checked(s.eyes);
    let _ = h.green.set_checked(s.green);
    let _ = h.mini.set_checked(s.mini);
    let _ = h.on_top.set_checked(s.on_top);
    let _ = h.sit.set_checked(s.pose == "sit");
    let _ = h.lounge.set_checked(s.pose == "lounge");
    let _ = h.perch.set_checked(s.perch);
    let _ = h.tired.set_checked(s.tired);
    for (id, c) in &h.coats {
        let _ = c.set_checked(s.coat == *id);
    }
    for (o, c) in &h.opacity {
        let _ = c.set_checked(s.opacity == *o);
    }
}

/// Change settings, push them to the window/menu/webview and persist.
fn update(app: &AppHandle, f: impl FnOnce(&mut Settings)) {
    let st = app.state::<AppState>();
    let (prev, s) = {
        let mut g = st.settings.lock().unwrap();
        let prev = g.clone();
        f(&mut g);
        g.sanitize();
        (prev, g.clone())
    };
    apply(app, Some(&prev), &s);
    s.save(&st.dir);
}

fn apply(app: &AppHandle, prev: Option<&Settings>, s: &Settings) {
    let st = app.state::<AppState>();
    st.privacy.store(s.privacy, Relaxed);
    st.eyes.store(s.eyes, Relaxed);
    if let Some(w) = app.get_webview_window("main") {
        if prev.map_or(true, |p| p.locked != s.locked) {
            let _ = w.set_ignore_cursor_events(s.locked);
        }
        if prev.map_or(true, |p| p.on_top != s.on_top) {
            let _ = w.set_always_on_top(s.on_top);
            let _ = w.set_visible_on_all_workspaces(s.on_top);
        }
        if prev.map_or(true, |p| p.mini != s.mini) {
            let (lw, lh) = s.size();
            let _ = w.set_size(LogicalSize::new(lw, lh));
        }
    }
    if let Some(h) = st.menu.lock().unwrap().as_ref() {
        sync_menu(h, s);
    }
    let _ = app.emit("s", s);
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "quit" => {
            let st = app.state::<AppState>();
            st.settings.lock().unwrap().save(&st.dir);
            app.exit(0);
        }
        "guide" => open_guide(app),
        "reset" => {
            if let Some(w) = app.get_webview_window("main") {
                place_default(&w);
            }
        }
        "privacy" => update(app, |s| s.privacy = !s.privacy),
        "locked" => update(app, |s| s.locked = !s.locked),
        "eyes" => update(app, |s| s.eyes = !s.eyes),
        "green" => update(app, |s| s.green = !s.green),
        "mini" => update(app, |s| s.mini = !s.mini),
        "on_top" => update(app, |s| s.on_top = !s.on_top),
        "pose:sit" => update(app, |s| s.pose = "sit".into()),
        "pose:lounge" => update(app, |s| s.pose = "lounge".into()),
        "perch" => update(app, |s| s.perch = !s.perch),
        "update" => {
            let app = app.clone();
            std::thread::spawn(move || update_clicked(&app));
        }
        "tired" => update(app, |s| s.tired = !s.tired),
        _ => {
            if let Some(c) = id.strip_prefix("coat:") {
                let c = c.to_string();
                update(app, move |s| s.coat = c);
            } else if let Some(o) = id.strip_prefix("op:").and_then(|o| o.parse::<u8>().ok()) {
                update(app, move |s| s.opacity = o);
            }
        }
    }
}

fn place_default(w: &WebviewWindow) {
    let Ok(Some(m)) = w.primary_monitor() else { return };
    let scale = m.scale_factor();
    let size = w.outer_size().unwrap_or_default();
    let x = m.position().x + m.size().width as i32 - size.width as i32 - (40.0 * scale) as i32;
    let y = m.position().y + m.size().height as i32 - size.height as i32 - (90.0 * scale) as i32;
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

fn on_screen(w: &WebviewWindow, x: i32, y: i32) -> bool {
    w.available_monitors().map_or(false, |ms| {
        ms.iter().any(|m| {
            let (px, py) = (m.position().x, m.position().y);
            let (sw, sh) = (m.size().width as i32, m.size().height as i32);
            x + 40 >= px && x + 40 <= px + sw && y + 40 >= py && y + 40 <= py + sh
        })
    })
}

/// Turns raw hook events into tiny webview events and polls the cursor for the eyes.
fn dispatcher(app: AppHandle, rx: mpsc::Receiver<InputEvent>) {
    let st = app.state::<AppState>();
    let n_keys = keymap::layout().len();
    let mut pressed = vec![false; n_keys];
    let (lctrl, lalt, ralt) = (keymap::id_of("lctrl"), keymap::id_of("lalt"), keymap::id_of("ralt"));
    let (key_l, key_p) = (keymap::id_of("l"), keymap::id_of("p"));
    let is = |p: &[bool], id: Option<u8>| id.map_or(false, |i| p[i as usize]);

    let fast = Duration::from_millis(33);
    let slow = Duration::from_millis(120);
    let mut tick = fast;
    let mut next = Instant::now() + tick;
    let mut still_ticks = 0u32;
    let mut last_save = Instant::now();
    let mut last_local = (i32::MIN, i32::MIN);

    loop {
        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(InputEvent::Key { name, down, ch }) => {
                if let Some(id) = keymap::id_of(name) {
                    let i = id as usize;
                    if pressed[i] != down {
                        pressed[i] = down;
                        if down && is(&pressed, lctrl) && (is(&pressed, lalt) || is(&pressed, ralt)) {
                            if Some(id) == key_l {
                                update(&app, |s| s.locked = !s.locked);
                            } else if Some(id) == key_p {
                                update(&app, |s| s.privacy = !s.privacy);
                            }
                        }
                        let private = st.privacy.load(Relaxed);
                        let shown = if private { u8::MAX } else { id };
                        let mut buf = [0u8; 4];
                        let text: &str = match ch {
                            Some(c) if !private => c.encode_utf8(&mut buf),
                            _ => "",
                        };
                        let _ = app.emit("k", (shown, keymap::hand_of(id), down as u8, text));
                    }
                }
            }
            Ok(InputEvent::Button { button, down }) => {
                if button == 0 {
                    st.mouse_down.store(down, Relaxed);
                }
                let _ = app.emit("b", (button, down as u8));
            }
            Ok(InputEvent::Scroll { dir }) => {
                let _ = app.emit("w", dir);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }

        let now = Instant::now();
        if now < next {
            continue;
        }
        // Real system cursor -> logical px relative to the window's top-left corner.
        // The webview maps that into SVG space (handles mini size / any scaling).
        let scale = st.geo.scale_milli.load(Relaxed) as f64 / 1000.0;
        if let Some(c) = input::cursor_physical(scale) {
            let g = &st.geo;
            let local = to_local(c, (g.x.load(Relaxed), g.y.load(Relaxed)), scale);
            if local != last_local {
                last_local = local;
                still_ticks = 0;
                tick = fast;
                let _ = app.emit("c", local);
            } else {
                still_ticks += 1;
                if still_ticks > 60 {
                    tick = slow; // cursor idle: poll less often
                }
            }
        }
        if now.duration_since(last_save) > Duration::from_secs(3) {
            last_save = now;
            if st.dirty.swap(false, Relaxed) {
                st.settings.lock().unwrap().save(&st.dir);
            }
        }
        next = now + tick;
    }
}

/// Find the active window (~10 Hz) and walk / hop the cat onto its top edge (60 fps).
fn perch_loop(app: AppHandle) {
    let st = app.state::<AppState>();
    let Some(win) = app.get_webview_window("main") else { return };
    let mut cur: Option<(f64, f64)> = None; // where we last put the cat
    let mut goal: Option<(f64, f64)> = None;
    let mut hop: Option<((f64, f64), (f64, f64), Instant, f64)> = None; // from, to, start, seconds
    let mut tick = 0u64;
    let mut last_cold = false;
    loop {
        std::thread::sleep(Duration::from_millis(16));
        tick += 1;
        if tick % 180 == 1 {
            // Snowdesk running and snowing on the cat? (it shivers when asleep)
            let cold = snowing_here(&app);
            if cold != last_cold {
                last_cold = cold;
                let _ = app.emit("cold", cold);
            }
        }
        if tick % 6 == 0 {
            let enabled = {
                let s = st.settings.lock().unwrap();
                s.perch && !s.locked
            };
            let mut pc = st.perch.lock().unwrap();
            if !enabled && pc.perched {
                pc.perched = false;
                let _ = app.emit("perch", false);
                goal = None;
            }
            // dropped by hand (drag over, button released): near a window's top edge -> lie on it
            let drag_over = pc.drop_at.map_or(false, |t| t.elapsed() > Duration::from_millis(250)) && !st.mouse_down.load(Relaxed);
            if drag_over {
                pc.drop_at = None;
                if enabled && !pc.perched {
                    if let Some((id, off_x)) = find_drop(&app, &win) {
                        pc.perched = true;
                        pc.on = id;
                        pc.off_x = off_x;
                        let _ = app.emit("perch", true);
                    }
                }
            }
            if pc.perched {
                match perch_spot(&app, &win, pc.on, pc.off_x) {
                    Some((x, y)) => goal = Some((x, y)),
                    None => {
                        // the window closed / was minimised or maximised: just sit up where it is
                        pc.perched = false;
                        let _ = app.emit("perch", false);
                        goal = None;
                    }
                }
            }
        }
        let Some(g) = goal else {
            cur = None;
            hop = None;
            continue;
        };
        let c = match cur {
            Some(c) => c,
            None => match win.outer_position() {
                Ok(p) => (p.x as f64, p.y as f64),
                Err(_) => continue,
            },
        };
        let d = ((g.0 - c.0).powi(2) + (g.1 - c.1).powi(2)).sqrt();
        let next = if let Some((from, to, t0, dur)) = hop.filter(|h| h.1 == g) {
            // a hop: ease along an arc
            let t = (t0.elapsed().as_secs_f64() / dur).min(1.0);
            let e = t * t * (3.0 - 2.0 * t);
            let lift = ((from.0 - to.0).abs().min(400.0)) * 0.18 * (std::f64::consts::PI * t).sin();
            if t >= 1.0 {
                hop = None;
            }
            (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e - lift)
        } else if d > 90.0 {
            hop = Some((c, g, Instant::now(), (d / 1400.0).clamp(0.28, 0.6)));
            c
        } else if d > 0.6 {
            // follow a window that is being dragged: quick but smooth
            (c.0 + (g.0 - c.0) * 0.35, c.1 + (g.1 - c.1) * 0.35)
        } else {
            g
        };
        let rounded = (next.0.round(), next.1.round());
        if cur.map_or(true, |c| (c.0.round(), c.1.round()) != rounded) {
            st.perch.lock().unwrap().moved_at = Some(Instant::now());
            let _ = win.set_position(PhysicalPosition::new(rounded.0 as i32, rounded.1 as i32));
        }
        cur = Some(next);
    }
}

/// App windows (front to back) in physical px, with the monitor each one's top edge is on.
fn windows_px(app: &AppHandle, win: &WebviewWindow) -> Vec<(u64, perch::R, perch::R)> {
    let Ok(scale) = win.scale_factor() else { return Vec::new() };
    let Ok(monitors) = app.available_monitors() else { return Vec::new() };
    // macOS reports points, Windows physical pixels
    let k = if cfg!(target_os = "macos") { scale } else { 1.0 };
    winlist::windows()
        .into_iter()
        .filter_map(|w| {
            let r = perch::R { x: w.x * k, y: w.y * k, w: w.w * k, h: w.h * k };
            let cx = r.x + r.w / 2.0;
            let m = monitors.iter().find(|m| {
                let (p, s) = (m.position(), m.size());
                cx >= p.x as f64 && cx < p.x as f64 + s.width as f64 && r.y >= p.y as f64 && r.y < p.y as f64 + s.height as f64
            })?;
            let screen = perch::R { x: m.position().x as f64, y: m.position().y as f64, w: m.size().width as f64, h: m.size().height as f64 };
            // a window covering the whole screen (maximised, or an overlay like Snowdesk) has no top edge to lie on
            if r.y <= screen.y + 2.0 && r.h >= screen.h - 2.0 {
                return None;
            }
            Some((w.id, r, screen))
        })
        .collect()
}

/// The cat was just dropped: is it near the top edge of a window? -> (window id, x offset)
fn find_drop(app: &AppHandle, win: &WebviewWindow) -> Option<(u64, f64)> {
    let pos = win.outer_position().ok()?;
    let size = win.outer_size().ok()?;
    let scale = win.scale_factor().ok()?;
    let cat = perch::R { x: pos.x as f64, y: pos.y as f64, w: size.width as f64, h: size.height as f64 };
    let wins = windows_px(app, win);
    let rects: Vec<perch::R> = wins.iter().map(|w| w.1).collect();
    let i = perch::dropped_on(cat, &rects, 70.0 * scale)?;
    let (id, r, screen) = wins[i];
    // only if there is room above it
    perch::at(r, cat.w, cat.h, screen, Some(cat.x - r.x))?;
    Some((id, cat.x - r.x))
}

/// Where the cat lies on window `id` now (it moves with the window), physical px.
fn perch_spot(app: &AppHandle, win: &WebviewWindow, id: u64, off_x: f64) -> Option<(f64, f64)> {
    let size = win.outer_size().ok()?;
    let (_, r, screen) = windows_px(app, win).into_iter().find(|w| w.0 == id)?;
    perch::at(r, size.width as f64, size.height as f64, screen, Some(off_x))
}

/// Snowdesk (the snow app) writes a small status file while it runs.
fn snowing_here(app: &AppHandle) -> bool {
    let Ok(dir) = app.path().app_config_dir() else { return false };
    let Some(parent) = dir.parent() else { return false };
    let Ok(text) = std::fs::read_to_string(parent.join("com.mahdi.snowdesk").join("status.json")) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let fresh = v["t"].as_u64().map_or(false, |t| now.saturating_sub(t) <= 15);
    fresh && v["snowing"].as_bool() == Some(true)
}

// ------------------------------------------------------------------ updates
fn update_text(app: &AppHandle, text: &str) {
    if let Some(h) = app.state::<AppState>().menu.lock().unwrap().as_ref() {
        let _ = h.update.set_text(text);
    }
}

fn found_update(app: &AppHandle, f: updater::Found) {
    let st = app.state::<AppState>();
    update_text(app, &format!("Install update {} (restarts Pishi)", f.version));
    if let Some(t) = app.tray_by_id("tray") {
        let _ = t.set_tooltip(Some(format!("Pishi · update {} available", f.version)));
    }
    *st.update.lock().unwrap() = Some(f);
}

/// Checks GitHub shortly after launch and then every 6 hours.
fn update_loop(app: AppHandle) {
    std::thread::sleep(Duration::from_secs(10));
    loop {
        if let Ok(Some(f)) = updater::check(REPO, env!("CARGO_PKG_VERSION")) {
            found_update(&app, f);
        }
        std::thread::sleep(Duration::from_secs(6 * 3600));
    }
}

fn update_clicked(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.updating.swap(true, Relaxed) {
        return;
    }
    let pending = st.update.lock().unwrap().clone();
    let found = match pending {
        Some(f) => Some(f),
        None => {
            update_text(app, "Checking for updates…");
            match updater::check(REPO, env!("CARGO_PKG_VERSION")) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("pishi: update check failed: {e}");
                    update_text(app, "Couldn't check for updates (try again later)");
                    st.updating.store(false, Relaxed);
                    return;
                }
            }
        }
    };
    let Some(f) = found else {
        update_text(app, &format!("Up to date (v{}) · check again", env!("CARGO_PKG_VERSION")));
        st.updating.store(false, Relaxed);
        return;
    };
    found_update(app, f.clone());
    update_text(app, &format!("Updating to {}…", f.version));
    st.settings.lock().unwrap().save(&st.dir);
    match updater::install(&f, "pishi") {
        Ok(()) => app.exit(0),
        Err(e) => {
            eprintln!("pishi: update failed: {e}");
            update_text(app, &format!("Update failed · download {} from the website", f.version));
            updater::open_url(&f.page);
            st.updating.store(false, Relaxed);
        }
    }
}

/// The cat window lets clicks through everywhere except on the cat itself.
#[tauri::command]
fn set_interactive(window: WebviewWindow, state: tauri::State<AppState>, on: bool) {
    let locked = state.settings.lock().unwrap().locked;
    let _ = window.set_ignore_cursor_events(locked || !on);
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_init, show_menu, guide_done, set_interactive])
        .on_menu_event(|app, ev| on_menu(app, ev.id().as_ref()))
        .on_window_event(|window, ev| {
            if window.label() != "main" {
                return; // the guide window must not move the cat's saved position
            }
            let st = window.state::<AppState>();
            match ev {
                WindowEvent::Moved(p) => {
                    st.geo.x.store(p.x, Relaxed);
                    st.geo.y.store(p.y, Relaxed);
                    let ours = st.perch.lock().unwrap().moved_at.map_or(false, |t| t.elapsed() < Duration::from_millis(300));
                    if ours {
                        return; // the cat walking to / following a window is not a new home position
                    }
                    {
                        let mut pc = st.perch.lock().unwrap();
                        if pc.perched {
                            // picked up off the window: sit up (it may be dropped on another one)
                            pc.perched = false;
                            let _ = window.emit("perch", false);
                        }
                        pc.drop_at = Some(Instant::now());
                    }
                    let mut s = st.settings.lock().unwrap();
                    s.x = Some(p.x);
                    s.y = Some(p.y);
                    st.dirty.store(true, Relaxed);
                }
                WindowEvent::Resized(sz) => {
                    st.geo.w.store(sz.width, Relaxed);
                    st.geo.h.store(sz.height, Relaxed);
                }
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                    st.geo.scale_milli.store((scale_factor * 1000.0) as u32, Relaxed);
                }
                _ => {}
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let dir = app.path().app_config_dir()?;
            let s = Settings::load(&dir);
            let (menu, [privacy, locked, eyes, green, mini, on_top, sit, lounge, perch, tired], coats, opacity, update) = build_menu(app, &s)?;

            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().expect("icon"))
                .tooltip("Pishi")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .build(app)?;

            app.manage(AppState {
                dir,
                settings: Mutex::new(s.clone()),
                privacy: AtomicBool::new(s.privacy),
                eyes: AtomicBool::new(s.eyes),
                dirty: AtomicBool::new(false),
                geo: Geo {
                    x: AtomicI32::new(0),
                    y: AtomicI32::new(0),
                    w: AtomicU32::new(300),
                    h: AtomicU32::new(220),
                    scale_milli: AtomicU32::new(1000),
                },
                perch: Mutex::new(PerchState::default()),
                menu: Mutex::new(Some(Handles { menu, privacy, locked, eyes, green, mini, on_top, sit, lounge, perch, tired, coats, opacity, update })),
                mouse_down: AtomicBool::new(false),
                update: Mutex::new(None),
                updating: AtomicBool::new(false),
            });

            let w = app.get_webview_window("main").expect("main window");
            let (lw, lh) = s.size();
            let _ = w.set_size(LogicalSize::new(lw, lh));
            match (s.x, s.y) {
                (Some(x), Some(y)) if on_screen(&w, x, y) => {
                    let _ = w.set_position(PhysicalPosition::new(x, y));
                }
                _ => place_default(&w),
            }
            {
                let st = app.state::<AppState>();
                if let Ok(p) = w.outer_position() {
                    st.geo.x.store(p.x, Relaxed);
                    st.geo.y.store(p.y, Relaxed);
                }
                if let Ok(sz) = w.inner_size() {
                    st.geo.w.store(sz.width, Relaxed);
                    st.geo.h.store(sz.height, Relaxed);
                }
                if let Ok(f) = w.scale_factor() {
                    st.geo.scale_milli.store((f * 1000.0) as u32, Relaxed);
                }
            }
            let _ = w.set_ignore_cursor_events(s.locked);
            let _ = w.set_always_on_top(s.on_top);
            let _ = w.set_visible_on_all_workspaces(s.on_top);
            let _ = w.show();

            // first launch: show what Pishi can do
            if !s.onboarded {
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(900));
                    let h2 = h.clone();
                    let _ = h.run_on_main_thread(move || open_guide(&h2));
                });
            }
            let h = app.handle().clone();
            std::thread::Builder::new().name("pishi-perch".into()).spawn(move || perch_loop(h))?;
            let h = app.handle().clone();
            std::thread::Builder::new().name("pishi-update".into()).spawn(move || update_loop(h))?;
            let (tx, rx) = mpsc::channel();
            input::start(tx);
            let handle = app.handle().clone();
            std::thread::Builder::new().name("pishi-dispatch".into()).spawn(move || dispatcher(handle, rx))?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Pishi");
}
