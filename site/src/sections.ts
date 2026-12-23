import { breeze, commandLine } from './components';
import { GITHUB_URL, INSTALL_COMMAND, BENCHMARKS, COMPARISON, measurement } from './data';
import { icons } from './icons';
import { esc } from './lib/dom';
import { sharkMark } from './shark';
import { renderStage } from './views/stage';
import { quickstart } from './views/install';
import { support, supportThanks } from './views/support';

export const pages = {
  '/': 'Home',
  '/showcase': 'Showcase',
  '/compare': 'vs Jellyfin & Emby',
  '/support': 'Support',
};
export { support, supportThanks };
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
      .map(([url, label]) => `<a href="${url}" ${url === page ? 'aria-current="page"' : ''}>${url === '/compare' ? `<span>${label}</span><span class="nav-short">Compare</span>` : label}</a>`)
      .join('')}<a href="${DOCS_URL}" target="_blank" rel="noopener noreferrer">Docs</a></nav>
    <div class="tools">
      <div class="switch theme" role="group" aria-label="Theme" data-active="${theme}"><span class="theme-thumb" aria-hidden="true"></span>${themes
        .map((key) => {
          const name = key[0].toUpperCase() + key.slice(1);
          return `<button data-action="theme" data-theme="${key}" aria-pressed="${theme === key}" aria-label="${name}" title="${name}">${icons[key]}</button>`;
        })
        .join('')}</div>
      <a class="btn github" aria-label="GitHub" href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">${icons.github} GitHub</a>
    </div>
  </header>`;
}

export const footer = `<footer class="wrap">${brand('foot')}<span><a class="footer-version" href="${CHANGELOG_URL}" target="_blank" rel="noopener noreferrer" title="Bopfin v${VERSION} release notes">Bopfin v${VERSION}</a> · Open source · MIT License · <a href="/support">Support Bopfin</a> · Made by <a href="https://danielepestilli.com" target="_blank" rel="noopener noreferrer">Daniele</a></span>
  <a href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">${icons.github} GitHub ${icons.external}</a></footer>
  <button type="button" class="back-to-top" data-action="back-to-top" aria-label="Back to top" title="Back to top" tabindex="-1">${icons.arrowUp}<span>Top</span></button>`;

const start = `<a class="btn primary" href="/#quickstart">Quick Start ${icons.arrowRight}</a>`;

export function home(): string {
  return `<section class="hero">
    ${breeze()}
    <div class="eyebrow"><i></i> MIT <b>•</b> Rust <b>•</b> Single Binary</div>
    <h1>Your movies &amp; music,<br><em>light as air.<svg viewBox="0 0 141 15" aria-hidden="true"><path d="M4 11Q64 -2 137 8" fill="none" stroke="#ffac9a" stroke-width="7" stroke-linecap="round"/></svg></em></h1>
    <p>Host your movies, TV shows and music in one Rust binary. Get posters automatically and shuffle your entire library.</p>
    <div class="ctas">${start}<a class="btn" href="${GITHUB_URL}/releases" target="_blank" rel="noopener noreferrer">${icons.download} GitHub releases</a></div>
    ${commandLine(INSTALL_COMMAND)}
  </section>
  ${renderStage(true)}
  <div class="metrics">
    <span>${icons.chip} 5.8 MiB fresh idle RAM</span>
    <span>${icons.bolt} 0.85 s 10k-track scan</span>
    <span>${icons.shuffle} 6.5 ms Smart Shuffle · 10k tracks</span>
  </div>
  <div class="links content">
    <a href="/showcase" class="card">${icons.wave}<div><h2>Live Showcase</h2><p>Try the player, shuffle and sample GPU profiles.</p></div>${icons.arrowRight}</a>
    <a href="/compare" class="card">${icons.compare}<div><h2>vs Jellyfin &amp; Emby</h2><p>Compare speed, memory and install size.</p></div>${icons.arrowRight}</a>
  </div>
  <section class="home-details content" aria-label="Server features">
    <div><h3>Posters without an API key</h3><p>TVMaze fills in show and episode details. IMDb, Wikipedia and AniList help identify movies. Local artwork and <code>.nfo</code> files come first.</p><a href="${DOCS_URL}/settings#metadata">Metadata settings ${icons.arrowRight}</a></div>
    <div><h3>Cast to Apple TV with AirPlay</h3><p>Watch in Safari on iPhone, iPad or Mac and hand off Direct Play or native HLS streams to Apple TV with temporary scoped receiver links.</p><a href="${DOCS_URL}/airplay">AirPlay guide ${icons.arrowRight}</a></div>
    <div><h3>A background for your server</h3><p>As an admin, choose one of five pastel scenes or upload a JPEG, PNG or WebP up to 8 MiB. Your background appears on the sign-in screen too.</p><a href="${DOCS_URL}/settings#backgrounds">Background settings ${icons.arrowRight}</a></div>
  </section>
  <div id="quickstart">${quickstart()}</div>`;
}

export function compare(): string {
  const lanes = [
    { name: 'Bopfin', cls: 'lane bopfin' },
    { name: 'Emby', cls: 'lane emby' },
    { name: 'Jellyfin', cls: 'lane jellyfin' },
  ] as const;
  return `<section class="content subpage">
    <h1>Bopfin <em>vs Jellyfin &amp; Emby</em></h1>
    <p>We tested Bopfin 0.1.0, Emby 4.10.3.0 and Jellyfin (latest at the time) in isolated Docker containers on an AMD Ryzen 5 PRO 6650H with 12 threads running Ubuntu Linux. All three scanned the same 10,000 tagged MP3s with remote metadata disabled.</p>
    <div class="race-controls">
      <div class="race-legend">
        <span class="dir-pill lower">↓ Lower is better</span>
        <span>Percentages compare Bopfin with Jellyfin.</span>
      </div>
      <button type="button" class="btn ghost race-replay" data-action="replay-race">${icons.shuffle} Replay race</button>
    </div>
    <div class="bench">${BENCHMARKS.map((stat, cardIdx) => {
      const reduction = 100 * (1 - stat.values[0] / stat.values[2]);
      return `<article class="card race-card" data-race-card="${cardIdx}">
        <header class="race-head">
          <h2>${esc(stat.title)}</h2>
          <span class="win-pill">−${reduction.toFixed(1)}%</span>
        </header>
        ${stat.values
          .map((_, i) => {
            const lane = lanes[i];
            const isBopfin = i === 0;
            return `<div class="${lane.cls}" data-lane="${i}">
              <div class="lane-meta">
                <span class="lane-name">${lane.name}${isBopfin ? ' <em class="lead-dot" aria-hidden="true"></em>' : ''}</span>
                <strong data-counter="${cardIdx}-${i}">${measurement(stat, i)}</strong>
              </div>
              <div class="race-track" aria-hidden="true"><div class="bar-fill"></div></div>
            </div>`;
          })
          .join('')}
      </article>`;
    }).join('')}</div>
    <div class="card table"><table aria-label="Benchmark results">
      <thead><tr><th>Measure</th><th>Bopfin</th><th>Emby</th><th>Jellyfin</th></tr></thead>
      <tbody>${COMPARISON.map(([key, a, b, c]) => `<tr><th scope="row">${esc(key)}</th><td>${esc(a)}</td><td>${esc(b)}</td><td>${esc(c)}</td></tr>`).join('')}</tbody>
    </table></div>
    <p class="bench-notes">We used Smart Shuffle in Bopfin. Its 18.8 MB Rust binary includes the web app and fonts. The 832 MB Docker image also includes FFmpeg and VA-API support.</p>
    <div class="ctas">${start}</div>
  </section>`;
}
