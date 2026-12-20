/**
 * The Bopfin shark mark: a vector trace of `public/bopfin-shark.png` and the rig that makes it swim.
 *
 * The silhouette is bound to a spine running snout → tail. On hover a travelling wave runs down that
 * spine and every control point of the outline is carried along with it, so the whole body bends as
 * one continuous shape (no hinges, no seams). The pectoral fin is the only separate piece: it rides
 * the body at its shoulder and adds a sweep of its own, with its root buried inside the body.
 *
 * Everything is written through SVG attributes (`d`, `transform`) and class names, never inline
 * styles, so it runs under the site's `style-src 'self'` policy.
 */

// ── Artwork (512-unit grid, same framing as the PNG) ────────────────────────────────────────────

/** Body, dorsal fin, tail and jaw line, followed by the belly stripe (its root tucks under the fin). */
const BODY =
  'M106.5 493.5C94.4 473.3 89.5 448 92.3 424.6C94.2 409.1 100.2 392.3 99.9 377.3C96.8 372.2 93.3 367.4 90.1 362.3C81.5 348.4 74 333.1 69.3 317.4C52.9 262.2 61.3 207 92.9 158.7C103.4 142.8 116.4 127.8 130.7 115.1C136.1 110.4 141.8 106 147 101.2C156.1 77.2 144.2 53.7 127.1 36.7C122.7 32.3 117.5 28.9 113.1 24.6C112.9 24.4 113 23.9 112.8 23.7C140.6 11.7 178.9 20.3 205.6 32.2C218.3 37.9 229.9 45.3 241.6 52.6C253.6 49.9 265.5 45.8 277.6 43.3C315.8 35.3 355.6 32.4 394.6 35.7C408.1 36.8 421.3 38.4 434.4 41.8C439.2 43 445.8 44 449.4 48C452.7 51.9 451 58.1 449.4 62.3C445.1 73.4 438.7 83.7 431.4 93.1C406.9 124.7 372.4 147.5 336.6 164.4C329.7 167.7 322.5 171.3 315.3 173.1C315.3 172.8 314.9 172.6 314.9 172.3C315.1 169.1 317.1 160.7 317.8 157.3C321.9 155.1 326.2 153.6 330.5 151.8C337.2 149.1 343.9 145.9 350.4 142.7C380 128.4 411.7 106.5 430.5 79.2C432.8 75.8 435.9 72.2 437.6 68.4C437.7 68.1 437.3 67.8 437.4 67.5C412.2 86.7 385 101.2 355.4 112.7C348.2 115.5 340.7 117.7 333.5 120.3C328.2 122.2 322.9 124.2 317.6 125.9C257.5 144 201 153.1 153.7 199C122.6 229.1 104.8 272 111.9 315.4C113.8 326.7 118.1 345.2 125 354.5C132.2 364.1 147.3 363.1 157.9 364.4C162.8 365 167.7 365.9 172.6 366.6C196.9 370.3 223.2 382.3 238.3 402.5C237.7 402.5 237.1 403 236.4 402.9C235.4 402.8 234.6 402.3 233.6 402.1C226.8 401 219.6 400.5 212.7 400.2C193.3 399.3 162.9 404.9 144.5 411.5C131.8 427.8 121.4 446.1 114.3 465.6C111.9 472.1 109.9 479.2 108.5 486C108.1 487.9 108.2 490.1 107.6 491.9C107.4 492.5 106.7 492.9 106.5 493.5Z' +
  'M262.6 194.1C256.6 194.9 250.3 195.4 244.3 196.5C239.5 197.4 234.8 199.4 230.1 200.9C196.9 211.4 163.3 228.1 141.5 256.2C134.7 265.1 129.3 275.2 125.2 285.6C123.8 289.1 123.2 293.1 121.8 296.5C121.7 296.7 121.2 296.6 121.1 296.8C121.1 296.6 120.5 296.5 120.5 296.3C120.4 293.7 121.3 290.9 121.7 288.4C123.1 280 125.3 272.2 128.7 264.3C147 222.2 190.6 197 232.5 183.3C240.4 180.7 248.5 178.6 256.5 176.2C258.6 182.2 260.6 188.2 262.6 194.1Z';

/** Pectoral fin. Everything above the armpit sits inside the body, so sweeping it never opens a gap. */
const FIN =
  'M312.2 104.9C311.5 115.6 311.1 126.2 310.2 136.9C310 140.2 310.2 143.6 309.9 146.8C306.2 181 296.5 216.2 271.4 241.1C264.4 248.1 255.9 255 247 258.4C247.6 253.6 249 249 249.8 244.3C250.2 241.9 250.1 239.3 250.4 236.9C253.4 210.1 248 195.4 237 171.6C237.1 170.9 236.9 170 237.1 169.2C239.2 159.5 248.8 150.7 255.9 144.6C261.4 139.9 266.6 134.7 272 129.7C277.4 121.7 297.1 96.2 308.7 101.6C310.4 102.4 311 103.6 312.2 104.9Z';

/** The deeper band along the belly side of the body; its inner edge is the body's own edge. */
const SHADE =
  'M351.7 114.1C336.6 119.6 321.5 124.8 306 129.3C284 135.7 261.4 140.7 239.8 148.4C200.7 162.4 161.5 184.2 136.6 218.4C115.1 247.8 105.7 284.4 112.7 320.2C114.4 329.4 120 350.6 127.1 356.7C135.9 364.3 154 364 165.2 365.6C151.1 366.1 135.7 371.7 122.3 365C106.5 357.1 98.6 337.3 94.2 321.4C82.7 279.5 90.8 235.2 113.5 198.5C136.7 160.9 173.2 133.1 212 113C220.7 108.5 229.6 104 238.9 100.6C253.3 95.1 268.7 91.9 283.6 87.8C301 83 318.1 77.4 335 71.2C340.6 85.5 346.1 99.8 351.7 114.1Z';

/** Centreline, snout → past the tail fork. Only a guide for the swim wave; never drawn. */
const SPINE = [450, 50, 404, 62, 340, 74, 276, 90, 202, 122, 142, 165, 100, 224, 89, 296, 96, 333, 113, 366, 144.5, 411.5, 178, 457];

/** Shoulder joint the pectoral fin turns about. */
const SHOULDER: readonly [number, number] = [284, 127];

/** Current streaks: [class suffix, path]. Each is drawn head → tail so its dash drifts backwards. */
const STREAKS: readonly (readonly [string, string])[] = [
  ['a', 'M92 44C50 92 20 164 16 246'],
  ['b', 'M404 196C352 252 292 296 214 322'],
  ['c', 'M60 352C56 398 60 440 76 482'],
  ['d', 'M480 2C408 -16 330 -14 258 6'],
];

/** Bubbles: [class suffix, cx, cy, r]. Where each one drifts to is set per class in style.css. */
const BUBBLES: readonly (readonly [string, number, number, number])[] = [
  ['a', 196, 346, 10],
  ['b', 44, 420, 8],
  ['c', 258, 322, 7],
  ['d', 26, 318, 9],
  ['e', 84, 498, 7],
];

/**
 * Markup for one shark mark. `uid` keeps the gradient ids unique per instance (`shark-grad-nav`,
 * `shark-grad-foot`, …) so several marks can share a page.
 */
export function sharkMark(uid: string): string {
  const grad = `shark-grad-${uid}`;
  const shade = `shark-shade-${uid}`;
  return `<svg class="shark-mark" viewBox="0 0 512 512" width="38" height="38" fill="none" aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id="${grad}" gradientUnits="userSpaceOnUse" x1="37" y1="301" x2="400" y2="61">
        <stop offset="0" stop-color="#5b4df0"/><stop offset=".5" stop-color="#38a9e8"/><stop offset="1" stop-color="#34d399"/>
      </linearGradient>
      <linearGradient id="${shade}" gradientUnits="userSpaceOnUse" x1="120" y1="360" x2="300" y2="100">
        <stop offset="0" stop-color="#4435c3" stop-opacity=".17"/><stop offset=".28" stop-color="#4435c3" stop-opacity=".32"/><stop offset=".52" stop-color="#4435c3" stop-opacity=".32"/><stop offset=".78" stop-color="#4435c3" stop-opacity=".15"/><stop offset="1" stop-color="#4435c3" stop-opacity="0"/>
      </linearGradient>
    </defs>
    <g class="shark-water">
      ${STREAKS.map(([key, d]) => `<path class="shark-streak shark-streak-${key}" pathLength="100" d="${d}"/>`).join('')}
      ${BUBBLES.map(([key, cx, cy, r]) => `<circle class="shark-bubble shark-bubble-${key}" cx="${cx}" cy="${cy}" r="${r}"/>`).join('')}
    </g>
    <g class="shark-swim">
      <path class="shark-body" fill="url(#${grad})" d="${BODY}"/>
      <path class="shark-fin" fill="url(#${grad})" d="${FIN}"/>
      <path class="shark-shade" fill="url(#${shade})" d="${SHADE}"/>
    </g>
  </svg>`;
}

// ── Swim tuning (lengths in artwork units; the mark is 512 units tall) ──────────────────────────

const TAU = Math.PI * 2;
/** Sideways travel of the tail at full stroke. */
const TAIL_AMPLITUDE = 38;
/**
 * Amplitude along the body as a share of the tail's: a little at the snout (the head yaws against
 * the tail), least just behind the head, then growing all the way down. `e0 + e1·σ + e2·σ²`.
 */
const ENVELOPE: readonly [number, number, number] = [0.2, -0.66, 1.46];
/** Body wavelengths visible along the spine: just under one, so the body draws a soft S. */
const WAVES = 0.92;
/** Tail beats per second while cruising, and the extra it gets in the first moment of a burst. */
const CRUISE_HZ = 1.12;
const BURST_HZ = 0.6;
/**
 * Where the tail fin begins along the spine. Past it the fin is a blade that swings from its root
 * rather than a stretch of body, so its lobes keep their shape through the stroke.
 */
const TAIL_ROOT = 0.845;
/** How far fin tips and tail lobes trail the body's own turn (in beat cycles): soft, not rigid. */
const TIP_LAG = 0.1;
/** Distance from the spine at which a tip trails by the full `TIP_LAG`. */
const TIP_REACH = 130;
/** Slow whole-body curl that rides with the glide path, pivoting behind the head. */
const CURL = 30;
const CURL_PIVOT = 0.36;
/** Seconds for one lap of the figure-eight glide. */
const GLIDE_SECONDS = 3.4;
/**
 * Forward glide the shark holds while swimming, then the half-widths of the figure-eight it cruises
 * around that spot. At the 38px nav size 13.5 units are one pixel, so this is a few pixels of travel:
 * enough to read as going somewhere, never enough to reach the wordmark beside it.
 */
const SURGE: readonly [number, number] = [44, -19];
const EIGHT: readonly [number, number] = [36, 21];
/** Nose-up / nose-down pitch (degrees) as it rises and dips, turning about the body's middle. */
const PITCH = 4.2;
const PITCH_CENTRE: readonly [number, number] = [232, 236];
/** Pectoral fin (degrees): resting tuck while under way, extra tuck in a burst, sweep, slow steer. */
const FIN_TUCK = 4;
const FIN_BURST = 7;
const FIN_SWEEP = 6;
const FIN_STEER = 3;
/** Spring rates (1/s) for easing into the swim and for settling back to the resting pose. */
const EASE_IN = 8.5;
const EASE_OUT = 5.2;
/** A tap on a touch screen has no hover to hold it, so give it a short swim of its own. */
const TOUCH_SWIM_MS = 2200;

// ── Geometry: bind the outline to the spine ─────────────────────────────────────────────────────

interface Spine {
  x: Float64Array;
  y: Float64Array;
  tx: Float64Array;
  ty: Float64Array;
  at: Float64Array;
  length: number;
}

/** Catmull-Rom through the control points, sampled densely enough to treat as a smooth curve. */
function buildSpine(ctrl: readonly number[], perSpan = 16): Spine {
  const n = ctrl.length / 2;
  // Control point `i` on one axis (0 = x, 1 = y); past either end, mirror the last span outward.
  const ctrlAt = (i: number, axis: number): number => {
    if (i < 0) return 2 * ctrl[axis] - ctrl[2 + axis];
    if (i >= n) return 2 * ctrl[2 * n - 2 + axis] - ctrl[2 * n - 4 + axis];
    return ctrl[2 * i + axis];
  };
  const cr = (a: number, b: number, c: number, d: number, t: number): number =>
    0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t * t * t);
  const count = (n - 1) * perSpan + 1;
  const x = new Float64Array(count);
  const y = new Float64Array(count);
  for (let i = 0; i < count; i++) {
    const span = Math.min(n - 2, Math.floor(i / perSpan));
    const t = i / perSpan - span;
    x[i] = cr(ctrlAt(span - 1, 0), ctrlAt(span, 0), ctrlAt(span + 1, 0), ctrlAt(span + 2, 0), t);
    y[i] = cr(ctrlAt(span - 1, 1), ctrlAt(span, 1), ctrlAt(span + 1, 1), ctrlAt(span + 2, 1), t);
  }
  const at = new Float64Array(count);
  for (let i = 1; i < count; i++) at[i] = at[i - 1] + Math.hypot(x[i] - x[i - 1], y[i] - y[i - 1]);
  const tx = new Float64Array(count);
  const ty = new Float64Array(count);
  for (let i = 0; i < count; i++) {
    const a = Math.max(0, i - 1);
    const b = Math.min(count - 1, i + 1);
    const len = Math.hypot(x[b] - x[a], y[b] - y[a]);
    tx[i] = (x[b] - x[a]) / len;
    ty[i] = (y[b] - y[a]) / len;
  }
  return { x, y, tx, ty, at, length: at[count - 1] };
}

/** Per point: spine anchor (x, y), spine normal (x, y), offset from the anchor (x, y), σ, tip-lag weight. */
const STRIDE = 8;

/** Anchor one point to the nearest spot on the spine; the ends run on straight so tips stay attached. */
function bindPoint(spine: Spine, x: number, y: number, out: Float64Array, o: number): void {
  const last = spine.x.length - 2;
  let best = Infinity;
  let seg = 0;
  let along = 0;
  for (let i = 0; i <= last; i++) {
    const dx = spine.x[i + 1] - spine.x[i];
    const dy = spine.y[i + 1] - spine.y[i];
    let u = ((x - spine.x[i]) * dx + (y - spine.y[i]) * dy) / (dx * dx + dy * dy);
    if (i > 0 && u < 0) u = 0;
    if (i < last && u > 1) u = 1;
    const ex = x - spine.x[i] - dx * u;
    const ey = y - spine.y[i] - dy * u;
    const dist = ex * ex + ey * ey;
    if (dist < best) {
      best = dist;
      seg = i;
      along = u;
    }
  }
  if ((spine.at[seg] + (spine.at[seg + 1] - spine.at[seg]) * along) / spine.length > TAIL_ROOT) {
    // Tail fin: hang the point off the fin's root instead of the nearest stretch of spine.
    const root = TAIL_ROOT * spine.length;
    seg = last;
    while (seg > 0 && spine.at[seg] > root) seg--;
    along = (root - spine.at[seg]) / (spine.at[seg + 1] - spine.at[seg]);
  }
  const mix = Math.min(1, Math.max(0, along));
  let tx = spine.tx[seg] + (spine.tx[seg + 1] - spine.tx[seg]) * mix;
  let ty = spine.ty[seg] + (spine.ty[seg + 1] - spine.ty[seg]) * mix;
  const tl = Math.hypot(tx, ty);
  tx /= tl;
  ty /= tl;
  const ax = spine.x[seg] + (spine.x[seg + 1] - spine.x[seg]) * along;
  const ay = spine.y[seg] + (spine.y[seg + 1] - spine.y[seg]) * along;
  out[o] = ax;
  out[o + 1] = ay;
  out[o + 2] = -ty;
  out[o + 3] = tx;
  out[o + 4] = x - ax;
  out[o + 5] = y - ay;
  out[o + 6] = (spine.at[seg] + (spine.at[seg + 1] - spine.at[seg]) * along) / spine.length;
  out[o + 7] = Math.min(1, Math.hypot(x - ax, y - ay) / TIP_REACH) ** 1.5;
}

/** A path as flat points: per subpath a start point, then (control, control, end) per curve. */
interface Outline {
  points: Float64Array;
  /** Point count of each subpath. */
  subpaths: number[];
}

/** Read an `M…C…Z` path, splitting long curves so each piece bends faithfully under the wave. */
function readOutline(d: string, maxSpan = 44): Outline {
  const points: number[] = [];
  const subpaths: number[] = [];
  const split = (p: number[]): void => {
    const span =
      Math.hypot(p[2] - p[0], p[3] - p[1]) + Math.hypot(p[4] - p[2], p[5] - p[3]) + Math.hypot(p[6] - p[4], p[7] - p[5]);
    if (span <= maxSpan) {
      points.push(p[2], p[3], p[4], p[5], p[6], p[7]);
      subpaths[subpaths.length - 1] += 3;
      return;
    }
    const m = (a: number, b: number): number => (a + b) / 2;
    const abx = m(p[0], p[2]), aby = m(p[1], p[3]);
    const bcx = m(p[2], p[4]), bcy = m(p[3], p[5]);
    const cdx = m(p[4], p[6]), cdy = m(p[5], p[7]);
    const abcx = m(abx, bcx), abcy = m(aby, bcy);
    const bcdx = m(bcx, cdx), bcdy = m(bcy, cdy);
    const midx = m(abcx, bcdx), midy = m(abcy, bcdy);
    split([p[0], p[1], abx, aby, abcx, abcy, midx, midy]);
    split([midx, midy, bcdx, bcdy, cdx, cdy, p[6], p[7]]);
  };
  for (const [, op, args] of d.matchAll(/([MC])([^MCZ]*)/g)) {
    const v = args.trim().split(/[\s,]+/).map(Number);
    if (op === 'M') {
      points.push(v[0], v[1]);
      subpaths.push(1);
    } else {
      split([points[points.length - 2], points[points.length - 1], ...v]);
    }
  }
  return { points: Float64Array.from(points), subpaths };
}

const tenth = (v: number): number => Math.round(v * 10) / 10;

function writeOutline(points: Float64Array, subpaths: readonly number[]): string {
  let d = '';
  let i = 0;
  for (const count of subpaths) {
    const end = i + count * 2;
    d += `M${tenth(points[i])} ${tenth(points[i + 1])}`;
    // After the start point the rest come in threes (control, control, end): one `C` per six numbers.
    for (let o = i + 2; o < end; o += 2) {
      d += `${(o - i - 2) % 6 ? ' ' : 'C'}${tenth(points[o])} ${tenth(points[o + 1])}`;
    }
    d += 'Z';
    i = end;
  }
  return d;
}

interface Bound {
  subpaths: number[];
  bind: Float64Array;
  out: Float64Array;
}

interface Skeleton {
  length: number;
  body: Bound;
  shade: Bound;
  /** The fin is rigid: its points are kept relative to the shoulder, which is itself bound to the spine. */
  fin: { subpaths: number[]; rel: Float64Array; out: Float64Array; shoulder: Float64Array };
}

let skeleton: Skeleton | undefined;

/** Built on first use: nothing is computed until a shark is actually asked to swim. */
function rig(): Skeleton {
  if (skeleton) return skeleton;
  const spine = buildSpine(SPINE);
  const bound = (d: string): Bound => {
    const { points, subpaths } = readOutline(d);
    const bind = new Float64Array((points.length / 2) * STRIDE);
    for (let i = 0; i < points.length; i += 2) bindPoint(spine, points[i], points[i + 1], bind, (i / 2) * STRIDE);
    return { subpaths, bind, out: new Float64Array(points.length) };
  };
  const fin = readOutline(FIN);
  const shoulder = new Float64Array(STRIDE);
  bindPoint(spine, SHOULDER[0], SHOULDER[1], shoulder, 0);
  // The shoulder is a joint, not a tip: it turns exactly with the body.
  shoulder[7] = 0;
  const rel = fin.points.map((v, i) => v - SHOULDER[i % 2]);
  skeleton = {
    length: spine.length,
    body: bound(BODY),
    shade: bound(SHADE),
    fin: { subpaths: fin.subpaths, rel, out: new Float64Array(rel.length), shoulder },
  };
  return skeleton;
}

// ── The swim itself ─────────────────────────────────────────────────────────────────────────────

/** Sideways shift of the spine at σ, and how far the body has turned there. Written to `shift`/`turn`. */
let shift = 0;
let turn = 0;
function wave(sigma: number, lag: number, length: number, amp: number, phase: number, curl: number): void {
  const s = Math.min(1.04, Math.max(-0.03, sigma));
  const env = ENVELOPE[0] + s * (ENVELOPE[1] + s * ENVELOPE[2]);
  const slopeEnv = ENVELOPE[1] + 2 * ENVELOPE[2] * s;
  const arm = s - CURL_PIVOT;
  const here = TAU * (s * WAVES - phase);
  // Tips answer a moment late, which is what makes the fins read as soft.
  const late = here + TAU * TIP_LAG * lag;
  shift = amp * env * Math.sin(here) + curl * arm * arm;
  // The turn is the slope of that shift along the spine.
  const slope = amp * (slopeEnv * Math.sin(late) + env * TAU * WAVES * Math.cos(late)) + 2 * curl * arm;
  turn = Math.atan(slope / length);
}

function bend(part: Bound, length: number, amp: number, phase: number, curl: number): string {
  const { bind, out } = part;
  for (let i = 0, o = 0; i < bind.length; i += STRIDE, o += 2) {
    wave(bind[i + 6], bind[i + 7], length, amp, phase, curl);
    const cos = Math.cos(turn);
    const sin = Math.sin(turn);
    out[o] = bind[i] + bind[i + 2] * shift + bind[i + 4] * cos - bind[i + 5] * sin;
    out[o + 1] = bind[i + 1] + bind[i + 3] * shift + bind[i + 4] * sin + bind[i + 5] * cos;
  }
  return writeOutline(out, part.subpaths);
}

/** Where a swim is in its motion. Plain numbers, so it can be stepped and posed without a DOM. */
export interface Swim {
  /** 0 at rest → 1 swimming; every offset scales by it, so rest is exactly the drawn logo. */
  level: number;
  velocity: number;
  /** 1 at the moment the swim starts, fading out: the kick-off burst. */
  burst: number;
  /** Tail-beat phase and glide phase, in cycles. */
  beat: number;
  glide: number;
  clock: number;
}

export const newSwim = (): Swim => ({ level: 0, velocity: 0, burst: 0, beat: 0, glide: 0, clock: 0 });

/** Step a swim by `dt` seconds toward swimming (`want` 1) or rest (`want` 0). */
export function advance(swim: Swim, dt: number, want: number): void {
  const rate = want ? EASE_IN : EASE_OUT;
  swim.velocity += (rate * rate * (want - swim.level) - 2 * rate * swim.velocity) * dt;
  swim.level = Math.max(0, swim.level + swim.velocity * dt);
  swim.burst *= Math.exp(-dt / 0.85);
  // Coming to rest the beat slows as well as shrinks, like a fish coasting.
  const pace = 0.3 + 0.7 * swim.level;
  swim.beat += (CRUISE_HZ + BURST_HZ * swim.burst) * pace * dt;
  swim.glide += (pace * dt) / GLIDE_SECONDS;
  swim.clock += dt;
}

export const atRest = (swim: Swim): boolean => swim.level < 0.002 && Math.abs(swim.velocity) < 0.02;

export interface Pose {
  body: string;
  fin: string;
  shade: string;
  transform: string;
}

/** The shark's shape and position for a moment of a swim. */
export function pose(swim: Swim): Pose {
  const { length, body, shade, fin } = rig();
  const k = swim.level;
  const lap = TAU * swim.glide;
  // Strokes are never quite identical: a slow breath on the amplitude keeps it from looking looped.
  const amp = TAIL_AMPLITUDE * k * (1 + 0.28 * swim.burst) * (1 + 0.09 * Math.sin(swim.clock * 1.9));
  const curl = CURL * k * Math.sin(lap + 0.7);

  wave(fin.shoulder[6], 0, length, amp, swim.beat, curl);
  const cs = Math.cos(turn);
  const sn = Math.sin(turn);
  const jx = fin.shoulder[0] + fin.shoulder[2] * shift + fin.shoulder[4] * cs - fin.shoulder[5] * sn;
  const jy = fin.shoulder[1] + fin.shoulder[3] * shift + fin.shoulder[4] * sn + fin.shoulder[5] * cs;
  // The fin strokes a beat behind the head's yaw and trims slowly with the glide.
  const stroke = FIN_SWEEP * Math.sin(TAU * (swim.beat - 0.22)) + FIN_STEER * Math.sin(lap - 0.9);
  const sweep = turn + (Math.PI / 180) * k * (FIN_TUCK + FIN_BURST * swim.burst + stroke);
  const fc = Math.cos(sweep);
  const fs = Math.sin(sweep);
  for (let i = 0; i < fin.rel.length; i += 2) {
    fin.out[i] = jx + fin.rel[i] * fc - fin.rel[i + 1] * fs;
    fin.out[i + 1] = jy + fin.rel[i] * fs + fin.rel[i + 1] * fc;
  }

  const x = k * (SURGE[0] + EIGHT[0] * Math.sin(lap));
  const y = k * (SURGE[1] + EIGHT[1] * Math.sin(2 * lap));
  // Nose up while rising, down while dipping.
  const pitch = Math.round(k * PITCH * Math.cos(2 * lap) * 100) / 100;
  return {
    body: bend(body, length, amp, swim.beat, curl),
    shade: bend(shade, length, amp, swim.beat, curl),
    fin: writeOutline(fin.out, fin.subpaths),
    transform: `translate(${tenth(x)} ${tenth(y)}) rotate(${pitch} ${PITCH_CENTRE[0]} ${PITCH_CENTRE[1]})`,
  };
}

// ── Wiring: hover / keyboard focus / tap on any `.brand` ────────────────────────────────────────

interface Swimmer {
  brand: HTMLElement;
  group: SVGGElement;
  body: SVGPathElement;
  fin: SVGPathElement;
  shade: SVGPathElement;
  swim: Swim;
  hover: boolean;
  focus: boolean;
  /** Timestamp a tap-started swim runs until. */
  until: number;
}

const swimmers = new WeakMap<HTMLElement, Swimmer>();
const live = new Set<Swimmer>();
let frame = 0;
let before = 0;

function swimmerFor(brand: HTMLElement): Swimmer | undefined {
  const known = swimmers.get(brand);
  if (known) return known;
  const group = brand.querySelector<SVGGElement>('.shark-swim');
  const body = group?.querySelector<SVGPathElement>('.shark-body');
  const fin = group?.querySelector<SVGPathElement>('.shark-fin');
  const shade = group?.querySelector<SVGPathElement>('.shark-shade');
  if (!group || !body || !fin || !shade) return undefined;
  const made: Swimmer = { brand, group, body, fin, shade, swim: newSwim(), hover: false, focus: false, until: 0 };
  swimmers.set(brand, made);
  return made;
}

/** Back to the artwork exactly as drawn. */
function settle(s: Swimmer): void {
  s.body.setAttribute('d', BODY);
  s.fin.setAttribute('d', FIN);
  s.shade.setAttribute('d', SHADE);
  s.group.removeAttribute('transform');
  s.brand.classList.remove('is-live', 'is-swimming');
  s.swim = newSwim();
  live.delete(s);
}

function tick(now: number): void {
  const dt = Math.min(0.05, (now - before) / 1000);
  before = now;
  for (const s of live) {
    const want = s.hover || s.focus || now < s.until ? 1 : 0;
    advance(s.swim, dt, want);
    s.brand.classList.toggle('is-swimming', want === 1);
    if (!s.brand.isConnected || (!want && atRest(s.swim))) {
      settle(s);
      continue;
    }
    const p = pose(s.swim);
    s.body.setAttribute('d', p.body);
    s.fin.setAttribute('d', p.fin);
    s.shade.setAttribute('d', p.shade);
    s.group.setAttribute('transform', p.transform);
  }
  frame = live.size ? requestAnimationFrame(tick) : 0;
}

function wake(s: Swimmer): void {
  if (!live.has(s)) {
    // A fresh start kicks off with a burst; rejoining a swim that is still settling just carries on.
    s.swim.burst = 1;
    live.add(s);
    s.brand.classList.add('is-live');
  }
  if (!frame) {
    before = performance.now();
    frame = requestAnimationFrame(tick);
  }
}

const brandOf = (target: EventTarget | null): HTMLElement | null =>
  target instanceof Element ? target.closest<HTMLElement>('.brand') : null;
const inside = (brand: HTMLElement, other: EventTarget | null): boolean => other instanceof Node && brand.contains(other);

if (typeof document !== 'undefined') {
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const swimmerAt = (event: Event): Swimmer | undefined => {
    const brand = calm.matches ? null : brandOf(event.target);
    return brand ? swimmerFor(brand) : undefined;
  };

  document.addEventListener('pointerover', (event) => {
    const s = swimmerAt(event);
    if (!s || inside(s.brand, event.relatedTarget)) return;
    if (event.pointerType === 'touch') s.until = performance.now() + TOUCH_SWIM_MS;
    else s.hover = true;
    wake(s);
  });
  document.addEventListener('pointerout', (event) => {
    const brand = brandOf(event.target);
    const s = brand && swimmers.get(brand);
    if (s && !inside(s.brand, event.relatedTarget)) s.hover = false;
  });
  document.addEventListener('focusin', (event) => {
    const s = swimmerAt(event);
    if (!s || !s.brand.matches(':focus-visible')) return;
    s.focus = true;
    wake(s);
  });
  document.addEventListener('focusout', (event) => {
    const brand = brandOf(event.target);
    const s = brand && swimmers.get(brand);
    if (s) s.focus = false;
  });
  // If the visitor switches motion off mid-swim, come straight back to rest.
  calm.addEventListener('change', () => {
    if (calm.matches) for (const s of [...live]) settle(s);
  });
}
