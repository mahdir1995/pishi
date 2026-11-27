#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod input;
mod keymap;
mod settings;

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
    sit: CheckMenuItem<Wry>,
    lounge: CheckMenuItem<Wry>,
    coats: Vec<(&'static str, CheckMenuItem<Wry>)>,
    opacity: Vec<(u8, CheckMenuItem<Wry>)>,
}

struct AppState {
    dir: PathBuf,
    settings: Mutex<Settings>,
    privacy: AtomicBool,
    eyes: AtomicBool,
    dirty: AtomicBool,
    geo: Geo,
    menu: Mutex<Option<Handles>>,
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
        .inner_size(500.0, 760.0)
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

fn build_menu<R: Runtime, M: Manager<R>>(app: &M, s: &Settings) -> tauri::Result<(Menu<R>, [CheckMenuItem<R>; 8], Vec<(&'static str, CheckMenuItem<R>)>, Vec<(u8, CheckMenuItem<R>)>)> {
    let privacy = CheckMenuItem::with_id(app, "privacy", format!("Privacy mode   {MOD}+P"), true, s.privacy, None::<&str>)?;
    let locked = CheckMenuItem::with_id(app, "locked", format!("Lock (click-through)   {MOD}+L"), true, s.locked, None::<&str>)?;
    let eyes = CheckMenuItem::with_id(app, "eyes", "Eyes follow mouse", true, s.eyes, None::<&str>)?;
    let mini = CheckMenuItem::with_id(app, "mini", "Mini size", true, s.mini, None::<&str>)?;
    let green = CheckMenuItem::with_id(app, "green", "Green screen", true, s.green, None::<&str>)?;
    let on_top = CheckMenuItem::with_id(app, "on_top", "Always on top", true, s.on_top, None::<&str>)?;
    let sit = CheckMenuItem::with_id(app, "pose:sit", "Sitting at the keyboard", true, s.pose == "sit", None::<&str>)?;
    let lounge = CheckMenuItem::with_id(app, "pose:lounge", "Lounging on its side", true, s.pose == "lounge", None::<&str>)?;
    let pose_menu = Submenu::with_id_and_items(app, "pose", "Pose", true, &[&sit, &lounge])?;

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
    let quit = MenuItem::with_id(app, "quit", "Quit Pishi", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[&pose_menu, &coat_menu, &op_menu, &mini, &on_top, &sep1, &eyes, &privacy, &locked, &green, &sep2, &reset, &guide, &sep3, &quit],
    )?;
    Ok((menu, [privacy, locked, eyes, green, mini, on_top, sit, lounge], coats, opacity))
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

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_init, show_menu, guide_done])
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
            let (menu, [privacy, locked, eyes, green, mini, on_top, sit, lounge], coats, opacity) = build_menu(app, &s)?;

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
                menu: Mutex::new(Some(Handles { menu, privacy, locked, eyes, green, mini, on_top, sit, lounge, coats, opacity })),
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
            let (tx, rx) = mpsc::channel();
            input::start(tx);
            let handle = app.handle().clone();
            std::thread::Builder::new().name("pishi-dispatch".into()).spawn(move || dispatcher(handle, rx))?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Pishi");
}
