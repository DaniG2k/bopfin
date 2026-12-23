import { esc } from './lib/dom';
import { icons } from './icons';

export function breeze(): string {
  return `<svg class="breeze" viewBox="0 0 1500 430" preserveAspectRatio="none" aria-hidden="true">
    <defs><linearGradient id="wind"><stop stop-color="#ffa1af"/><stop offset=".34" stop-color="#ba92fb"/><stop offset=".65" stop-color="#9884ff"/><stop offset="1" stop-color="#56ceb4"/></linearGradient></defs>
    <g stroke="url(#wind)" fill="none">${Array.from(
      { length: 11 },
      (_, i) =>
        `<path d="M-30 ${94 + i * 13} C270 ${84 - i * 11} 248 ${379 + i * 3} 520 362 S892 300 993 341 S1343 ${-24 + i * 18} 1530 ${157 - i * 11}"/>`,
    ).join('')}</g>
  </svg>`;
}

export function commandLine(command: string): string {
  return `<div class="cmd">
    ${icons.terminal}
    <code tabindex="0">${esc(command)}</code>
    <button data-action="copy" aria-label="Copy command" title="Copy command">
      ${icons.copy}<span role="status"></span>
    </button>
  </div>`;
}

export function options(label: string, action: string, choices: string[], active: number): string {
  return `<div role="group" class="switch ${action}" data-glide-key="${action}" aria-label="${label}">
    <span class="glide-pill" aria-hidden="true"></span>
    ${choices.map((choice, i) => `<button data-action="${action}" data-index="${i}" aria-pressed="${active === i}">${choice}</button>`).join('')}
  </div>`;
}

export type PillTone = 'neutral' | 'lossless' | 'hires' | 'lossy';

/** The app's small mono tag for resolutions, codecs and audio formats. */
export function pill(label: string, tone: PillTone = 'neutral'): string {
  return `<span class="pill ${tone}">${label}</span>`;
}

export function meter(value: number, label: string): string {
  return `<progress max="100" value="${value}" aria-label="${esc(label)}"></progress>`;
}

interface PillRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const lastSwitchRects = new Map<string, PillRect>();

function measureActive(container: HTMLElement, activeSel: string): PillRect | null {
  const active = container.querySelector<HTMLElement>(activeSel);
  if (!active) return null;
  return {
    left: active.offsetLeft,
    top: active.offsetTop,
    width: active.offsetWidth,
    height: active.offsetHeight,
  };
}

export function syncGlide(
  container: HTMLElement,
  activeSel: string,
  prev: PillRect | null,
  animate: boolean,
): PillRect | null {
  const pill = container.querySelector<HTMLElement>(':scope > .glide-pill');
  const next = measureActive(container, activeSel);
  if (!pill || !next) return next;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const to: Keyframe = {
    transform: `translate(${next.left}px, ${next.top}px)`,
    width: `${next.width}px`,
    height: `${next.height}px`,
    opacity: 1,
  };
  const from: Keyframe =
    prev && animate && !reduced
      ? {
          transform: `translate(${prev.left}px, ${prev.top}px)`,
          width: `${prev.width}px`,
          height: `${prev.height}px`,
          opacity: 1,
        }
      : to;
  pill.getAnimations().forEach((a) => a.cancel());
  pill.animate([from, to], {
    duration: prev && animate && !reduced ? 300 : 0,
    easing: 'cubic-bezier(0.32, 1.24, 0.45, 1)',
    fill: 'forwards',
  });
  return next;
}

export function syncAllSwitches(root: ParentNode = document, animate = false): void {
  root.querySelectorAll<HTMLElement>('.switch[data-glide-key]').forEach((sw) => {
    const key = sw.dataset.glideKey!;
    const prev = lastSwitchRects.get(key) ?? null;
    const next = syncGlide(sw, 'button[aria-pressed="true"]', prev, animate);
    if (next) lastSwitchRects.set(key, next);
  });
}

// Replace a demo without losing the keyboard user's place or gliding pill state.
export function update(selector: string, html: string): void {
  const container = document.querySelector<HTMLElement>(selector)!;
  container.querySelectorAll<HTMLElement>('.switch[data-glide-key]').forEach((sw) => {
    const rect = measureActive(sw, 'button[aria-pressed="true"]');
    if (rect) lastSwitchRects.set(sw.dataset.glideKey!, rect);
  });
  const focused = document.activeElement;
  const action = focused instanceof HTMLElement && container.contains(focused) && focused.dataset.action;
  container.innerHTML = html;
  syncAllSwitches(container, true);
  if (action) {
    const index = focused.dataset.index;
    container
      .querySelector<HTMLElement>(`[data-action="${action}"]${index ? `[data-index="${index}"]` : ''}`)
      ?.focus({ preventScroll: true });
  }
}
