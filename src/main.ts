import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { COATS, type Coat } from "./coats";

/*
 * Pishi animation engine — hand-written SVG + CSS + plain TypeScript, no libraries.
 *
 * Layers (each runs on its own springs, none waits for another):
 *   eyes   : two independent pupils aimed at the real system cursor, clipped to the eye whites
 *   paws   : two arms with shoulder anticipation, a bending elbow and a rotating wrist;
 *            each paw has a task: rest | key | mouse
 *   head   : small gaze-follow drift + "curious" tilt when the cursor jumps
 *   body   : lean towards the reaching paw, small dip on each keystroke
 *   tail   : loose, swingy spring kicked by clicks / bursts / occasional idle swish
 *   mouse  : the cat's mouse slides with the real cursor's velocity
 *   cold   : when Snowdesk (the snow app) is snowing on it, snow settles on its head, and
 *            asleep it shivers now and then
 *   fatigue: a long typing streak tires the cat out (10 keys: lifts its paw high and thumps,
 *            20: tired face and even harder thumps, 30+: lies down, types slowly, misses keys)
 * CSS keeps the simple independent effects: key press, blinking, typed-character pops,
 * daydream/sleep breathing, Z's.
 *
 * One requestAnimationFrame loop runs only while some spring is still moving; idle = 0 frames.
 */

type KeyDef = { name: string; label: string; x: number; row: number; w: number; hand: number };
type Settings = {
  coat: string; privacy: boolean; locked: boolean; eyes: boolean;
  green: boolean; mini: boolean; on_top: boolean; opacity: number; pose?: string; tired?: boolean;
};
type Mode = "awake" | "daydream" | "sleep";
/** What a paw is doing. TRACKING / CURIOUS are eye+head behaviours that coexist with these. */
type PawTask = "rest" | "key" | "mouse";

const NS = "http://www.w3.org/2000/svg";
const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);
const rand = (a: number, b: number) => a + Math.random() * (b - a);

// ---------- artboard geometry (viewBox 0 0 300 220) ----------
// The keyboard faces the cat: from our side it is rotated 180°, so the cat's LEFT paw
// (hand 0) works on OUR right, and its right paw (hand 1) holds the mouse on our left.
const U = 12, KX0 = 72, Y0 = 158, RH = 9.6;
const SHOULDER = [[176, 138], [124, 138]] as const;
const REST = [[171, 161], [129, 161]] as const; // paws relaxed on the keyboard's near edge
const MOUSE_PAW = [36, 177] as const; // right paw on the back of the mouse
const EYE = [[124, 80], [176, 80]] as const; // our-left eye, our-right eye
const EYE_RX = 14, EYE_RY = 15.5;
const WRIST_UP = 7; // the forearm meets the paw this far above the paw's centre
const ARM_LEN = 74; // relaxed arm length: shorter reach -> more elbow bend
const DAYDREAM_MS = 25_000, SLEEP_MS = 90_000;

// ---------- lounging pose (same artboard, same head/body art — only the posture changes) ----------
// head slides left & down onto the cat's right front paw, the torso lies on its side along the
// top edge of the keyboard, hind legs fold at the back, the left front paw drapes over the edge.
const HEAD_L = { dx: -22, dy: 20, rot: -8 }; // rotation about (150,125)
const BODY_L = { cx: 194, cy: 127, sx: 62 / 58, sy: 29 / 45 }; // torso ellipse 58x45 -> 62x29
const SHOULDER_L = [[168, 128], [154, 134]] as const;
const REST_L = [[174, 173], [100, 160]] as const; // draped over the edge / out in front of the chin
const TAIL_SIT = [194, 162, 242, 166, 260, 122, 247, 88, 242, 74, 227, 77, 231, 90, 241, 117, 230, 144, 194, 148];
const TAIL_LOUNGE = [246, 140, 264, 143, 270, 120, 262, 104, 258, 95, 247, 98, 251, 107, 257, 119, 254, 129, 246, 128];
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const MOUSE_IDLE_MS = 3200; // stop holding the mouse after this long without using it

const $ = <T extends Element>(id: string) => document.getElementById(id) as unknown as T;
const root = $<SVGSVGElement>("root");
const el = {
  paw: [$<SVGGElement>("pawL"), $<SVGGElement>("pawR")],
  arm: [$<SVGPathElement>("armL"), $<SVGPathElement>("armR")],
  armOut: [$<SVGPathElement>("armLo"), $<SVGPathElement>("armRo")],
  pupil: [$<SVGGElement>("pupL"), $<SVGGElement>("pupR")],
  pupilDot: [$<SVGGElement>("pupL").querySelector("circle")!, $<SVGGElement>("pupR").querySelector("circle")!],
  head: $<SVGGElement>("headmove"),
  headPose: $<SVGGElement>("headpose"),
  bodyPose: $<SVGGElement>("bodypose"),
  hind: $<SVGGElement>("hind"),
  tailPath: $<SVGPathElement>("tail"),
  zzz: $<SVGGElement>("zzz"),
  body: $<SVGGElement>("body"),
  tail: $<SVGGElement>("tailw"),
  mouse: $<SVGGElement>("mouseg"),
  wheel: $<SVGGElement>("wheel"),
  badge: $<SVGTextElement>("badge"),
  mbtn: [$<SVGPathElement>("mbl"), $<SVGPathElement>("mbr")],
  pops: $<SVGGElement>("pops"),
  desk: $<SVGGElement>("desk"),
  fx: $<SVGGElement>("fx"),
  lid: [$<SVGGElement>("lidL"), $<SVGGElement>("lidR")],
};

// Write an attribute only when its text actually changed (no redundant SVG invalidation).
const attrCache = new WeakMap<Element, Record<string, string>>();
function setAttr(e: Element, name: string, value: string) {
  let c = attrCache.get(e);
  if (!c) attrCache.set(e, (c = {}));
  if (c[name] !== value) {
    c[name] = value;
    e.setAttribute(name, value);
  }
}
const f2 = (n: number) => (Math.round(n * 100) / 100).toString();

// ======================================================================================
// Motion primitives
// ======================================================================================
const springs: Spring[] = [];
let rafId = 0;
let lastFrame = 0;

/**
 * Damped spring. Retargeting keeps the current position AND velocity, so a new event
 * during a movement never makes anything jump. Different channels get different
 * stiffness / damping (snappy typing, loose tail, lazy head...).
 */
class Spring {
  x: number;
  v = 0;
  t: number;
  private k = 0;
  private c = 0;
  /** rest thresholds: settle as soon as the motion is below what can be seen */
  private eps: number;
  constructor(x: number, k: number, zeta: number, eps = 0.01) {
    this.x = this.t = x;
    this.eps = eps;
    this.tune(k, zeta);
    springs.push(this);
  }
  tune(k: number, zeta: number) {
    this.k = k;
    this.c = 2 * zeta * Math.sqrt(k);
    return this;
  }
  to(t: number) {
    if (t !== this.t) {
      this.t = t;
      kick();
    }
    return this;
  }
  impulse(dv: number) {
    this.v += dv;
    kick();
  }
  step(dt: number): boolean {
    const d = this.x - this.t;
    const e = this.eps, ev = e * 10;
    if (d > -e && d < e && this.v > -ev && this.v < ev) {
      this.x = this.t;
      this.v = 0;
      return false;
    }
    // semi-implicit Euler: stable for the stiffness range used here at <=1/60 s substeps
    this.v += (-this.k * d - this.c * this.v) * dt;
    this.x += this.v * dt;
    return true;
  }
}

function kick() {
  if (!rafId) {
    lastFrame = performance.now();
    rafId = requestAnimationFrame(frame);
  }
}

function frame(now: number) {
  let dt = (now - lastFrame) / 1000;
  lastFrame = now;
  if (!(dt > 0)) dt = 1 / 60;
  dt = Math.min(dt, 0.05);
  const steps = Math.ceil(dt / (1 / 60));
  const h = dt / steps;
  let active = false;
  for (let s = 0; s < steps; s++) {
    active = false;
    for (let i = 0; i < springs.length; i++) if (springs[i].step(h)) active = true;
  }
  render();
  rafId = active ? requestAnimationFrame(frame) : 0;
}

// ======================================================================================
// State
// ======================================================================================
let layout: KeyDef[] = [];
let keyEls: SVGGElement[] = [];
let settings: Settings;
let mode: Mode = "awake";
let lastActivity = performance.now();
let idleTimer = 0;

class Paw {
  task: PawTask = "rest";
  readonly x: Spring;
  readonly y: Spring;
  readonly press = new Spring(0, 1500, 0.55); // 0 = up, 1 = squashed on a key / button
  readonly wrist = new Spring(0, 320, 0.5); // extra wrist twist (deg) on clicks / presses
  readonly sx = new Spring(0, 220, 0.8); // shoulder anticipation offset
  readonly sy = new Spring(0, 220, 0.8);
  readonly held = new Set<number>(); // keys this paw is holding down
  lastKey = -1e9;
  lastStrike = -1e9;
  returnTimer = 0;
  /** a tired strike winds up first; this lands it (finishes a pending wind-up immediately) */
  land: (() => void) | null = null;
  landTimer = 0;
  readonly h: 0 | 1;
  constructor(h: 0 | 1, x: number, y: number) {
    this.h = h;
    this.x = new Spring(x, 520, 0.72);
    this.y = new Spring(y, 520, 0.72);
  }
  /** Move the paw; the shoulder leans in first, proportional to the reach. */
  go(x: number, y: number, k: number, zeta: number) {
    this.x.tune(k, zeta).to(x);
    this.y.tune(k, zeta).to(y);
    const [ax, ay] = lounging ? SHOULDER_L[this.h] : SHOULDER[this.h];
    const dx = x - ax, dy = y - ay, d = Math.hypot(dx, dy) || 1;
    const lead = clamp((d - 45) * 0.11, 0, 6);
    this.sx.to((dx / d) * lead);
    this.sy.to((dy / d) * lead * 0.5);
  }
}
const paws = [new Paw(0, REST[0][0], REST[0][1]), new Paw(1, REST[1][0], REST[1][1])] as const;

// eyes
const pupX = [new Spring(0, 300, 0.62), new Spring(0, 300, 0.62)];
const pupY = [new Spring(0, 300, 0.62), new Spring(0, 300, 0.62)];
const pupR = [new Spring(9.5, 180, 0.9), new Spring(9.5, 180, 0.9)];
let cursor: [number, number] | null = null; // real cursor in SVG units
let lookAway: [number, number] | null = null;
// head + body + tail + mouse
const headX = new Spring(0, 110, 0.72, 0.02), headY = new Spring(0, 110, 0.72, 0.02), headRot = new Spring(0, 140, 0.45, 0.03);
const lean = new Spring(0, 150, 0.7, 0.02), dip = new Spring(0, 260, 0.42, 0.02);
const tail = new Spring(0, 42, 0.3, 0.08); // degrees: loose and swingy
const mouseX = new Spring(0, 380, 0.82), mouseY = new Spring(0, 380, 0.82);
// one spring per body part, started in sequence, so the cat settles down naturally
const pose = {
  head: new Spring(0, 42, 0.95, 0.001),
  body: new Spring(0, 42, 0.95, 0.001),
  legs: new Spring(0, 46, 0.95, 0.001),
  tail: new Spring(0, 40, 0.9, 0.001),
};
let lounging = false;
let perched = false; // lying on top of another app's window (desk hidden)
let poseTimers: number[] = [];
let mouseHeld = 0;
let lastMouseUse = -1e9;
let mouseIdleTimer = 0;
// fatigue
const lid = new Spring(0, 70, 0.8, 0.02); // how far the upper eyelids have slid down
const lidTilt = new Spring(0, 70, 0.85, 0.02); // outer corners droop (deg)
const droop = new Spring(0, 60, 0.8, 0.02); // the head sinks a little
const deskY = new Spring(0, 900, 0.3, 0.02); // the keyboard jolts under a heavy thump
let tiredStage = 0; // 0 fresh | 1 working hard | 2 tired | 3 exhausted, lying down
// cold (snowing on it)
const shiver = new Spring(0, 2600, 0.06, 0.02); // fast, barely damped: a shiver
let cold = false;
let shiverTimer = 0;

// ======================================================================================
// Rendering (called once per animation frame)
// ======================================================================================
function render() {
  // body: lean towards the active reach, dip on keystrokes
  const L = lean.x, D = dip.x;
  const sh = shiver.x;
  setAttr(el.body, "transform", `translate(${f2(L * 0.5 + sh)} ${f2(D)}) rotate(${f2(L * 0.3)} 150 195)`);
  // tail: morph between the sitting and the lounging curve; it swings around its (moving) root
  const tl = pose.tail.x;
  if (tl > 0.0005 && tl < 0.9995) {
    let d = "";
    for (let i = 0; i < TAIL_SIT.length; i += 2) {
      const cmd = i === 0 ? "M" : i % 6 === 2 ? " C" : " ";
      d += `${cmd}${f2(lerp(TAIL_SIT[i], TAIL_LOUNGE[i], tl))} ${f2(lerp(TAIL_SIT[i + 1], TAIL_LOUNGE[i + 1], tl))}`;
    }
    setAttr(el.tailPath, "d", d + " Z");
  } else {
    const src = tl >= 0.9995 ? TAIL_LOUNGE : TAIL_SIT;
    setAttr(el.tailPath, "d", `M${src[0]} ${src[1]} C${src.slice(2, 8).join(" ")} C${src.slice(8, 14).join(" ")} C${src.slice(14, 20).join(" ")} Z`);
  }
  setAttr(el.tail, "transform", `rotate(${f2(tail.x)} ${f2(lerp(196, 250, tl))} ${f2(lerp(155, 134, tl))})`);
  // torso: same ellipse, reshaped and moved (stroke stays constant: non-scaling-stroke)
  const bl = pose.body.x;
  setAttr(
    el.bodyPose,
    "transform",
    `translate(${f2(lerp(150, BODY_L.cx, bl))} ${f2(lerp(150, BODY_L.cy, bl))}) scale(${f2(lerp(1, BODY_L.sx, bl))} ${f2(lerp(1, BODY_L.sy, bl))}) translate(-150 -150)`,
  );
  const ll = pose.legs.x;
  setAttr(el.hind, "opacity", f2(clamp(ll * 1.6 - 0.3, 0, 1)));
  setAttr(el.hind, "transform", `translate(${f2((1 - ll) * -26)} ${f2((1 - ll) * -12)})`);
  const hl = pose.head.x;
  setAttr(el.headPose, "transform", `translate(${f2(HEAD_L.dx * hl)} ${f2(HEAD_L.dy * hl)}) rotate(${f2(HEAD_L.rot * hl)} 150 125)`);
  setAttr(el.zzz, "transform", `translate(${f2(-58 * hl)} ${f2(28 * hl)})`);
  setAttr(el.head, "transform", `translate(${f2(headX.x + L * 0.35 + sh * 1.3)} ${f2(headY.x + D * 0.6 + droop.x)}) rotate(${f2(headRot.x + sh * 0.4)} 150 125)`);
  const ld = lid.x, lt = lidTilt.x;
  setAttr(el.lid[0], "transform", `translate(0 ${f2(ld)}) rotate(${f2(-lt)} 124 62)`);
  setAttr(el.lid[1], "transform", `translate(0 ${f2(ld)}) rotate(${f2(lt)} 176 62)`);
  setAttr(el.desk, "transform", `translate(0 ${f2(deskY.x)})`);
  setAttr(el.mouse, "transform", `translate(${f2(mouseX.x)} ${f2(mouseY.x)})`);
  for (let e = 0; e < 2; e++) {
    // project back onto the allowed ellipse if a spring overshoots (pupil size changes too)
    const r = pupR[e].x;
    const ax = EYE_RX - r - 0.6, ay = EYE_RY - r - 0.6;
    let ox = pupX[e].x, oy = pupY[e].x;
    const q = (ox / ax) ** 2 + (oy / ay) ** 2;
    if (q > 1) {
      const s = 1 / Math.sqrt(q);
      ox *= s;
      oy *= s;
    }
    setAttr(el.pupil[e], "transform", `translate(${f2(ox)} ${f2(oy)})`);
    setAttr(el.pupilDot[e], "r", f2(r));
  }
  renderArm(0);
  renderArm(1);
}

/**
 * Arm = shoulder -> elbow -> wrist, drawn as one quadratic Bézier that passes through the
 * elbow. The elbow bends outward (away from the body) more when the reach is short and
 * straightens when the arm is extended; the paw rotates with the forearm's direction.
 */
function renderArm(h: 0 | 1) {
  const p = paws[h];
  const press = p.press.x;
  const px = p.x.x + shiver.x * 0.6, py = p.y.x + press * 1.6;
  const bl = pose.body.x;
  const sx = lerp(SHOULDER[h][0], SHOULDER_L[h][0], bl) + p.sx.x + lean.x * 0.55;
  const sy = lerp(SHOULDER[h][1], SHOULDER_L[h][1], bl) + p.sy.x + dip.x * 0.8;
  const wx = px, wy = py - WRIST_UP;
  const dx = wx - sx, dy = wy - sy;
  const d = Math.hypot(dx, dy) || 1;
  const out = h === 0 ? 1 : -1; // cat's left arm is on our right -> its elbow points right
  let nx = -dy / d, ny = dx / d;
  if (nx * out < 0) {
    nx = -nx;
    ny = -ny;
  }
  const bend = clamp((ARM_LEN - d) * 0.32, 1.2, 9);
  const ex = sx + dx * 0.5 + nx * bend;
  const ey = sy + dy * 0.5 + ny * bend + 1.5;
  // control point so that the curve passes through the elbow at t = 0.5
  const qx = 2 * ex - (sx + wx) / 2, qy = 2 * ey - (sy + wy) / 2;
  const path = `M${f2(sx)} ${f2(sy)} Q${f2(qx)} ${f2(qy)} ${f2(wx)} ${f2(wy)}`;
  setAttr(el.arm[h], "d", path);
  setAttr(el.armOut[h], "d", path);
  // wrist follows the forearm (elbow -> wrist), plus its own twist spring
  const fore = Math.atan2(wx - ex, wy - ey) * (180 / Math.PI);
  const rot = clamp(-fore * 0.38 + p.wrist.x, -24, 24);
  setAttr(
    el.paw[h],
    "transform",
    `translate(${f2(px)} ${f2(py)}) rotate(${f2(rot)}) scale(${f2(1 + press * 0.05)} ${f2(1 - press * 0.16)})`,
  );
}

// ======================================================================================
// Keyboard
// ======================================================================================
const MOD_KEYS = new Set(["tab", "caps", "lshift", "rshift", "lctrl", "lalt", "lmeta", "rmeta", "ralt", "backspace", "backslash", "left", "updown", "right"]);
const ACC_KEYS = new Set(["enter", "grave"]);

function keyPos(k: KeyDef): [number, number] {
  return [KX0 + (15 - k.x - k.w) * U, Y0 + (4 - k.row) * RH];
}
function keyCenter(k: KeyDef): [number, number] {
  const [x, y] = keyPos(k);
  return [x + (k.w * U) / 2, y + RH / 2];
}

function buildKeyboard() {
  const frag = document.createDocumentFragment();
  const mk = (tag: string, attrs: Record<string, string | number>) => {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
    return e;
  };
  keyEls = layout.map((k) => {
    const cls = "k" + (MOD_KEYS.has(k.name) ? " mod" : ACC_KEYS.has(k.name) ? " acc" : "");
    const g = mk("g", { class: cls }) as SVGGElement;
    const [px, py] = keyPos(k);
    const x = px + 0.55, y = py + 0.5;
    const w = k.w * U - 1.1, hgt = RH - 1;
    g.appendChild(mk("rect", { class: "kside", x, y, width: w, height: hgt, rx: 1.9 }));
    const top = mk("g", { class: "kt" });
    top.appendChild(mk("rect", { class: "ktop", x: x + 0.7, y: y + 0.2, width: w - 1.4, height: hgt - 2, rx: 1.5 }));
    if (k.label) {
      const [cx, cy] = keyCenter(k);
      const t = mk("text", { class: "klabel", x: cx, y: cy + 0.6, transform: `rotate(180 ${cx} ${cy - 1})` });
      t.textContent = k.label;
      top.appendChild(t);
    }
    g.appendChild(top);
    frag.appendChild(g);
    return g;
  });
  $<SVGGElement>("keys").appendChild(frag);
}

// ======================================================================================
// Paw behaviours
// ======================================================================================
function restPose(h: 0 | 1): [number, number] {
  if (lounging) return mode === "sleep" && h === 0 ? [172, 160] : [REST_L[h][0], REST_L[h][1]];
  if (mode === "sleep") return h ? [124, 168] : [176, 168];
  if (mode === "daydream") return h ? [128, 166] : [172, 166];
  return [REST[h][0], REST[h][1]];
}

/** RETURNING: slow, soft spring back to the resting pose. */
function returnPaw(h: 0 | 1) {
  const p = paws[h];
  p.task = "rest";
  const [x, y] = restPose(h);
  p.go(x, y, 150, 0.86);
  p.press.to(0);
  p.wrist.to(0);
  updateLean();
}

/** MOUSE_REACH -> MOUSE_ACTIVE: right paw reaches for the mouse and stays on it. */
function useMouse(fromTyping = false) {
  lastMouseUse = performance.now();
  const p = paws[1];
  clearTimeout(mouseIdleTimer);
  mouseIdleTimer = window.setTimeout(releaseMouse, MOUSE_IDLE_MS);
  // don't steal the paw while it is typing (a stray cursor jiggle mid-word)
  if (perched || mode !== "awake" || p.held.size || (!fromTyping && performance.now() - p.lastKey < 260)) return;
  if (p.task !== "mouse") {
    p.task = "mouse";
    clearTimeout(p.returnTimer);
    p.go(MOUSE_PAW[0] + mouseX.t, MOUSE_PAW[1] + mouseY.t, 240, 0.78); // the reach: unhurried
    updateLean();
  } else {
    followMouse();
  }
}

/** Keep the paw on the (moving) mouse with a slight lag. */
function followMouse() {
  const p = paws[1];
  if (p.task !== "mouse") return;
  p.x.tune(300, 0.8).to(MOUSE_PAW[0] + mouseX.t);
  p.y.tune(300, 0.8).to(MOUSE_PAW[1] + mouseY.t);
}

function releaseMouse() {
  if (paws[1].task === "mouse" && mouseHeld === 0) returnPaw(1);
}

function updateLean() {
  // lean the body slightly towards whichever paw reaches furthest
  lean.to(clamp((paws[0].sx.t + paws[1].sx.t) * 0.6, -4, 4));
}

/** Keep the two paws from overlapping on the keyboard. */
function avoidOther(h: 0 | 1, x: number): number {
  const o = paws[h === 0 ? 1 : 0];
  if (o.task === "mouse") return x;
  const gap = 23;
  return h === 0 ? Math.max(x, o.x.t + gap) : Math.min(x, o.x.t - gap);
}

// ======================================================================================
// Eyes, head, tail
// ======================================================================================
/** where an eye currently is (the head moves when the cat lies down) */
function eyeCentre(e: number): [number, number] {
  const t = pose.head.x;
  const a = (HEAD_L.rot * t * Math.PI) / 180;
  const x = EYE[e][0] - 150, y = EYE[e][1] - 125;
  return [150 + x * Math.cos(a) - y * Math.sin(a) + HEAD_L.dx * t, 125 + x * Math.sin(a) + y * Math.cos(a) + HEAD_L.dy * t];
}

/** Sit up / lie down, one body part after another (head leads, tail settles last). */
function setPose(lounge: boolean) {
  if (lounge === lounging) return;
  lounging = lounge;
  root.classList.toggle("lounge", lounge);
  poseTimers.forEach(clearTimeout);
  const at = (ms: number, f: () => void) => poseTimers.push(window.setTimeout(f, ms));
  const v = lounge ? 1 : 0;
  if (paws[1].task === "mouse") paws[1].task = "rest";
  const order = lounge
    ? [[0, () => pose.head.to(v)], [140, () => pose.body.to(v)], [240, () => returnPaw(1)], [340, () => pose.legs.to(v)], [460, () => returnPaw(0)], [560, () => pose.tail.to(v)]]
    : [[0, () => pose.tail.to(v)], [100, () => pose.legs.to(v)], [160, () => returnPaw(0)], [240, () => pose.body.to(v)], [320, () => returnPaw(1)], [380, () => pose.head.to(v)]];
  for (const [ms, f] of order as [number, () => void][]) at(ms, f);
  at(1400, aimEyes);
}

/** lying down: on a window, chosen in the menu, or too tired to sit up */
function syncPose() {
  setPose(perched || settings?.pose === "lounge" || tiredStage === 3);
}

function aimEyes() {
  const target = lookAway ?? cursor;
  const track = !!(settings?.eyes && mode === "awake" && target);
  let near = false;
  for (let e = 0; e < 2; e++) {
    const r = pupR[e].t;
    const ax = EYE_RX - r - 0.6, ay = EYE_RY - r - 0.6;
    if (!track || !target) {
      pupX[e].to(0);
      pupY[e].to(0);
      continue;
    }
    const [ex, ey] = eyeCentre(e);
    const vx = target[0] - ex, vy = target[1] - ey;
    const d = Math.hypot(vx, vy) || 1;
    const m = Math.min(1, d / 55); // proportional when close, pinned to the rim when far
    // normalised direction * semi-axes keeps the pupil inside the eye ellipse
    const ox = (vx / d) * m * ax, oy = (vy / d) * m * ay;
    if (Math.abs(ox - pupX[e].t) > 0.08 || Math.abs(oy - pupY[e].t) > 0.08) {
      pupX[e].to(ox);
      pupY[e].to(oy);
    }
    if (d < 80 && !lookAway) near = true;
  }
  const r = near ? 11 : 9.5;
  pupR[0].to(r);
  pupR[1].to(r);
  if (track && target) {
    headX.to(clamp((target[0] - 150) * 0.012, -2.5, 2.5));
    headY.to(clamp((target[1] - 80) * 0.008, -1.5, 1.5));
  } else {
    headX.to(0);
    headY.to(0);
  }
}

let lastCursorAt = 0;
let lastCurious = 0;
let curiousTimer = 0;
let velX = 0, velY = 0;
let mouseBackTimer = 0;
let ctm: DOMMatrix | null = null;
window.addEventListener("resize", () => (ctm = null));
/** Window-local CSS px -> SVG user units (works for any window size / mini mode). */
function screenToSvg(x: number, y: number): [number, number] {
  if (!ctm) ctm = root.getScreenCTM()?.inverse() ?? new DOMMatrix();
  return [ctm.a * x + ctm.c * y + ctm.e, ctm.b * x + ctm.d * y + ctm.f];
}

/** Real system cursor (window-local CSS px from Rust) -> SVG space. */
/** lying on top of the active window (Rust found it and moved the cat there) */
function setPerched(on: boolean) {
  if (on === perched) return;
  perched = on;
  root.classList.toggle("perched", on);
  for (const h of [0, 1] as const) paws[h].task = paws[h].task === "mouse" ? "rest" : paws[h].task;
  syncPose();
  if (!on) for (const h of [0, 1] as const) returnPaw(h);
}

// Clicks pass through the transparent parts of the cat's window (e.g. to the title bar of
// the window it lies on); only the cat itself takes the mouse.
let interactive: boolean | null = null;
let dragging = false;
function updateInteractive(lx: number, ly: number) {
  const inside = lx >= 0 && ly >= 0 && lx < window.innerWidth && ly < window.innerHeight;
  const hitEl = inside ? document.elementFromPoint(lx, ly) : null;
  const on = dragging || (!!hitEl && hitEl !== root && root.contains(hitEl) && !(perched && el.desk.contains(hitEl)));
  if (on !== interactive) {
    interactive = on;
    invoke("set_interactive", { on }).catch(() => {});
  }
}

function onCursor(lx: number, ly: number) {
  updateInteractive(lx, ly);
  const now = performance.now();
  const p = screenToSvg(lx, ly);
  const prev = cursor;
  cursor = p;
  if (prev) {
    const dt = Math.max(0.016, (now - lastCursorAt) / 1000);
    const jx = p[0] - prev[0], jy = p[1] - prev[1];
    // smoothed velocity (svg units / s)
    velX = velX * 0.4 + (jx / dt) * 0.6;
    velY = velY * 0.4 + (jy / dt) * 0.6;
    const jump = Math.hypot(jx, jy);
    // CURIOUS: a sudden big cursor jump makes the cat tilt its head toward it
    if (jump > 160 && now - lastCurious > 1500 && mode === "awake" && settings.eyes) {
      lastCurious = now;
      headRot.to(clamp(jx * 0.02, -6, 6));
      clearTimeout(curiousTimer);
      curiousTimer = window.setTimeout(() => headRot.to(0), 700);
    }
    // the cat's mouse slides with the real one (and returns to centre when it stops)
    if (Math.hypot(velX, velY) > 40) {
      activity();
      mouseX.to(clamp(velX * 0.006, -7, 7));
      mouseY.to(clamp(velY * 0.006, -5, 5));
      clearTimeout(mouseBackTimer);
      mouseBackTimer = window.setTimeout(() => {
        velX = velY = 0;
        mouseX.to(0);
        mouseY.to(0);
        followMouse();
      }, 140);
      useMouse();
      followMouse();
    }
  }
  lastCursorAt = now;
  if (lookAway && Math.hypot(velX, velY) > 200) lookAway = null; // snap back to a moving cursor
  aimEyes();
}

function lookAwayLoop() {
  // now and then glance elsewhere for a moment while the cursor is still
  if (mode === "awake" && settings?.eyes && performance.now() - lastCursorAt > 2500) {
    lookAway = [rand(60, 240), rand(20, 160)];
    aimEyes();
    setTimeout(() => {
      lookAway = null;
      aimEyes();
    }, rand(600, 1200));
  }
  setTimeout(lookAwayLoop, rand(7000, 16000));
}

function tailLoop() {
  if (mode !== "sleep") tail.impulse(rand(25, 55) * (Math.random() < 0.5 ? -1 : 1));
  setTimeout(tailLoop, rand(8000, 16000));
}

function earLoop() {
  if (mode !== "sleep") {
    const cls = Math.random() < 0.5 ? "twitchL" : "twitchR";
    root.classList.add(cls);
    setTimeout(() => root.classList.remove(cls), 240);
  }
  setTimeout(earLoop, rand(4000, 11000));
}

function blinkLoop() {
  if (mode !== "sleep" && !root.classList.contains("pet")) {
    root.classList.add("blink");
    setTimeout(() => root.classList.remove("blink"), 120);
    if (Math.random() < 0.18)
      setTimeout(() => {
        root.classList.add("blink");
        setTimeout(() => root.classList.remove("blink"), 110);
      }, 260); // occasional double blink
  }
  setTimeout(blinkLoop, rand(2500, 6500));
}

// ======================================================================================
// Modes / idle
// ======================================================================================
function setMode(m: Mode) {
  if (m === mode) return;
  mode = m;
  root.classList.remove("awake", "daydream", "sleep");
  root.classList.add(m);
  if (m !== "awake") {
    lookAway = null;
    headRot.to(0);
  }
  for (const h of [0, 1] as const) if (!paws[h].held.size && (m !== "awake" || paws[h].task !== "mouse")) returnPaw(h);
  aimEyes();
}

let stillTimer = 0;
function activity() {
  lastActivity = performance.now();
  root.classList.remove("still");
  clearTimeout(stillTimer);
  stillTimer = window.setTimeout(() => root.classList.add("still"), 5000);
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

let badgeTimer = 0;
function showBadge(text: string) {
  el.badge.textContent = text;
  el.badge.classList.add("on");
  clearTimeout(badgeTimer);
  badgeTimer = window.setTimeout(() => el.badge.classList.remove("on"), 700);
}

// ======================================================================================
// Typed characters
// ======================================================================================
const SYMBOL: Record<string, string> = {
  space: "␣", enter: "⏎", backspace: "⌫", tab: "⇥", caps: "⇪", lshift: "⇧", rshift: "⇧",
  lctrl: "⌃", lalt: "⌥", ralt: "⌥", lmeta: "⌘", rmeta: "⌘", left: "←", right: "→", updown: "↕",
};
if (!/Mac/i.test(navigator.platform)) Object.assign(SYMBOL, { lalt: "Alt", ralt: "Alt", lctrl: "Ctrl", lmeta: "⊞", rmeta: "⊞" });
function pop(k: KeyDef, ch: string) {
  const [x, y] = keyCenter(k);
  popAt(x, y - 14, ch.trim() ? ch : SYMBOL[k.name] ?? k.label.toLowerCase());
}
function popAt(x: number, y: number, text: string, cls = "pop") {
  if (!text) return;
  while (el.pops.childElementCount > 14) el.pops.firstElementChild!.remove();
  const t = document.createElementNS(NS, "text");
  t.setAttribute("class", cls);
  t.setAttribute("x", x.toFixed(1));
  t.setAttribute("y", y.toFixed(1));
  t.textContent = text;
  t.addEventListener("animationend", () => t.remove(), { once: true });
  el.pops.appendChild(t);
}

// ======================================================================================
// Cold: Snowdesk is snowing on the cat
// ======================================================================================
function setCold(on: boolean) {
  cold = on;
  root.classList.toggle("cold", on);
  clearTimeout(shiverTimer);
  if (on) shiverLoop();
}

/** asleep in the snow: a shiver every few seconds (a burst of little kicks) */
function shiverLoop() {
  if (!cold) return;
  if (mode === "sleep") {
    for (let i = 0; i < 7; i++) setTimeout(() => shiver.impulse((i % 2 ? -1 : 1) * rand(38, 52)), i * 75);
    root.classList.add("brr");
    setTimeout(() => root.classList.remove("brr"), 700);
  }
  shiverTimer = window.setTimeout(shiverLoop, mode === "sleep" ? rand(2200, 4200) : 3000);
}

// ======================================================================================
// Fatigue: a long typing streak wears the cat out
// ======================================================================================
const TIRED_AT = [10, 20, 31]; // keys in a row for stage 1 / 2 / 3
const TIRED_REST_MS = 1800; // a pause this long and it has caught its breath again
const NOT_TYPING = new Set(["lshift", "rshift", "lctrl", "lalt", "ralt", "lmeta", "rmeta", "caps", "tab", "left", "right", "updown"]);
let streak = 0;
let restTimer = 0;
let missIn = 3; // exhausted: keys until the next one it misses

function setTired(s: number) {
  if (s === tiredStage) return;
  const prev = tiredStage;
  tiredStage = s;
  root.classList.remove("tired1", "tired2", "tired3");
  if (s) root.classList.add("tired" + s);
  lid.to([0, 6, 12.5, 16.5][s]);
  lidTilt.to([0, 3, 8, 5][s]);
  droop.to([0, 0.5, 2.2, 0][s]);
  if (s === 3) missIn = 2 + Math.floor(Math.random() * 3);
  syncPose();
  if (s === 0 && prev >= 2) {
    // caught its breath: a relieved blink and a tail swish
    tail.impulse(45);
    root.classList.add("blink");
    setTimeout(() => root.classList.remove("blink"), 160);
  }
}

function rest() {
  clearTimeout(restTimer);
  streak = 0;
  setTired(0);
}

/** One real keystroke. Modifiers and arrows don't count as typing. */
function countKey(k?: KeyDef) {
  if (settings?.tired === false || (k && NOT_TYPING.has(k.name))) return;
  streak++;
  clearTimeout(restTimer);
  restTimer = window.setTimeout(rest, TIRED_REST_MS);
  setTired(streak >= TIRED_AT[2] ? 3 : streak >= TIRED_AT[1] ? 2 : streak >= TIRED_AT[0] ? 1 : 0);
}

/** Exhausted: it types a few keys, then lets one slip by. */
function missesThis(): boolean {
  if (tiredStage !== 3) return false;
  if (--missIn > 0) return false;
  missIn = 3 + Math.floor(Math.random() * 3);
  return true;
}

/** little impact lines on both sides of a heavy paw */
function thud(x: number, y: number, big: boolean) {
  while (el.fx.childElementCount > 6) el.fx.firstElementChild!.remove();
  const s = big ? 1.35 : 1;
  const g = document.createElementNS(NS, "path");
  const l = (x1: number, y1: number, x2: number, y2: number) => `M${f2(x + x1 * s)} ${f2(y + y1 * s)} L${f2(x + x2 * s)} ${f2(y + y2 * s)}`;
  g.setAttribute("class", "thud");
  g.setAttribute("d", [l(-15, -1, -21, -5), l(-15, 5, -22, 6), l(15, -1, 21, -5), l(15, 5, 22, 6)].join(" ") + (big ? " " + l(-6, -15, -8, -21) + " " + l(6, -15, 8, -21) : ""));
  g.addEventListener("animationend", () => g.remove(), { once: true });
  el.fx.appendChild(g);
}

/**
 * Put the paw down on (x, y). Fresh: a quick tap. Working hard: the paw rises first and then
 * comes down hard. Exhausted: a slow, soft, lazy press.
 */
function strike(p: Paw, x: number, y: number, kEl: SVGGElement | undefined, id: number) {
  p.land?.(); // a new key arrived during the previous wind-up: land that one now
  const st = tiredStage;
  const now = performance.now();
  const light = () => {
    if (!kEl) return;
    kEl.classList.add("on");
    if (!p.held.has(id)) setTimeout(() => { if (!p.held.has(id)) kEl.classList.remove("on"); }, 110);
  };
  if (st === 0) {
    // each strike is a little different; long reaches (e.g. off the mouse) are softer
    const reach = Math.hypot(x - p.x.x, y - p.y.x);
    p.go(x, y, rand(780, 1050) * clamp(40 / (reach || 1), 0.45, 1), rand(0.6, 0.7));
    p.press.to(1);
    p.wrist.to(rand(-5, 5));
    dip.impulse(lounging ? rand(3, 6) : rand(10, 18));
    p.lastStrike = now;
    light();
    return;
  }
  // wind-up: raise the paw (short on fast typing so it keeps up)
  const lift = st === 1 ? 12 : st === 2 ? 20 : 6;
  const wind = st === 3 ? 190 : clamp((now - p.lastStrike) * 0.45, 45, st === 2 ? 115 : 85);
  const out = p.h === 0 ? 1 : -1;
  if (st === 3) p.go(x + rand(-1.5, 1.5), y - lift, 210, 0.85);
  else p.go(x + out * (st === 2 ? 3 : 1.5), y - lift, 1100, 0.78);
  p.press.to(0);
  p.wrist.to(st === 3 ? rand(-3, 3) : out * (st === 2 ? 14 : 8)); // cocked back before the hit
  const land = () => {
    clearTimeout(p.landTimer);
    p.land = null;
    p.lastStrike = performance.now();
    if (st === 3) {
      p.x.tune(260, 0.85).to(x);
      p.y.tune(280, 0.8).to(y);
      p.press.to(0.65);
      p.wrist.to(0);
      dip.impulse(rand(2, 4));
    } else {
      const hard = st === 2;
      p.x.tune(1800, 0.55).to(x);
      p.y.tune(hard ? 2600 : 2000, 0.42).to(y);
      p.y.impulse(hard ? 260 : 170);
      p.press.to(1);
      p.press.impulse(hard ? 16 : 9);
      p.wrist.to(rand(-3, 3));
      dip.impulse(lounging ? rand(5, 8) : hard ? rand(26, 34) : rand(18, 24));
      if (!perched) deskY.impulse(hard ? 60 : 32);
      thud(x, y + 2, hard);
      if (hard && Math.random() < 0.4) tail.impulse(rand(-30, 30));
    }
    light();
    if (!p.held.size) {
      // the key was already let go: lift off after the impact, then drift back
      setTimeout(() => {
        if (p.held.size) return;
        p.press.to(0);
        p.wrist.to(0);
      }, st === 3 ? 160 : 90);
      scheduleReturn(p, st === 3 ? 160 : 60);
    }
  };
  p.land = land;
  p.landTimer = window.setTimeout(land, wind);
}

// ======================================================================================
// Input from Rust
// ======================================================================================
const keyRelease = new Map<number, number>();

/** TYPING: one real key event -> one physical reaction of the right paw. */
function onKey(id: number, hand: number, down: boolean, ch = "") {
  activity();
  const h = (hand ? 1 : 0) as 0 | 1;
  const p = paws[h];
  const k = id === 255 ? undefined : layout[id];
  const kEl = k ? keyEls[id] : undefined;
  if (down) {
    countKey(k);
    const text = k ? (ch.trim() ? ch : SYMBOL[k.name] ?? k.label.toLowerCase()) : "";
    if (missesThis()) {
      // too tired: this one slips by. The paw doesn't move, the key stays up, the letter drops.
      const [mx, my] = perched ? REST_L[h] : k ? keyCenter(k) : [150, 170];
      if (text) popAt(mx, my - 14, text, "pop miss");
      lid.impulse(40); // eyes sag for a moment
      return;
    }
    p.held.add(id);
    p.lastKey = performance.now();
    p.task = "key";
    clearTimeout(p.returnTimer);
    if (kEl) {
      clearTimeout(keyRelease.get(id)); // safety net if a key-up is ever swallowed
      keyRelease.set(id, window.setTimeout(() => onKey(id, hand, false), 4000));
    }
    let x: number, y: number;
    if (perched) {
      // lying on a window: no keyboard here, the paws just tap along on the edge
      const [rx, ry] = REST_L[h];
      x = rx + rand(-4, 4) + (h === 0 ? 3 : -3);
      y = ry + rand(-1, 2);
      if (tiredStage) strike(p, x, y, undefined, id);
      else {
        p.go(x, y, rand(560, 720), 0.66);
        p.press.to(1);
        p.wrist.to(rand(-7, 7));
        dip.impulse(rand(2, 5));
      }
      if (k) popAt(x, y - 16, text);
      else showBadge(h ? "right paw" : "left paw");
      return;
    }
    if (k) {
      [x, y] = keyCenter(k);
      y += 3.5; // sit slightly low so the lit key peeks out
      pop(k, ch);
    } else {
      [x, y] = h ? [118, 182] : [182, 182];
      showBadge(h ? "right paw" : "left paw");
    }
    x = avoidOther(h, x + rand(-1.2, 1.2));
    strike(p, x, y, kEl, id);
    if (Math.random() < 0.25) tail.impulse(rand(-20, 20));
    updateLean();
  } else {
    if (!p.held.delete(id)) return;
    if (kEl) {
      kEl.classList.remove("on");
      clearTimeout(keyRelease.get(id));
      keyRelease.delete(id);
    }
    if (p.held.size) return;
    if (p.land) return; // released during a wind-up: the landing lifts the paw and sends it back
    p.press.to(0);
    p.wrist.to(0);
    p.y.to(p.y.t - 1.5); // lift off the key
    scheduleReturn(p);
  }
}

/** After the last key is let go, the paw drifts back (or to the mouse it was just using). */
function scheduleReturn(p: Paw, extra = 0) {
  clearTimeout(p.returnTimer);
  p.returnTimer = window.setTimeout(() => {
    if (p.held.size || p.land) return;
    if (p.h === 1 && !perched && performance.now() - lastMouseUse < 1500) {
      p.task = "rest";
      useMouse(true);
    } else returnPaw(p.h);
  }, rand(150, 230) + extra);
}

/** CLICKING: paw squashes onto the button, wrist reacts, tail flicks. */
function onButton(b: number, down: boolean) {
  activity();
  mouseHeld = Math.max(0, mouseHeld + (down ? 1 : -1));
  if (b < 2) el.mbtn[b].classList.toggle("on", down);
  useMouse();
  const p = paws[1];
  if (perched) {
    // no mouse here: the paw by its chin twitches at each click
    if (down) {
      p.go(REST_L[1][0] - 4, REST_L[1][1] + 1, 700, 0.6);
      p.press.to(1);
      p.wrist.impulse(b === 1 ? -50 : 50);
      tail.impulse(rand(20, 35) * (b === 1 ? -1 : 1));
    } else {
      p.press.to(0);
      returnPaw(1);
    }
    return;
  }
  if (p.task !== "mouse") return;
  if (down) {
    p.press.to(1);
    // left button is on the cat's left = our right: nudge the paw toward the pressed side
    p.x.to(MOUSE_PAW[0] + mouseX.t + (b === 0 ? 3.5 : b === 1 ? -3.5 : 0));
    p.y.to(MOUSE_PAW[1] + mouseY.t + 2.5);
    p.wrist.impulse(b === 1 ? -60 : 60);
    mouseY.impulse(25);
    tail.impulse(rand(30, 50) * (b === 1 ? -1 : 1));
  } else {
    p.press.to(0);
    followMouse();
  }
}

let wheelTimer = 0;
function onWheel(dir: number) {
  activity();
  useMouse();
  if (paws[1].task === "mouse") paws[1].press.impulse(6);
  el.wheel.classList.remove("spin-up", "spin-down");
  void el.wheel.getBoundingClientRect(); // restart the CSS animation
  el.wheel.classList.add(dir > 0 ? "spin-up" : "spin-down");
  clearTimeout(wheelTimer);
  wheelTimer = window.setTimeout(() => el.wheel.classList.remove("spin-up", "spin-down"), 420);
}

const COAT_KEYS = Object.keys(COATS.ginger).concat(["modkey", "acc"]) as (keyof Coat)[];
function applySettings(s: Settings) {
  settings = s;
  const c = COATS[s.coat] ?? COATS.ginger;
  const st = document.documentElement.style;
  for (const k of COAT_KEYS) {
    const v = c[k];
    if (v) st.setProperty(`--${k}`, v);
    else st.removeProperty(`--${k}`);
  }
  root.style.opacity = String(s.opacity / 100);
  document.body.classList.toggle("green", s.green);
  root.classList.toggle("privacy", s.privacy);
  if (s.tired === false) rest();
  syncPose();
  aimEyes();
}

// ======================================================================================
// Pointer: pat the head, drag the rest, right-click for the menu
// ======================================================================================
const headHit = $<SVGEllipseElement>("headhit");
const endPet = () => root.classList.remove("pet");
headHit.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  e.stopPropagation();
  activity();
  root.classList.add("pet");
  headRot.to(-6);
  setTimeout(() => headRot.to(0), 900);
});
headHit.addEventListener("pointerleave", endPet);
window.addEventListener("pointerup", endPet);
window.addEventListener("blur", endPet);
root.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  dragging = true;
  getCurrentWindow().startDragging().catch(() => {}).finally(() => setTimeout(() => (dragging = false), 300));
});
window.addEventListener("pointerup", () => (dragging = false));
window.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  invoke("show_menu").catch(() => {});
});
window.addEventListener("keydown", (e) => e.preventDefault());

// ======================================================================================
// Boot
// ======================================================================================
async function boot() {
  const init = await invoke<{ layout: KeyDef[]; settings: Settings }>("get_init");
  layout = init.layout;
  buildKeyboard();
  applySettings(init.settings);
  render();
  activity();
  blinkLoop();
  setTimeout(earLoop, 3000);
  setTimeout(tailLoop, 4000);
  setTimeout(lookAwayLoop, 9000);
  await Promise.all([
    listen<[number, number, number, string]>("k", (e) => onKey(e.payload[0], e.payload[1], e.payload[2] === 1, e.payload[3])),
    listen<[number, number]>("b", (e) => onButton(e.payload[0], e.payload[1] === 1)),
    listen<number>("w", (e) => onWheel(e.payload)),
    listen<[number, number]>("c", (e) => onCursor(e.payload[0], e.payload[1])),
    listen<Settings>("s", (e) => applySettings(e.payload)),
    listen<boolean>("perch", (e) => setPerched(e.payload)),
    listen<boolean>("cold", (e) => setCold(e.payload)),
  ]);
}

boot();

// test hooks (only when a test harness sets window.__TEST__)
if ((window as any).__TEST__) {
  Object.assign(window as any, {
    __setMode: setMode,
    __setPose: setPose,
    __setPerched: setPerched,
    __setCold: setCold,
    __state: () => ({
      mode,
      streak,
      tiredStage,
      lounging,
      active: springs.map((x, i) => [i, x.x, x.t, x.v]).filter((a) => a[1] !== a[2] || a[3] !== 0),
      paws: paws.map((p) => ({ task: p.task, x: p.x.x, y: p.y.x })),
      raf: rafId !== 0,
      pupils: pupX.map((s, i) => [s.x, pupY[i].x]),
    }),
  });
}
