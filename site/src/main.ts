import './style.css';
import { syncAllSwitches, syncGlide } from './components';
import { BENCHMARKS } from './data';
import { icons } from './icons';
import { qs, qsa, type Actions } from './lib/dom';
import { navigation, footer, home, compare, pages, themes, type Page } from './sections';
import { cinemaActions } from './views/cinema';
import { switchOS } from './views/install';
import { musicActions, namePlaylist } from './views/music';
import { renderStage, switchStage } from './views/stage';
import { switchHardware } from './views/transcode';

const system = matchMedia('(prefers-color-scheme: dark)');
let theme = 'light';
try {
  const saved = localStorage.getItem('bopfin-theme');
  theme = themes.find((t) => t === saved) ?? 'light';
} catch {
  /* Storage is optional. */
}

function applyTheme(): void {
  const dark = theme === 'dark' || (theme === 'system' && system.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', dark ? '#191922' : '#faf9f6');
  qs('.theme')?.setAttribute('data-active', theme);
  qsa('[data-action="theme"]').forEach((el) =>
    el.setAttribute('aria-pressed', String(el.dataset.theme === theme)),
  );
}

async function copy(el: HTMLElement): Promise<void> {
  const code = qs('code', el.parentElement!)!;
  let ok = false;
  try {
    await navigator.clipboard.writeText(code.textContent ?? '');
    ok = true;
  } catch {
    const selection = window.getSelection();
    selection?.selectAllChildren(code);
    try {
      ok = document.execCommand('copy');
    } catch {
      /* Keep command selected. */
    }
    if (ok) selection?.removeAllRanges();
  }
  el.querySelector('svg')!.outerHTML = ok ? icons.check : icons.copy;
  el.classList.toggle('copied', ok);
  qs('span', el)!.textContent = ok ? 'Copied!' : 'Copy selection';
  window.setTimeout(() => {
    el.classList.remove('copied');
    el.querySelector('svg')!.outerHTML = icons.copy;
    qs('span', el)!.textContent = '';
  }, 1800);
}

let raceObserver: IntersectionObserver | null = null;
const raceRafIds = new Set<number>();
const raceTimeoutIds = new Set<number>();

function scheduleRaceFrame(cb: FrameRequestCallback): number {
  let id = 0;
  id = requestAnimationFrame((now) => {
    raceRafIds.delete(id);
    cb(now);
  });
  raceRafIds.add(id);
  return id;
}

function scheduleRaceTimeout(cb: () => void, ms: number): number {
  let id = 0;
  id = window.setTimeout(() => {
    raceTimeoutIds.delete(id);
    cb();
  }, ms);
  raceTimeoutIds.add(id);
  return id;
}

function clearRaceAnimations(): void {
  raceObserver?.disconnect();
  raceObserver = null;
  raceTimeoutIds.forEach((id) => window.clearTimeout(id));
  raceTimeoutIds.clear();
  raceRafIds.forEach((id) => cancelAnimationFrame(id));
  raceRafIds.clear();
}

function animateCardRace(card: HTMLElement): void {
  const idx = Number(card.dataset.raceCard);
  const stat = BENCHMARKS[idx];
  if (!stat) return;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  card.classList.add('resetting');
  card.classList.remove('racing', 'finished');
  // Snap bars immediately back to 0% with transitions disabled before restarting the race.
  void card.offsetWidth;
  if (reduced) {
    card.classList.remove('resetting');
    card.classList.add('racing', 'finished');
    return;
  }
  scheduleRaceFrame(() => {
    card.classList.remove('resetting');
    void card.offsetWidth;
    scheduleRaceFrame(() => {
      card.classList.add('racing');
    });
  });
  stat.counter.forEach((cfg, laneIdx) => {
    const out = qs(`[data-counter="${idx}-${laneIdx}"]`, card);
    if (!out) return;
    const dur = stat.durationMs[laneIdx];
    const start = performance.now();
    const decimals = cfg.decimals ?? 0;
    const step = (now: number) => {
      const t = Math.min(1, (now - start) / dur);
      const eased = 1 - Math.pow(1 - t, 3);
      const val = cfg.to * eased;
      const formatted = decimals
        ? val.toFixed(decimals)
        : Math.round(val).toLocaleString('en-US');
      out.textContent = `${cfg.prefix ?? ''}${formatted}${cfg.suffix}`;
      if (t < 1) {
        scheduleRaceFrame(step);
      } else {
        out.textContent = stat.values[laneIdx];
        if (laneIdx === 0) card.classList.add('finished');
      }
    };
    scheduleRaceFrame(step);
  });
}

function initRaceCharts(): void {
  clearRaceAnimations();
  const cards = qsa<HTMLElement>('[data-race-card]');
  if (!cards.length) return;
  if (!('IntersectionObserver' in window)) {
    cards.forEach((c) => animateCardRace(c));
    return;
  }
  raceObserver = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        const card = entry.target as HTMLElement;
        raceObserver?.unobserve(card);
        animateCardRace(card);
      });
    },
    { threshold: 0.25 },
  );
  cards.forEach((card) => raceObserver!.observe(card));
}

const actions: Actions = {
  copy,
  stage: switchStage,
  os: switchOS,
  hardware: switchHardware,
  'back-to-top': () => {
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
    window.scrollTo({ top: 0, behavior: reduced ? 'auto' : 'smooth' });
    qs<HTMLElement>('main')?.focus({ preventScroll: true });
  },
  'replay-race': () => {
    clearRaceAnimations();
    qsa<HTMLElement>('[data-race-card]').forEach((card, i) => {
      scheduleRaceTimeout(() => animateCardRace(card), i * 110);
    });
  },
  ...cinemaActions,
  ...musicActions,
  theme: (el) => {
    theme = el.dataset.theme!;
    applyTheme();
    try {
      localStorage.setItem('bopfin-theme', theme);
    } catch {
      /* In-memory only. */
    }
  },
};

const routes: Record<Page, () => string> = {
  '/': home,
  '/showcase': renderStage,
  '/compare': compare,
};

let navPrevRect: { left: number; top: number; width: number; height: number } | null = null;

function syncNavGlide(animate: boolean): void {
  const nav = qs<HTMLElement>('header.nav nav');
  if (!nav) return;
  navPrevRect = syncGlide(nav, 'a[aria-current="page"]', navPrevRect, animate);
}

let headerObserver: IntersectionObserver | null = null;

function initBackToTop(): void {
  headerObserver?.disconnect();
  const header = qs<HTMLElement>('header.nav');
  const btn = qs<HTMLButtonElement>('.back-to-top');
  if (!header || !btn) return;
  const setVisible = (visible: boolean) => {
    btn.classList.toggle('is-visible', visible);
    btn.tabIndex = visible ? 0 : -1;
    btn.setAttribute('aria-hidden', String(!visible));
  };
  if ('IntersectionObserver' in window) {
    headerObserver = new IntersectionObserver(
      (entries) => {
        const entry = entries[0];
        setVisible(!entry.isIntersecting && window.scrollY > 0);
      },
      { threshold: 0 },
    );
    headerObserver.observe(header);
  }
  setVisible(false);
}

function mount(navigate = false): void {
  const path = location.pathname.replace(/\/+$/, '') || '/';
  const page = Object.hasOwn(pages, path) ? (path as Page) : '/';
  document.title = 'Bopfin — ' + (page === '/' ? 'Your movies & music, light as air.' : pages[page]);
  document.querySelector<HTMLLinkElement>('link[rel="canonical"]')!.href = 'https://bopfin.com' + page;
  const app = qs('#app')!;
  const existingMain = qs<HTMLElement>('main', app);
  if (!existingMain) {
    app.innerHTML = `${navigation(page, theme)}<main tabindex="-1">${routes[page]()}</main>${footer}`;
    syncNavGlide(false);
    initBackToTop();
  } else {
    qsa<HTMLAnchorElement>('header.nav nav a', app).forEach((link) => {
      if (link.getAttribute('href') === page) {
        link.setAttribute('aria-current', 'page');
      } else {
        link.removeAttribute('aria-current');
      }
    });
    existingMain.innerHTML = routes[page]();
    syncNavGlide(true);
  }
  syncAllSwitches(app, false);
  if (page === '/compare') {
    initRaceCharts();
  } else {
    clearRaceAnimations();
  }
  if (navigate) {
    if (location.hash) {
      const target = document.getElementById(location.hash.slice(1));
      if (target) {
        target.scrollIntoView({ behavior: 'smooth' });
        return;
      }
    }
    qs('main')!.focus({ preventScroll: true });
    window.scrollTo(0, 0);
  }
}

document.addEventListener('click', (event) => {
  if (!(event.target instanceof Element)) return;
  const el = event.target.closest<HTMLElement>('[data-action]');
  if (el) return actions[el.dataset.action!]?.(el, event);
  const a = event.target.closest('a');
  if (
    !a ||
    event.defaultPrevented ||
    event.button ||
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey ||
    a.target ||
    a.origin !== location.origin ||
    !Object.hasOwn(pages, a.pathname)
  )
    return;
  event.preventDefault();
  if (a.href !== location.href) history.pushState({}, '', a.href);
  mount(true);
});

document.addEventListener('input', (event) => {
  if (event.target instanceof HTMLInputElement && event.target.id === 'playlist-name')
    namePlaylist(event.target.value);
});
window.addEventListener('popstate', () => mount());
window.addEventListener('resize', () => {
  syncNavGlide(false);
  syncAllSwitches(document, false);
});
document.fonts?.ready.then(() => {
  syncNavGlide(false);
  syncAllSwitches(document, false);
});
system.addEventListener('change', applyTheme);
applyTheme();
mount();
