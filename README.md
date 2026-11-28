# Pishi 🐾

A tiny desktop cat that sits on your screen and types along with you, for macOS and Windows.

<p align="center"><img src="docs/preview.png" width="300"> <img src="docs/preview-tuxedo.png" width="300"> <img src="docs/preview-lounge.png" width="300"></p>

## Features

- Presses the **same physical key** you press (works with any keyboard language), with the correct paw for touch typing.
  The keyboard faces the cat, like a real cat sitting at its desk
- Every typed character, including Persian letters, pops up from the key and fades away
- Right paw holds the mouse: it slides when you move yours, the clicked button lights up, and the wheel spins when you scroll
- Each eye tracks the **real cursor** independently, mapped into the cat's SVG space. Pupils dilate when it's close, get clipped to the eye, glance away now and then, and the head tilts when the cursor suddenly jumps
- **Lies on a window when you drop it there** (on by default, menu → Pose → *Lie on a window when dropped on its top edge*):
  - Drag the cat and let go near the top edge of a window: it lies down right there with its paws over the edge, the keyboard and mouse are hidden, and its paws tap along as you type
  - It rides along when you move that window. Pick it up again and it sits back up; if the window closes, is minimised or maximised, it sits up where it is
  - Clicks pass through everywhere except the cat itself, so the title bar under it still works
- **Feels the cold**: when [Snowdesk](https://github.com/mahdir1995/snowdesk) is snowing, snow settles on its head and its cheeks turn blue; asleep, it shivers now and then
- **Updates itself**: menu → *Check for updates…* (it also checks by itself). The new version is downloaded, installed and reopened, with no need to uninstall first. Because the macOS build is ad-hoc signed, re-enable Pishi in Input Monitoring after an update
- **Two poses** (menu → Pose): *Sitting at the keyboard*, or *Lounging on its side*, with its head resting on one paw, the other paw draped over the edge, and hind legs folded. It lies down one body part at a time. While lounging it still watches your cursor, and both front paws still reach the keys and the mouse. It breathes slowly when still. Same cat, same size
- **Gets tired when you type a lot** (on by default, menu → *Gets tired when typing a lot*):
  - After **10** keys in a row it lifts its paw higher and brings it down hard: the keyboard jolts and little thump lines fly
  - After **20** its eyelids droop, its ears sag, it pants with a sweat drop, and it thumps even harder
  - After **30** it lies down where it is and types slowly and softly, letting a key slip by now and then (the missed letter drops instead of popping up)
  - Pause for about two seconds and it catches its breath and sits back up

  <img src="docs/preview-tired.png" width="600">
- Blinks, twitches its ears, daydreams after 25 s, falls asleep after 90 s (Zzz and breathing), and wakes up on input
- Press and hold its head to pat it 😊
- Arms bend at the elbow with shoulder anticipation and wrist rotation, and every move is spring physics that retargets mid-motion without jumps
- 13 coats, including **Noir** (a black cat with a light keyboard and orange keys): Ginger, Midnight, Snow, Smoke, Siamese, Tuxedo, Cream, Russian Blue, Cocoa, Calico, Sakura, Mint
- Mini size, opacity, always-on-top toggle, green screen for streaming
- **Lock / click-through**: `Ctrl+Alt+L` (`Ctrl+Option+L` on Mac)
- **Privacy mode**: `Ctrl+Alt+P` shows only which paw is used, never which key
- Drag it anywhere, and right-click it (or use the tray / menu-bar icon) for settings
- Keystrokes are never stored, logged or sent anywhere, and the app makes no network requests at all

## First launch
A **welcome guide** window explains the Input Monitoring permission (Mac), how to play with the cat, every option in the menu, and the shortcuts. It is in Persian if your system language is Persian. Open it again any time from the menu → *Welcome guide…*

## Install

Download from **Releases**.

### macOS (no Apple developer account needed)
1. Open `Pishi_x.y.z_universal.dmg` and drag **Pishi** to **Applications**.
2. The app is ad-hoc signed, not notarized, so remove the download quarantine once:
   ```bash
   xattr -cr /Applications/Pishi.app
   ```
   (Or open it once, then go to **System Settings → Privacy & Security → Open Anyway**.)
3. Start Pishi. macOS will ask for **Input Monitoring** permission. Enable Pishi in
   **System Settings → Privacy & Security → Input Monitoring**. The cat starts reacting within a few seconds, with no restart needed.
4. After installing a **new version**, remove Pishi from Input Monitoring with the `–` button and add it again, because ad-hoc signatures change on every build.

### Windows
Run `Pishi_x.y.z_x64-setup.exe`. If SmartScreen appears, click **More info → Run anyway**.

## Build it yourself

```bash
npm ci
npm run tauri dev     # run in development
npm run tauri build   # produce installers in src-tauri/target/release/bundle
```
On a Mac, a universal build is `npm run tauri build -- --target universal-apple-darwin`
(after `rustup target add aarch64-apple-darwin x86_64-apple-darwin`).

Every push to `main` runs GitHub Actions: tests, then macOS (universal) + Windows builds, published to
**Releases** as `v<version>` (version from `src-tauri/tauri.conf.json`). Bump the version for a new release;
pushing again with the same version replaces that release's installers.

## How it's built (and why it's light)

| Part | Choice |
|---|---|
| Shell | **Tauri 2** (Rust). It uses the system WebView instead of bundling Chromium, so the app is about 5 MB instead of about 150 MB |
| Input | Native hooks written directly against the OS APIs, with no extra crates: macOS `CGEventTap` (listen-only), Windows `WH_KEYBOARD_LL` / `WH_MOUSE_LL`, using physical scan codes |
| Threads | The hook thread only maps codes and sends them on a channel. A dispatcher thread de-duplicates them and emits tiny events like `[keyId, hand, down]` |
| Eyes | The cursor is polled at 30 Hz only while it moves, and at about 8 Hz when it's still. Events are emitted only when the pupil position actually changes |
| UI | Vanilla TypeScript + one inline SVG, with no framework. A tiny spring engine (position, velocity, damping, retargeting) drives independent layers (eyes, paws, head, body, tail, mouse) from a single `requestAnimationFrame` loop that only runs while something is moving |
| Settings | Native menus (tray + right-click) instead of a second WebView window, which saves about 30 MB of RAM |

Project layout:
```
src/                 UI (SVG cat, animation, coats)
src-tauri/src/
  main.rs            window, tray/menu, settings, event dispatcher
  keymap.rs          cat keyboard layout + macOS/Windows physical key maps (unit-tested)
  settings.rs        persisted settings + eye math (unit-tested)
  input/macos.rs     CGEventTap backend
  input/windows.rs   low-level hooks backend
```

The cat character is an original design.
