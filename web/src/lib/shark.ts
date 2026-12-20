/**
 * Bopfin's leaping shark, drawn on a 512-unit grid. The head stays rigid and the
 * tail swings in depth. Only SVG path data and transforms change during a stroke.
 */

// The stationary contour runs from the dorsal fin around the snout to the jaw.
const HEAD =
  'C156.1 77.2 144.2 53.7 127.1 36.7C122.7 32.3 117.5 28.9 113.1 24.6C112.9 24.4 113 23.9 112.8 23.7C140.6 11.7 178.9 20.3 205.6 32.2C218.3 37.9 229.9 45.3 241.6 52.6C253.6 49.9 265.5 45.8 277.6 43.3C315.8 35.3 355.6 32.4 394.6 35.7C408.1 36.8 421.3 38.4 434.4 41.8C439.2 43 445.8 44 449.4 48C452.7 51.9 451 58.1 449.4 62.3C445.1 73.4 438.7 83.7 431.4 93.1C406.9 124.7 372.4 147.5 336.6 164.4C329.7 167.7 322.5 171.3 315.3 173.1C315.3 172.8 314.9 172.6 314.9 172.3C315.1 169.1 317.1 160.7 317.8 157.3C321.9 155.1 326.2 153.6 330.5 151.8C337.2 149.1 343.9 145.9 350.4 142.7C380 128.4 411.7 106.5 430.5 79.2C432.8 75.8 435.9 72.2 437.6 68.4C437.7 68.1 437.3 67.8 437.4 67.5C412.2 86.7 385 101.2 355.4 112.7';

const BELLY =
  'C348.2 115.5 340.7 117.7 333.5 120.3C328.2 122.2 322.9 124.2 317.6 125.9C257.5 144 201 153.1 153.7 199';

const STRIPE =
  'M262.6 194.1C256.6 194.9 250.3 195.4 244.3 196.5C239.5 197.4 234.8 199.4 230.1 200.9C196.9 211.4 163.3 228.1 141.5 256.2C134.7 265.1 129.3 275.2 125.2 285.6C123.8 289.1 123.2 293.1 121.8 296.5C121.7 296.7 121.2 296.6 121.1 296.8C121.1 296.6 120.5 296.5 120.5 296.3C120.4 293.7 121.3 290.9 121.7 288.4C123.1 280 125.3 272.2 128.7 264.3C147 222.2 190.6 197 232.5 183.3C240.4 180.7 248.5 178.6 256.5 176.2C258.6 182.2 260.6 188.2 262.6 194.1Z';

/** Pectoral fin. Everything above the armpit sits inside the body, so sweeping it never opens a gap. */
export const FIN =
  'M312.2 104.9C311.5 115.6 311.1 126.2 310.2 136.9C310 140.2 310.2 143.6 309.9 146.8C306.2 181 296.5 216.2 271.4 241.1C264.4 248.1 255.9 255 247 258.4C247.6 253.6 249 249 249.8 244.3C250.2 241.9 250.1 239.3 250.4 236.9C253.4 210.1 248 195.4 237 171.6C237.1 170.9 236.9 170 237.1 169.2C239.2 159.5 248.8 150.7 255.9 144.6C261.4 139.9 266.6 134.7 272 129.7C277.4 121.7 297.1 96.2 308.7 101.6C310.4 102.4 311 103.6 312.2 104.9Z';

const tenth = (v: number): number => Math.round(v * 10) / 10;
const point = (x: number, y: number): string => `${tenth(x)} ${tenth(y)}`;

/** Draw the outline and its shadow from the same belly and tail base. */
function silhouette(swing: number, width: number, trail: number) {
  // The peduncle travels sideways. Moving only the rear handle and endpoint of
  // one convex cubic straightens the back without introducing an inflection.
  const stock = (x: number, y: number, weight = 1) => point(x - 38 * swing * weight, y + 7 * swing * weight);
  const back = `C${stock(45, 290, 0.16)} 50 176 147 101.2`;
  const belly = `${BELLY}C110 242 ${stock(96, 304, 0.18)} ${stock(125, 362)}`;

  // Project the crescent about its leading edge. Both lobes keep their height
  // as the fin turns edge-on, with the greatest delay at the swept tips.
  const tail = (x: number, y: number, lag: number) => stock(105 + (x - 105) * width + trail * lag, y);
  const tip = tail(11, 264, 1);
  const upper = `M${tip}C${tail(59, 299, 0.62)} ${tail(63, 368, 0.25)} ${stock(105, 388)}`;
  const lower =
    `C${stock(136 - 11 * swing, 384)} ${stock(123, 400)} ${stock(132, 404)}` +
    `C${tail(116, 444, 0.25)} ${tail(82, 482, 0.7)} ${tail(44, 490, 1)}` +
    `C${tail(69, 452, 0.67)} ${tail(92, 415, 0.2)} ${tail(66, 381, 0.15)}` +
    `C${tail(45, 350, 0.3)} ${tail(17, 301, 0.75)} ${tip}Z`;

  const body = upper + back + HEAD + belly + lower + STRIPE;
  const shade =
    `M355.4 112.7${belly}C${stock(135 - 10 * swing, 382)} ${stock(119, 395)} ${stock(105, 403)}` +
    `C${stock(115, 380)} ${stock(101, 353, 0.55)} ${stock(94.2, 321.4, 0.33)}` +
    `C${stock(82.7, 279.5, 0.05)} 90.8 235.2 113.5 198.5` +
    'C136.7 160.9 173.2 133.1 212 113C220.7 108.5 229.6 104 238.9 100.6C253.3 95.1 268.7 91.9 283.6 87.8C301 83 318.1 77.4 335 71.2C340.6 85.5 346.1 99.8 355.4 112.7Z';
  return { body, shade };
}

export const { body: BODY, shade: SHADE } = silhouette(0, 1, 0);

/** Shoulder joint the pectoral fin turns about. */
const SHOULDER: readonly [number, number] = [284, 127];

/** Current streaks, drawn in the direction of the wake. */
export const STREAKS: readonly (readonly [string, string])[] = [
  ['a', 'M96 70C44 123 7 189 -18 265'],
  ['b', 'M426 180C367 254 291 310 170 341'],
  ['c', 'M341 328C255 400 147 444 17 447'],
  ['d', 'M276 406C194 470 91 505 -24 507'],
];

/** Bubbles: [class suffix, cx, cy, r]. The animation in CSS carries them down and left. */
export const BUBBLES: readonly (readonly [string, number, number, number])[] = [
  ['a', 303, 307, 10],
  ['b', 94, 136, 8],
  ['c', 408, 212, 7],
  ['d', 176, 400, 9],
  ['e', 73, 252, 7],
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
const DEG = Math.PI / 180;
const CRUISE_HZ = 1.02;
const BURST_HZ = 0.26;
const GLIDE_SECONDS = 3.2;
const EASE_IN = 15;
const EASE_OUT = 6;
const TOUCH_SWIM_MS = 2200;

/** Rotate the pectoral fin's coordinate pairs about its buried shoulder. */
function sweepFin(angle: number): string {
  const [sx, sy] = SHOULDER;
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  return FIN.replace(/([\d.]+) ([\d.]+)/g, (_, x, y) => {
    const dx = Number(x) - sx;
    const dy = Number(y) - sy;
    return point(sx + dx * cos - dy * sin, sy + dx * sin + dy * cos);
  });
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
  const k = Math.min(1, swim.level);
  if (k <= 0) return { body: BODY, shade: SHADE, fin: FIN, transform: '' };

  const phase = TAU * swim.beat;
  const swing = 0.5 * k * (1 - Math.cos(phase));
  // The fin turns slightly ahead of the stroke. The flexible tips catch up
  // after the peduncle changes direction.
  const width = 1 - 0.11 * k * (1 - Math.cos(phase + 0.4));
  const trail = 9 * k * Math.sin(phase - 0.25);
  const sweep = k * DEG * (4.5 - 4 * Math.cos(phase + 0.5));

  // Each half-stroke adds a small forward push to the slower glide.
  const lap = TAU * swim.glide;
  const x = k * (22 + 2 * Math.cos(2 * phase + 0.65) + 3 * Math.sin(lap));
  const y = k * (-6 + 2 * Math.sin(lap));
  const pitch = k * (-0.6 + 0.6 * Math.sin(phase - 0.25));
  return {
    ...silhouette(swing, width, trail),
    fin: sweepFin(sweep),
    transform: `translate(${point(x, y)}) rotate(${pitch.toFixed(2)} ${SHOULDER.join(' ')})`,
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
  target instanceof Element
    ? target.closest<HTMLElement>('.brand') ?? (target.matches('a') ? target.querySelector<HTMLElement>('.brand') : null)
    : null;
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
    if (!s || !(event.target instanceof Element && event.target.matches(':focus-visible'))) return;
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
