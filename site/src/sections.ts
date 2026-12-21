import { commandLine } from './components';
import { GITHUB_URL, INSTALL_COMMAND, BENCHMARKS, COMPARISON } from './data';
import { icons } from './icons';
import { esc } from './lib/dom';
import { sharkMark } from './shark';
import { renderStage } from './views/stage';
import { quickstart } from './views/install';

export const pages = {
  '/': 'Home',
  '/showcase': 'Showcase',
  '/compare': 'vs Jellyfin & Emby',
};
export const DOCS_URL = 'https://docs.bopfin.com';
export const VERSION = __BOPFIN_VERSION__;
export const CHANGELOG_URL = `${GITHUB_URL}/blob/main/CHANGELOG.md`;
export type Page = keyof typeof pages;
export const themes = ['light', 'system', 'dark'] as const;

/** Logo link. `uid` keeps each mark's SVG gradient ids unique on the page. */
const brand = (uid: string): string => `<a class="brand" href="/">${sharkMark(uid)}bopfin</a>`;

export function navigation(page: Page, theme: string): string {
  return `<header class="nav wrap">
    <div class="brand-group">${brand('nav')}<a class="version-pill nav-version" href="${CHANGELOG_URL}" target="_blank" rel="noopener noreferrer" title="Bopfin v${VERSION} release notes">v${VERSION}</a></div>
    <nav aria-label="Main"><span class="glide-pill nav-pill" aria-hidden="true"></span>${Object.entries(pages)
      .map(([url, label]) => `<a href="${url}" ${url === page ? 'aria-current="page"' : ''}>${label}</a>`)
      .join('')}<a href="${DOCS_URL}" target="_blank" rel="noopener noreferrer">Docs</a></nav>
    <div class="tools">
      <div class="switch theme" role="group" aria-label="Theme" data-active="${theme}"><span class="theme-thumb" aria-hidden="true"></span>${themes
        .map((key) => {
          const name = key[0].toUpperCase() + key.slice(1);
          return `<button data-action="theme" data-theme="${key}" aria-pressed="${theme === key}" aria-label="${name}" title="${name}">${icons[key]}</button>`;
        })
        .join('')}</div>
      <a class="btn github" href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">${icons.github} GitHub</a>
    </div>
  </header>`;
}

export const footer = `<footer class="wrap">${brand('foot')}<span><a class="footer-version" href="${CHANGELOG_URL}" target="_blank" rel="noopener noreferrer" title="Bopfin v${VERSION} release notes">Bopfin v${VERSION}</a> · Open source · MIT License · Made by <a href="https://danielepestilli.com" target="_blank" rel="noopener noreferrer">Daniele</a></span>
  <a href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">${icons.github} GitHub ${icons.external}</a></footer>
  <button type="button" class="back-to-top" data-action="back-to-top" aria-label="Back to top" title="Back to top" tabindex="-1">${icons.arrowUp}<span>Top</span></button>`;

function breeze(): string {
  return `<svg class="breeze" viewBox="0 0 1500 430" preserveAspectRatio="none" aria-hidden="true">
    <defs><linearGradient id="wind"><stop stop-color="#ffa1af"/><stop offset=".34" stop-color="#ba92fb"/><stop offset=".65" stop-color="#9884ff"/><stop offset="1" stop-color="#56ceb4"/></linearGradient></defs>
    <g stroke="url(#wind)" fill="none">${Array.from(
      { length: 11 },
      (_, i) =>
        `<path d="M-30 ${94 + i * 13} C270 ${84 - i * 11} 248 ${379 + i * 3} 520 362 S892 300 993 341 S1343 ${-24 + i * 18} 1530 ${157 - i * 11}"/>`,
    ).join('')}</g>
  </svg>`;
}

const start = `<a class="btn primary" href="/#quickstart">Quick Start ${icons.arrowRight}</a>`;

export function home(): string {
  return `<section class="hero">
    ${breeze()}
    <div class="eyebrow"><i></i> MIT <b>•</b> Rust <b>•</b> Single Binary</div>
    <h1>Your movies &amp; music,<br><em>light as air.<svg viewBox="0 0 141 15" aria-hidden="true"><path d="M4 11Q64 -2 137 8" fill="none" stroke="#ffac9a" stroke-width="7" stroke-linecap="round"/></svg></em></h1>
    <p>A nimble, MIT-licensed Rust alternative to Jellyfin &amp; Emby — cinema-grade movies, true library-wide music shuffle, and instant playlists.</p>
    <div class="ctas">${start}<a class="btn" href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">${icons.download} Download Free on GitHub</a></div>
    ${commandLine(INSTALL_COMMAND)}
  </section>
  ${renderStage(true)}
  <div class="metrics">
    <span>${icons.chip} 5.8 MiB fresh idle RAM</span>
    <span>${icons.bolt} 0.85 s 10k-track scan</span>
    <span>${icons.shuffle} 6.5 ms full-library shuffle</span>
  </div>
  <div class="links content">
    <a href="/showcase" class="card">${icons.wave}<div><h2>Live Showcase</h2><p>Try cinema, shuffle &amp; transcoding.</p></div>${icons.arrowRight}</a>
    <a href="/compare" class="card">${icons.compare}<div><h2>vs Jellyfin &amp; Emby</h2><p>Compare speed, memory, design &amp; features.</p></div>${icons.arrowRight}</a>
  </div>
  <div id="quickstart">${quickstart()}</div>`;
}

export function compare(): string {
  const lanes = [
    { name: 'Bopfin (Rust)', cls: 'lane bopfin' },
    { name: 'Emby 4.10 (.NET)', cls: 'lane emby' },
    { name: 'Jellyfin (.NET)', cls: 'lane jellyfin' },
  ] as const;
  return `<section class="content subpage">
    <h1>Bopfin <em>vs Jellyfin &amp; Emby</em></h1>
    <p>Measured head-to-head in isolated Docker containers on an AMD Ryzen 5 PRO 6650H (12 threads, Ubuntu Linux) over 10,000 tagged MP3 files with remote metadata disabled on all three servers.</p>
    <div class="race-controls">
      <div class="race-legend">
        <span class="dir-pill lower">↓ Lower is better</span>
        <span class="dir-pill higher">↑ Higher is better</span>
      </div>
      <button type="button" class="btn ghost race-replay" data-action="replay-race">${icons.shuffle} Replay race</button>
    </div>
    <div class="bench">${BENCHMARKS.map((stat, cardIdx) => {
      const dirLabel = stat.direction === 'lower' ? '↓ Lower is better' : '↑ Higher is better';
      return `<article class="card race-card" data-race-card="${cardIdx}">
        <header class="race-head">
          <div>
            <h2>${esc(stat.title)}</h2>
            <span class="dir-pill ${stat.direction}">${dirLabel}</span>
          </div>
          <span class="win-pill">${esc(stat.badge)}</span>
        </header>
        ${stat.values
          .map((v, i) => {
            const lane = lanes[i];
            const isBopfin = i === 0;
            const pct = stat.pct[i];
            return `<div class="${lane.cls}" data-lane="${i}">
              <div class="lane-meta">
                <span class="lane-name">${lane.name}${isBopfin ? ' <em class="lead-dot" aria-hidden="true"></em>' : ''}</span>
                <strong data-counter="${cardIdx}-${i}">${esc(v)}</strong>
              </div>
              <div class="race-track" role="progressbar" aria-label="${esc(lane.name + ' ' + stat.title)}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}">
                <div class="bar-fill">
                  <span class="runner" aria-hidden="true"></span>
                </div>
              </div>
            </div>`;
          })
          .join('')}
      </article>`;
    }).join('')}</div>
    <div class="card table"><table aria-label="Feature comparison">
      <thead><tr><th>Features</th><th>Bopfin</th><th>Jellyfin</th><th>Emby</th></tr></thead>
      <tbody>${COMPARISON.map(([key, a, b, c]) => `<tr><th scope="row">${esc(key)}</th><td>${esc(a)}</td><td>${esc(b)}</td><td>${esc(c)}</td></tr>`).join('')}</tbody>
    </table></div>
    <div class="ctas">${start}</div>
  </section>`;
}
