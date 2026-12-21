/**
 * Bopfin's shark on a 512-unit grid: a great white climbing up and to the right, seen from above
 * its right flank. A small 3D model (spine, ribs, fin outlines) is projected flat for every frame,
 * so the swim is the real stroke seen from this angle, and the resting mark is that same model
 * with no wave in it.
 */

const TAU = Math.PI * 2;
const DEG = Math.PI / 180;

type Flat = readonly [number, number];
/** A point of the model in body lengths: [s from the snout towards the tail, dorsal, right]. */
type Solid = readonly [number, number, number];

// ── The view ────────────────────────────────────────────────────────────────────────────────────

/** Climb of the swim axis across the page, and how far the back is rolled away from the eye. */
const HEADING = 30.6 * DEG;
const ROLL = 48 * DEG;
/** Grid units per body length, and where the shoulder (the still point of the spine) sits. */
const SCALE = 505;
const SHOULDER: Flat = [331, 206];

const COS_H = Math.cos(HEADING);
const SIN_H = Math.sin(HEADING);
const COS_R = Math.cos(ROLL);
const SIN_R = Math.sin(ROLL);

/** Flatten a point given as distance ahead of the shoulder, dorsal and right offsets. */
function flatten(ahead: number, dorsal: number, right: number): Flat {
  const across = dorsal * SIN_R - right * COS_R;
  return [
    SHOULDER[0] + SCALE * (ahead * COS_H - across * SIN_H),
    SHOULDER[1] - SCALE * (ahead * SIN_H + across * COS_H),
  ];
}

// ── Anatomy (Carcharodon carcharias) ────────────────────────────────────────────────────────────

/** Body cross-sections: [s, back, belly, half-width]. The tail cone closes at BODY_END. */
const RIBS: readonly (readonly [number, number, number, number])[] = [
  [0.035, 0.0142, 0.0113, 0.0162],
  [0.07, 0.0269, 0.0219, 0.0312],
  [0.115, 0.043, 0.0389, 0.0466],
  [0.17, 0.0607, 0.0587, 0.0604],
  [0.235, 0.0782, 0.077, 0.0709],
  [0.305, 0.0897, 0.0879, 0.0752],
  [0.38, 0.0932, 0.0901, 0.0741],
  [0.455, 0.0892, 0.0842, 0.0676],
  [0.53, 0.0795, 0.0715, 0.0577],
  [0.605, 0.0652, 0.0556, 0.046],
  [0.675, 0.0504, 0.0408, 0.0356],
  [0.74, 0.0369, 0.0291, 0.0279],
  [0.795, 0.0265, 0.0209, 0.0245],
  [0.84, 0.0196, 0.0155, 0.0231],
  [0.875, 0.0127, 0.0099, 0.0141],
];
const BODY_END = 0.905;
/** Superellipse exponents: a round back over a flattened belly. */
const ROUND_BACK = 2;
const FLAT_BELLY = 2.5;

/**
 * Fin outlines as two cubic Béziers, root → tip along the leading edge and back along the
 * trailing edge. `root` buries the base in the body; `hinge` is where a rigid fin rides the spine.
 * The dorsal fin and the tail are drawn larger than life so they still read at navbar size.
 */
interface Fin {
  edge: readonly Solid[];
  root: Solid;
  hinge?: number;
}
const DORSAL: Fin = {
  edge: [[0.3394, 0.0915, 0], [0.3759, 0.1667, 0], [0.4258, 0.2419, 0], [0.4744, 0.2659, 0], [0.4758, 0.1979, 0], [0.4841, 0.129, 0], [0.5136, 0.0979, 0]],
  root: [0, -0.024, 0],
  hinge: 0.4265,
};
const PECTORAL: Fin = {
  edge: [[0.246, -0.0545, 0.0602], [0.265, -0.088, 0.1216], [0.31, -0.1226, 0.1848], [0.373, -0.1465, 0.2287], [0.346, -0.113, 0.1672], [0.34, -0.0785, 0.104], [0.354, -0.0545, 0.0602]],
  root: [0, 0.0144, -0.0263],
  hinge: 0.2875,
};
/** The heterocercal tail: a tall upper lobe carrying the spine, a shorter lower lobe. */
const TAIL_UPPER: Fin = {
  edge: [[0.8157, 0.014, 0], [0.862, 0.0678, 0], [0.9158, 0.139, 0], [1.022, 0.189, 0], [0.9745, 0.114, 0], [0.9245, 0.049, 0], [0.912, 0.004, 0]],
  root: [0, -0.014, 0],
};
const TAIL_LOWER: Fin = {
  edge: [[0.822, -0.0135, 0], [0.8545, -0.0535, 0], [0.8882, -0.111, 0], [0.9557, -0.1535, 0], [0.9345, -0.096, 0], [0.9145, -0.0435, 0], [0.912, 0.004, 0]],
  root: [0, 0.014, 0],
};
/** The lower lobe's shadow stops at the body, so it cannot spill onto the upper lobe. */
const TAIL_SHADOW: Fin = { ...TAIL_LOWER, root: [0, 0, 0] };
/** The pectoral fin turns about its shoulder joint, around the normal of its own blade. */
const FIN_JOINT: Solid = [0.286, -0.0545, 0.0602];
const FIN_NORMAL: Solid = [0, 0.8776, 0.4794];

// ── Kinematics: a lateral wave travelling tailward down a stiff body ────────────────────────────

const WAVELENGTH = 1.05;
const HEAD_YAW = 0.011;
const TRUNK_SWAY = 0.0022;
/** 0.095 body lengths in life, drawn 1.3× so the wag still reads at navbar size. */
const TAIL_SWEEP = 0.095 * 1.3;
const TAIL_FROM = 0.46;
const TAIL_POWER = 2.2;
/** The tail fin hinges at the end of the peduncle as a stiff blade whose lobe tips trail behind. */
const BLADE_BASE = 0.86;
const BLADE_FLEX = 0.22;
const TIP_LAG = 0.035;
/** The point of the spine that stays on the swim axis, and how finely the spine is measured. */
const STILL = 0.38;
const STEPS = 24;

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const ease = (lo: number, hi: number, v: number): number => {
  const t = clamp((v - lo) / (hi - lo), 0, 1);
  return t * t * (3 - 2 * t);
};

/** Sideways offset of the spine at s, towards the shark's right. `beat` is in cycles. */
function wave(s: number, beat: number, gain: number): number {
  const reach = TRUNK_SWAY + HEAD_YAW * (1 - ease(0, 0.26, s)) + TAIL_SWEEP * clamp((s - TAIL_FROM) / (1 - TAIL_FROM), 0, 1) ** TAIL_POWER;
  return gain * reach * Math.sin(TAU * (s / WAVELENGTH - beat));
}
const lean = (s: number, beat: number, gain: number): number =>
  clamp((wave(s + 1e-3, beat, gain) - wave(s - 1e-3, beat, gain)) / 2e-3, -0.9, 0.9);
/** Past the peduncle the spine stops bending: points take the frame of a station on the blade. */
const bladeStation = (s: number): number => (s > BLADE_BASE ? BLADE_BASE + (s - BLADE_BASE) * BLADE_FLEX : s);
/** How far a point of the tail trails the hinge (0–1), growing with its distance from the spine. */
const trailing = (dorsal: number): number => clamp(Math.abs(dorsal) / 0.15, 0, 1) ** 1.4;

/** One moment of the stroke: places model points on the page for that instant. */
interface Stroke {
  /** Flatten a model point. A rigid fin passes its `hinge`; `trail` (0–1) lets the tail tips lag. */
  place(point: Solid, hinge?: number, trail?: number): Flat;
  /** The two points of a rib that land on the outline: [back edge, belly edge]. */
  rim(rib: (typeof RIBS)[number]): [Flat, Flat];
}

function strokeAt(beat: number, gain: number): Stroke {
  // Distance ahead of the shoulder at evenly spaced stations: the spine keeps its length as it bends.
  const run = Array.from({ length: STEPS + 1 }, (_, i) => Math.sqrt(1 - lean(i / STEPS, beat, gain) ** 2));
  let total = 0;
  const along = run.map((r, i) => (i ? (total += (r + run[i - 1]) / (2 * STEPS)) : 0));
  const ahead = (s: number): number => {
    const at = clamp(s, 0, 1) * STEPS;
    const i = Math.min(STEPS - 1, Math.floor(at));
    return along[i] + (along[i + 1] - along[i]) * (at - i);
  };
  const origin = ahead(STILL);

  /** Lateral position of the spine, or of the tail blade beyond it, at s. */
  const sweep = (s: number, when: number): number => {
    const on = bladeStation(s);
    return wave(on, when, gain) + lean(on, when, gain) * (s - on);
  };

  const place: Stroke['place'] = ([s, dorsal, right], hinge, trail = 0) => {
    const on = hinge ?? bladeStation(s);
    const slope = lean(on, beat, gain);
    const cos = Math.sqrt(1 - slope * slope);
    const back = s - on;
    const side = right + (trail ? sweep(s, beat - TIP_LAG * trail) - sweep(s, beat) : 0);
    return flatten(origin - ahead(on) - cos * back + slope * side, dorsal, wave(on, beat, gain) + slope * back + cos * side);
  };

  const rim: Stroke['rim'] = ([s, back, belly, half]) => {
    const slope = lean(s, beat, gain);
    const cos = Math.sqrt(1 - slope * slope);
    // Across the drawn axis a rib shows `up` of its height and `out` of its half-width.
    const tilt = Math.hypot(cos, slope * COS_R);
    const [up, out] = [(cos / tilt) * SIN_R, COS_R / tilt];
    // The outermost point of a superellipse half; the back edge lies on the far (left) flank.
    const edge = (side: 1 | -1): Flat => {
      const [height, power] = side > 0 ? [back, ROUND_BACK] : [belly, FLAT_BELLY];
      const [a, b] = [up * height, out * half];
      const q = power / (power - 1);
      const norm = (a ** q + b ** q) ** (1 / power);
      return place([s, (side * height * a ** (q - 1)) / norm, (-side * half * b ** (q - 1)) / norm]);
    };
    return [edge(1), edge(-1)];
  };

  return { place, rim };
}

// ── Drawing ─────────────────────────────────────────────────────────────────────────────────────

const mix = (a: Flat, b: Flat, t: number): Flat => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];

/**
 * A smooth open curve through `pts` (Catmull–Rom over chord length) as a chain of cubic Béziers:
 * [point, handle, handle, point, …].
 */
function through(pts: readonly Flat[]): Flat[] {
  const last = pts.length - 1;
  const at = (i: number): Flat => pts[clamp(i, 0, last)];
  const gap = (i: number): number => Math.hypot(at(i + 1)[0] - at(i)[0], at(i + 1)[1] - at(i)[1]) || 1e-6;
  const slope = (i: number): Flat => {
    const span = (i > 0 ? gap(i - 1) : 0) + (i < last ? gap(i) : 0);
    return [(at(i + 1)[0] - at(i - 1)[0]) / span, (at(i + 1)[1] - at(i - 1)[1]) / span];
  };
  const chain: Flat[] = [pts[0]];
  for (let i = 0; i < last; i++) {
    const [a, b, ma, mb, third] = [at(i), at(i + 1), slope(i), slope(i + 1), gap(i) / 3];
    chain.push([a[0] + ma[0] * third, a[1] + ma[1] * third], [b[0] - mb[0] * third, b[1] - mb[1] * third], b);
  }
  return chain;
}

/** A straight side of a chain, written as a cubic. */
const straight = (a: Flat, b: Flat): Flat[] => [mix(a, b, 1 / 3), mix(a, b, 2 / 3), b];

/** Twice the signed area enclosed by a chain's points. */
function turn(chain: readonly Flat[]): number {
  let sum = 0;
  for (let i = 0; i + 3 < chain.length; i += 3) sum += chain[i][0] * chain[i + 3][1] - chain[i + 3][0] * chain[i][1];
  return sum;
}

const tenth = (v: number): number => Math.round(v * 10) / 10;
/**
 * Path data for closed chains. All are wound the same way, so overlapping parts fill as one
 * shape under the default non-zero rule, whichever way a fin happens to face.
 */
const path = (...chains: Flat[][]): string =>
  chains
    .map((chain) => {
      const [first, ...rest] = (turn(chain) < 0 ? [...chain].reverse() : chain).map(([x, y]) => `${tenth(x)} ${tenth(y)}`);
      return `M${first}C${rest.join(' ')}Z`;
    })
    .join('');

/** A fin's outline, closed through its root. */
function blade(stroke: Stroke, fin: Fin, shape: (p: Solid) => Solid = (p) => p): Flat[] {
  const put = (p: Solid): Flat => stroke.place(shape(p), fin.hinge, fin.hinge === undefined ? trailing(p[1]) : 0);
  const sunk = (p: Solid): Flat => put([p[0] + fin.root[0], p[1] + fin.root[1], p[2] + fin.root[2]]);
  const edge = fin.edge.map(put);
  const [front, rear] = [sunk(fin.edge[0]), sunk(fin.edge[6])];
  return [front, ...straight(front, edge[0]), ...edge.slice(1), ...straight(edge[6], rear), ...straight(rear, front)];
}

/** Turn a point of the pectoral fin about its joint by `angle`. */
function swept(angle: number): (p: Solid) => Solid {
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
  const [, ny, nz] = FIN_NORMAL;
  return ([s, y, z]) => {
    const [ds, dy, dz] = [s - FIN_JOINT[0], y - FIN_JOINT[1], z - FIN_JOINT[2]];
    const along = (dy * ny + dz * nz) * (1 - cos);
    return [
      FIN_JOINT[0] + ds * cos + (ny * dz - nz * dy) * sin,
      FIN_JOINT[1] + dy * cos + nz * ds * sin + ny * along,
      FIN_JOINT[2] + dz * cos - ny * ds * sin + nz * along,
    ];
  };
}

/** How much of the body's width the shaded underside covers at s. */
const shadow = (s: number): number => 0.36 * ease(0.02, 0.2, s) * (1 - 0.35 * ease(0.5, 0.88, s));

/** Draw the mark for a tail beat `beat` (cycles), wave strength `gain` and pectoral sweep `sweep`. */
function draw(beat: number, gain: number, sweep: number): Omit<Pose, 'transform'> {
  const stroke = strokeAt(beat, gain);
  const rims = RIBS.map(stroke.rim);
  const backs = rims.map(([back]) => back);
  const bellies = rims.map(([, belly]) => belly);
  const snout = stroke.place([0, 0, 0]);
  const stern = stroke.place([BODY_END, 0.004, 0]);

  // The back and the belly are separate curves, so they meet in a point at the snout.
  const back = through([snout, ...backs, stern]);
  const belly = through([stern, ...[...bellies].reverse(), snout]);
  const pectoral = blade(stroke, PECTORAL, swept(sweep));

  // The underside in shadow: the belly edge itself, closed by a line inside the body.
  const inner = RIBS.map(([s], i) => mix(bellies[i], backs[i], shadow(s)));
  const band = [...belly, ...through([snout, ...inner, stern]).slice(1)];

  return {
    body: path([...back, ...belly.slice(1)], blade(stroke, DORSAL), blade(stroke, TAIL_UPPER), blade(stroke, TAIL_LOWER)),
    fin: path(pectoral),
    shade: path(band, pectoral, blade(stroke, TAIL_SHADOW)),
  };
}

export const { body: BODY, fin: FIN, shade: SHADE } = draw(0, 0, 0);

/** Current streaks, drawn nose to tail along the swim axis so the wake streams down and left. */
export const STREAKS: readonly (readonly [string, string])[] = [
  ['a', 'M419 37C377 59 334 84 288 114'],
  ['b', 'M216 151C171 176 125 203 77 233'],
  ['c', 'M513 216C491 228 468 242 443 257'],
  ['d', 'M362 299C309 329 254 362 197 397'],
];

/** Bubbles: [class suffix, cx, cy, r]. The animation in CSS carries them down and left. */
export const BUBBLES: readonly (readonly [string, number, number, number])[] = [
  ['a', 150, 372, 10],
  ['b', 188, 262, 8],
  ['c', 300, 322, 7],
  ['d', 128, 286, 9],
  ['e', 232, 368, 7],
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

const CRUISE_HZ = 1.02;
const BURST_HZ = 0.26;
const GLIDE_SECONDS = 3.2;
const EASE_IN = 15;
const EASE_OUT = 6;
const TOUCH_SWIM_MS = 2200;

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
  // The pectoral tucks back a touch at speed and counters each stroke.
  const sweep = k * DEG * (2.2 + 2.4 * Math.sin(phase + 0.9));

  // Each half-stroke adds a small push along the swim axis to the slower glide.
  const lap = TAU * swim.glide;
  const surge = k * (9 + 2 * Math.cos(2 * phase + 0.65) + 2.5 * Math.sin(lap));
  const heave = k * 2 * Math.sin(lap + 1.1);
  const pitch = k * 0.5 * Math.sin(phase - 0.25);
  const x = surge * COS_H - heave * SIN_H;
  const y = -surge * SIN_H - heave * COS_H;
  return {
    ...draw(swim.beat, k, sweep),
    transform: `translate(${tenth(x)} ${tenth(y)}) rotate(${pitch.toFixed(2)} ${SHOULDER.join(' ')})`,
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
