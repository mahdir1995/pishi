import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { COATS } from "./coats";

type KeyDef = { name: string; label: string; x: number; row: number; w: number; hand: number };
type Settings = {
  coat: string; privacy: boolean; locked: boolean; eyes: boolean;
  green: boolean; mini: boolean; on_top: boolean; opacity: number;
};
type Mode = "awake" | "daydream" | "sleep";

const NS = "http://www.w3.org/2000/svg";
// keyboard geometry (artboard units)
const U = 12, X0 = 34, Y0 = 158, RH = 9.6;
const SHOULDER = [[122, 140], [178, 140]] as const;
const REST = [[97, 181], [261, 176]] as const; // left on the home row, right on the mouse
const DAYDREAM_MS = 25_000, SLEEP_MS = 90_000, RETURN_MS = 150;
const MOVE_MS = 55, BACK_MS = 120;

const $ = <T extends Element>(id: string) => document.getElementById(id) as unknown as T;
const root = $<SVGSVGElement>("root");
const pawEls = [$<SVGGElement>("pawL"), $<SVGGElement>("pawR")];
const armEls = [$<SVGPathElement>("armL"), $<SVGPathElement>("armR")];
const armOut = [$<SVGPathElement>("armLo"), $<SVGPathElement>("armRo")];
const pupils = $<SVGGElement>("pupils");
const pupilDots = Array.from(pupils.querySelectorAll<SVGCircleElement>(".pupil"));
const wheel = $<SVGGElement>("wheel");
const badge = $<SVGTextElement>("badge");
const mbtn = [$<SVGPathElement>("mbl"), $<SVGPathElement>("mbr")];

let layout: KeyDef[] = [];
let keyEls: SVGGElement[] = [];
let settings: Settings;
let mode: Mode = "awake";
let lastActivity = performance.now();
let idleTimer = 0;
const held: Set<number>[] = [new Set(), new Set()];
const returnTimer = [0, 0];
const keyRelease = new Map<number, number>();
let mouseHeld = 0;
let badgeTimer = 0, wheelTimer = 0, flickTimer = 0;

// ---------- paw tweening (rAF runs only while a paw is moving) ----------
type V = { x: number; y: number; sx: number; sy: number };
type Paw = { cur: V; from: V; to: V; t0: number; dur: number };
const mk = (x: number, y: number): Paw => {
  const v = { x, y, sx: 1, sy: 1 };
  return { cur: { ...v }, from: { ...v }, to: { ...v }, t0: 0, dur: 0 };
};
const paws: Paw[] = [mk(REST[0][0], REST[0][1]), mk(REST[1][0], REST[1][1])];
let raf = 0;

function draw(h: number) {
  const { x, y, sx, sy } = paws[h].cur;
  pawEls[h].setAttribute("transform", `translate(${x.toFixed(2)} ${y.toFixed(2)}) scale(${sx.toFixed(3)} ${sy.toFixed(3)})`);
  const [ax, ay] = SHOULDER[h];
  // elbow bulges outward a little for a soft, chubby arm
  const mx = (ax + x) / 2 + (h ? 6 : -6), my = Math.max(ay, y) + 2;
  const d = `M${ax} ${ay} Q${mx.toFixed(1)} ${my.toFixed(1)} ${x.toFixed(1)} ${(y - 4).toFixed(1)}`;
  armEls[h].setAttribute("d", d);
  armOut[h].setAttribute("d", d);
}

function frame(now: number) {
  raf = 0;
  let moving = false;
  for (let h = 0; h < 2; h++) {
    const p = paws[h];
    if (p.dur <= 0) continue;
    const t = Math.min(1, (now - p.t0) / p.dur);
    const e = 1 - Math.pow(1 - t, 3);
    p.cur.x = p.from.x + (p.to.x - p.from.x) * e;
    p.cur.y = p.from.y + (p.to.y - p.from.y) * e;
    p.cur.sx = p.from.sx + (p.to.sx - p.from.sx) * e;
    p.cur.sy = p.from.sy + (p.to.sy - p.from.sy) * e;
    draw(h);
    if (t < 1) moving = true;
    else p.dur = 0;
  }
  if (moving) raf = requestAnimationFrame(frame);
}

function moveTo(h: number, x: number, y: number, pressed: boolean, dur: number) {
  const p = paws[h];
  p.from = { ...p.cur };
  p.to = pressed ? { x, y, sx: 1.04, sy: 0.84 } : { x, y, sx: 1, sy: 1 };
  p.t0 = performance.now();
  p.dur = dur;
  if (!raf) raf = requestAnimationFrame(frame);
}

function restPaw(h: number) {
  if (mode === "sleep") return moveTo(h, h ? 180 : 120, 170, false, 400);
  if (mode === "daydream") return moveTo(h, h ? 174 : 126, 171, false, 400);
  moveTo(h, REST[h][0], REST[h][1], h === 1 && mouseHeld > 0, BACK_MS);
}

// ---------- keyboard ----------
function keyCenter(k: KeyDef): [number, number] {
  return [X0 + (k.x + k.w / 2) * U, Y0 + k.row * RH + RH / 2];
}

function buildKeyboard() {
  const frag = document.createDocumentFragment();
  const el = (tag: string, attrs: Record<string, string | number>) => {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
    return e;
  };
  keyEls = layout.map((k) => {
    const g = el("g", { class: "k" }) as SVGGElement;
    const x = X0 + k.x * U + 0.55, y = Y0 + k.row * RH + 0.5;
    const w = k.w * U - 1.1, hgt = RH - 1;
    g.appendChild(el("rect", { class: "kside", x, y, width: w, height: hgt, rx: 1.9 }));
    g.appendChild(el("rect", { class: "ktop", x: x + 0.7, y: y + 0.2, width: w - 1.4, height: hgt - 2, rx: 1.5 }));
    if (k.label) {
      const [cx, cy] = keyCenter(k);
      const t = el("text", { class: "klabel", x: cx, y: cy + 0.6 });
      t.textContent = k.label;
      g.appendChild(t);
    }
    frag.appendChild(g);
    return g;
  });
  $<SVGGElement>("keys").appendChild(frag);
}

// ---------- modes / idle ----------
function setMode(m: Mode) {
  if (m === mode) return;
  mode = m;
  root.classList.remove("awake", "daydream", "sleep");
  root.classList.add(m);
  if (m !== "awake") pupils.setAttribute("transform", "");
  for (const h of [0, 1]) if (!held[h].size) restPaw(h);
}

function activity() {
  lastActivity = performance.now();
  if (mode !== "awake") setMode("awake");
  if (!idleTimer) idleTimer = window.setTimeout(checkIdle, DAYDREAM_MS);
}
function checkIdle() {
  idleTimer = 0;
  const idle = performance.now() - lastActivity;
  if (idle >= SLEEP_MS) return setMode("sleep");
  if (idle >= DAYDREAM_MS) setMode("daydream");
  const next = idle < DAYDREAM_MS ? DAYDREAM_MS - idle : SLEEP_MS - idle;
  idleTimer = window.setTimeout(checkIdle, Math.max(50, next));
}

function blinkLoop() {
  if (mode !== "sleep" && !root.classList.contains("pet")) {
    root.classList.add("blink");
    setTimeout(() => root.classList.remove("blink"), 120);
  }
  setTimeout(blinkLoop, 2500 + Math.random() * 4000);
}

function flickTail() {
  root.classList.add("flick");
  clearTimeout(flickTimer);
  flickTimer = window.setTimeout(() => root.classList.remove("flick"), 260);
}

function showBadge(text: string) {
  badge.textContent = text;
  badge.classList.add("on");
  clearTimeout(badgeTimer);
  badgeTimer = window.setTimeout(() => badge.classList.remove("on"), 700);
}

// ---------- input from Rust ----------
function onKey(id: number, hand: number, down: boolean) {
  activity();
  const k = id === 255 ? undefined : layout[id];
  const kEl = k ? keyEls[id] : undefined;
  const set = held[hand];
  clearTimeout(returnTimer[hand]);
  if (down) {
    set.add(id);
    if (kEl) {
      kEl.classList.add("on");
      // safety net in case a key-up is swallowed (e.g. secure input fields)
      clearTimeout(keyRelease.get(id));
      keyRelease.set(id, window.setTimeout(() => onKey(id, hand, false), 4000));
    }
    if (k) {
      const [x, y] = keyCenter(k);
      moveTo(hand, x, y + 3.5, true, MOVE_MS); // sit slightly low so the lit key peeks out
    } else {
      moveTo(hand, hand ? 182 : 97, 181, true, MOVE_MS);
      showBadge(hand ? "right paw" : "left paw");
    }
  } else {
    if (!set.delete(id)) return;
    if (kEl) {
      kEl.classList.remove("on");
      clearTimeout(keyRelease.get(id));
      keyRelease.delete(id);
    }
    const p = paws[hand].to;
    moveTo(hand, p.x, p.y - 1.5, false, 50); // lift
    if (!set.size) returnTimer[hand] = window.setTimeout(() => restPaw(hand), RETURN_MS);
  }
}

function onButton(b: number, down: boolean) {
  activity();
  mouseHeld = Math.max(0, mouseHeld + (down ? 1 : -1));
  if (b < 2) mbtn[b].classList.toggle("on", down);
  if (!held[1].size) {
    clearTimeout(returnTimer[1]);
    const [x, y] = REST[1];
    moveTo(1, x + (b === 1 ? 5 : b === 0 ? -5 : 0), y, mouseHeld > 0, 45);
  }
}

function onWheel(dir: number) {
  activity();
  if (!held[1].size) moveTo(1, REST[1][0], REST[1][1] - 2, false, 60);
  wheel.classList.remove("spin-up", "spin-down");
  void wheel.getBoundingClientRect(); // restart the animation
  wheel.classList.add(dir > 0 ? "spin-up" : "spin-down");
  clearTimeout(wheelTimer);
  wheelTimer = window.setTimeout(() => wheel.classList.remove("spin-up", "spin-down"), 420);
  flickTail();
}

function onEye(x: number, y: number, near: number) {
  if (mode === "sleep") return;
  activity();
  pupils.setAttribute("transform", `translate(${((x / 100) * 3.6).toFixed(2)} ${((y / 100) * 4).toFixed(2)})`);
  const r = near ? "11" : "9.5";
  for (const p of pupilDots) if (p.getAttribute("r") !== r) p.setAttribute("r", r);
}

function applySettings(s: Settings) {
  settings = s;
  const c = COATS[s.coat] ?? COATS.ginger;
  const st = document.documentElement.style;
  for (const [k, v] of Object.entries(c)) st.setProperty(`--${k}`, v);
  root.style.opacity = String(s.opacity / 100);
  document.body.classList.toggle("green", s.green);
  root.classList.toggle("privacy", s.privacy);
  if (!s.eyes) {
    pupils.setAttribute("transform", "");
    pupilDots.forEach((p) => p.setAttribute("r", "9.5"));
  }
}

// ---------- pointer: pat the head, drag the rest, right-click for the menu ----------
const headHit = $<SVGEllipseElement>("headhit");
const endPet = () => root.classList.remove("pet");
headHit.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  e.stopPropagation();
  activity();
  root.classList.add("pet");
});
headHit.addEventListener("pointerleave", endPet);
window.addEventListener("pointerup", endPet);
window.addEventListener("blur", endPet);
root.addEventListener("pointerdown", (e) => {
  if (e.button === 0) getCurrentWindow().startDragging().catch(() => {});
});
window.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  invoke("show_menu").catch(() => {});
});
window.addEventListener("keydown", (e) => e.preventDefault());

// ---------- boot ----------
async function boot() {
  const init = await invoke<{ layout: KeyDef[]; settings: Settings }>("get_init");
  layout = init.layout;
  buildKeyboard();
  applySettings(init.settings);
  draw(0);
  draw(1);
  activity();
  blinkLoop();
  await Promise.all([
    listen<[number, number, number]>("k", (e) => onKey(e.payload[0], e.payload[1], e.payload[2] === 1)),
    listen<[number, number]>("b", (e) => onButton(e.payload[0], e.payload[1] === 1)),
    listen<number>("w", (e) => onWheel(e.payload)),
    listen<[number, number, number]>("e", (e) => settings.eyes && onEye(...e.payload)),
    listen<Settings>("s", (e) => applySettings(e.payload)),
  ]);
}

boot();

if ((window as any).__TEST__) (window as any).__setMode = setMode;
