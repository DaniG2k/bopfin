import './style.css';
import { sharkMark } from './shark';
import { icons } from './icons';
import { repo, start, tailscale, clients, airplay, hardware, migration, music, settings, platforms, esc, external, type Guide } from './content';
import { api } from './api';

const guides = [start, tailscale, clients, airplay, hardware, migration, music, settings, api];
const themes = ['light', 'system', 'dark'] as const;
const system = matchMedia('(prefers-color-scheme: dark)');
const mobile = matchMedia('(max-width: 860px)');
const get = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const version = __BOPFIN_VERSION__;
const changelog = `${repo}/blob/main/CHANGELOG.md`;
const brand = (id: string) => `<a class="brand" href="https://bopfin.com">${sharkMark(id)}bopfin <em>docs</em></a>`;
const github = `href="${repo}" target="_blank" rel="noopener noreferrer"`;

get('#app').innerHTML = `
  <a class="skip" href="#guide">Skip to guide</a>
  <header class="nav content">
    <button class="menu" aria-label="Open guides" aria-haspopup="dialog">${icons.menu}</button>
    <div class="brand-group">${brand('nav')}<a class="version-pill nav-version" href="${changelog}" target="_blank" rel="noopener noreferrer" title="Bopfin v${version} release notes">v${version}</a></div>
    <div class="tools">
      <div class="switch theme" role="group" aria-label="Theme">
        <span class="theme-thumb" aria-hidden="true"></span>
        ${themes.map(key => {
          const name = key[0].toUpperCase() + key.slice(1);
          return `<button data-theme="${key}" aria-label="${name}" title="${name}">${icons[key]}</button>`;
        }).join('')}
      </div>
      <a class="btn github" ${github} aria-label="GitHub">${icons.github}<span>GitHub</span></a>
    </div>
  </header>
  <div class="layout content">
    <aside>
      <div class="sidebar">
        <a class="version-pill docs-version" href="${changelog}" target="_blank" rel="noopener noreferrer" title="Bopfin v${version} release notes">${icons.tag} Bopfin v${version}</a>
        <label class="search">${icons.search}<input type="search" placeholder="Search docs" aria-label="Search docs" autocomplete="off" aria-keyshortcuts="Meta+k Control+k"><kbd>⌘ K</kbd></label>
        <nav class="guides" aria-label="Documentation">
          <h2>Guides</h2>
          <div class="links">
            <span class="glide-pill nav-pill"></span>
            ${guides.map(g => `<a href="${g.path}">${g.icon}${g.label}${g === tailscale ? '<span class="featured">Featured</span>' : ''}</a>`).join('')}
          </div>
        </nav>
        <nav class="results" aria-label="Search results" aria-live="polite" hidden></nav>
      </div>
    </aside>
    <main id="guide" tabindex="-1"></main>
  </div>
  <dialog aria-label="Guides"><div class="drawer-head">Documentation<button aria-label="Close guides">${icons.cross}</button></div></dialog>
  <footer class="content">${brand('foot')}<span><a class="footer-version" href="${changelog}" target="_blank" rel="noopener noreferrer" title="Bopfin v${version} release notes">Bopfin v${version}</a> · Open source · MIT License · Made by ${external('https://danielepestilli.com', 'Daniele')}</span>
    <a ${github}>${icons.github} GitHub ${icons.external}</a></footer>
  <button type="button" class="back-to-top" data-action="back-to-top" aria-label="Back to top" title="Back to top" tabindex="-1">${icons.arrowUp}<span>Top</span></button>`;

const main = get('main');
const sidebar = get('.sidebar');
const drawer = get<HTMLDialogElement>('dialog');
const input = get<HTMLInputElement>('input');
const results = get('.results');
const links = get('.links');

function applyTheme(value: string) {
  const theme = themes.find(t => t === value) ?? 'light';
  const dark = theme === 'dark' || (theme === 'system' && system.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  get('meta[name=theme-color]').setAttribute('content', dark ? '#191922' : '#faf9f6');
  get('.theme').dataset.active = theme;
  document.querySelectorAll<HTMLButtonElement>('.theme button').forEach(b => {
    b.setAttribute('aria-pressed', String(b.dataset.theme === theme));
  });
}
let saved = '';
try { saved = localStorage.getItem('bopfin-theme') ?? ''; } catch { /* Storage is optional. */ }
applyTheme(saved);
system.onchange = () => applyTheme(get('.theme').dataset.active!);

// Measure the active item in its own container, including after fonts load or the drawer opens.
function glide(container: HTMLElement, animate = true) {
  const pill = container.querySelector<HTMLElement>('.glide-pill')!;
  const active = container.querySelector<HTMLElement>('[aria-current], [aria-pressed=true]');
  if (!active?.offsetWidth) return;
  const previous = getComputedStyle(pill);
  const from = { transform: previous.transform, width: previous.width, height: previous.height };
  const to = {
    transform: `translate(${active.offsetLeft}px, ${active.offsetTop}px)`,
    width: `${active.offsetWidth}px`, height: `${active.offsetHeight}px`, opacity: 1,
  };
  pill.getAnimations().forEach(a => a.cancel());
  pill.animate([{...from, opacity: 1}, to], {
    duration: animate && from.transform !== 'none' && !matchMedia('(prefers-reduced-motion: reduce)').matches ? 300 : 0,
    easing: 'cubic-bezier(0.32, 1.24, 0.45, 1)', fill: 'forwards',
  });
}
const resize = new ResizeObserver(entries => entries.forEach(entry => glide(entry.target as HTMLElement, false)));
resize.observe(links);
let platform = 'macos';
function choosePlatform(id: string, animate = true) {
  if (!platforms.some(p => p.id === id)) return;
  platform = id;
  main.querySelectorAll<HTMLButtonElement>('[data-os]').forEach(b => {
    b.setAttribute('aria-pressed', String(b.dataset.os === id));
    get('#' + b.dataset.os).hidden = b.dataset.os !== id;
  });
  glide(get('.os'), animate);
}

function pageLink(guide: Guide | undefined, direction: 'Previous' | 'Next') {
  if (!guide) return '';
  return `<a class="card ${direction}" href="${guide.path}">${icons.arrowRight}<span><small>${direction}</small>${guide.label}</span></a>`;
}

function fragment(html: string) {
  const template = document.createElement('template');
  template.innerHTML = html;
  return template.content;
}

function plain(html: string) {
  return fragment(html).textContent!.trim();
}

let current: Guide | undefined;
function render() {
  const path = location.pathname.replace(/\/+$/, '') || '/';
  const guide = guides.find(g => path === g.path);
  if (!guide) {
    main.innerHTML = '<h1>Guide not found</h1><p><a href="/">Go to Quick Start</a></p>';
    document.title = 'Guide not found · Bopfin Docs';
    links.querySelector('[aria-current]')?.removeAttribute('aria-current');
    links.querySelector('.glide-pill')!.getAnimations().forEach(a => a.cancel());
    current = undefined;
    return;
  }
  const hash = location.hash.slice(1);
  if (current !== guide) {
    current = guide;
    document.title = plain(guide.title) + ' · Bopfin Docs';
    get('meta[name=description]').setAttribute('content', guide.intro);
    links.querySelector('[aria-current]')?.removeAttribute('aria-current');
    get(`.links a[href="${guide.path}"]`).setAttribute('aria-current', 'page');
    glide(links);
    const index = guides.indexOf(guide);
    const oldSwitch = get('.os');
    if (oldSwitch) resize.unobserve(oldSwitch);
    main.innerHTML = `<div class="intro"><div>
      <div class="eyebrow">${guide === tailscale ? icons.star + ' Featured guide' : icons.book + (guide === start ? ' Overview' : guide === api ? ' Reference' : ' Guide')}</div>
      <h1>${guide.title}</h1><p>${esc(guide.intro)}</p>
      </div>${guide === start ? '<img src="/server.svg" width="244" height="170" alt="">' : ''}</div>
      ${guide.sections.map((section,i) => `<section class="card" id="${section.id}">
        <h2>${guide.steps && (guide !== tailscale || i < 4) ? `<span class="number">${i+1}</span>` : ''}<a href="#${section.id}">${section.title}</a></h2>
        ${section.body}</section>`).join('')}
      <nav class="pager" aria-label="Adjacent guides">${pageLink(guides[index-1], 'Previous')}${pageLink(guides[index+1], 'Next')}</nav>`;
    if (guide === start) {
      choosePlatform(platform, false);
      resize.observe(get('.os'));
    }
  }
  if (guide === start) choosePlatform(hash, false);
  if (guide === api && hash === 'cli') get<HTMLDetailsElement>('#cli details').open = true;
  const target = document.getElementById(hash);
  if (target) (target.closest('section') ?? target).scrollIntoView();
  else window.scrollTo(0, 0);
}

function placeSidebar() {
  drawer.close();
  (mobile.matches ? drawer : get('aside')).append(sidebar);
}
placeSidebar();
mobile.onchange = placeSidebar;
get('.menu').onclick = () => drawer.showModal();
get('.drawer-head button').onclick = () => drawer.close();
drawer.onclick = e => {
  if (e.target === drawer && e.clientX > drawer.getBoundingClientRect().right) drawer.close();
};

const index = guides.flatMap(g => {
  const sections = g === start ? [...platforms, ...g.sections.slice(1)] : g.sections;
  return sections.map(s => ({
    href: g.path + '#' + s.id, label: g.label, title: s.title,
    terms: Array.from(fragment(s.body).querySelectorAll('code'), code => code.textContent!.toLowerCase()),
    text: [plain(g.title), g.intro, s.title, plain(s.body)].join(' ').toLowerCase(),
  }));
});

function search() {
  const query = input.value.toLowerCase().trim();
  get('.guides').hidden = !!query;
  results.hidden = !query;
  if (!query) {
    glide(links, false);
    return;
  }
  const words = query.split(/\s+/);
  const score = (entry: typeof index[number]) => {
    if (entry.title.toLowerCase().includes(query) || entry.terms.includes(query)) return 2;
    if (entry.label.toLowerCase().includes(query)) return 1;
    return 0;
  };
  const matches = index.filter(entry => words.every(word => entry.text.includes(word)))
    .sort((a,b) => score(b) - score(a));
  results.innerHTML = `<h2>${matches.length} result${matches.length === 1 ? '' : 's'}</h2>` +
    (matches.map(m => `<a href="${m.href}"><small>${m.label}</small>${m.title}</a>`).join('') ||
    '<p>Try “Docker”, “GPU” or “shuffle”.</p>');
}
input.oninput = search;
document.addEventListener('keydown', e => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    if (mobile.matches && !drawer.open) drawer.showModal();
    input.focus();
    input.select();
  } else if (e.key === 'Escape' && input.value) {
    e.preventDefault();
    input.value = '';
    search();
    input.focus();
  } else if (e.target === input && e.key === 'Enter' && !results.hidden) {
    results.querySelector('a')?.click();
  }
});

async function copy(button: HTMLButtonElement) {
  const code = button.parentElement!.querySelector('code')!;
  let ok = false;
  try {
    await navigator.clipboard.writeText(code.textContent!);
    ok = true;
  } catch {
    const selection = window.getSelection();
    selection?.selectAllChildren(code);
    try { ok = document.execCommand('copy'); } catch { /* Leave the text selected. */ }
    if (ok) selection?.removeAllRanges();
  }
  button.classList.toggle('copied', ok);
  button.querySelector('svg')!.outerHTML = ok ? icons.check : icons.copy;
  button.querySelector('span')!.textContent = ok ? 'Copied!' : 'Selected';
  setTimeout(() => {
    button.classList.remove('copied');
    button.querySelector('svg')!.outerHTML = icons.copy;
    button.querySelector('span')!.textContent = 'Copy';
  }, 1700);
}

function navigate() {
  drawer.close();
  if (input.value) {
    input.value = '';
    search();
  }
  render();
  main.focus({ preventScroll: true });
}
document.addEventListener('click', e => {
  if (!(e.target instanceof Element)) return;
  const button = e.target.closest('button');
  if (button?.dataset.theme) {
    applyTheme(button.dataset.theme);
    try { localStorage.setItem('bopfin-theme', button.dataset.theme); } catch { /* Optional. */ }
  }
  if (button?.dataset.os) {
    choosePlatform(button.dataset.os);
    if (location.hash) history.replaceState({}, '', '/#' + platform);
  }
  if (button?.dataset.action === 'back-to-top') {
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
    window.scrollTo({ top: 0, behavior: reduced ? 'auto' : 'smooth' });
    main.focus({ preventScroll: true });
    return;
  }
  if (button?.closest('.cmd')) void copy(button);
  const link = e.target.closest('a');
  if (!link || link.origin !== location.origin || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  if (link.href !== location.href) history.pushState({}, '', link.href);
  navigate();
});
window.onpopstate = navigate;
render();
(() => {
  const header = get('header.nav');
  const btn = get<HTMLButtonElement>('.back-to-top');
  const setVisible = (visible: boolean) => {
    btn.classList.toggle('is-visible', visible);
    btn.tabIndex = visible ? 0 : -1;
    btn.setAttribute('aria-hidden', String(!visible));
  };
  if ('IntersectionObserver' in window) {
    new IntersectionObserver(
      (entries) => setVisible(!entries[0].isIntersecting && window.scrollY > 0),
      { threshold: 0 },
    ).observe(header);
  }
  setVisible(false);
})();
document.fonts.ready.then(() => {
  if (get('.os')) glide(get('.os'), false);
  if (location.hash) render();
});
