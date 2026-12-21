import { options, update } from '../components';
import { PREVIEW_THEMES } from '../data';
import { icons } from '../icons';
import { sharkMark } from '../shark';
import { renderCinema } from './cinema';
import { renderMusic } from './music';
import { renderTranscode } from './transcode';

let homeTab = 0;
let showTab = 0;
let previewPalette: string = PREVIEW_THEMES[0].id;

function paletteBar(): string {
  const active = PREVIEW_THEMES.find((t) => t.id === previewPalette) ?? PREVIEW_THEMES[0];
  return `<div class="palette-picker" role="group" aria-label="Preview color theme">
    <span class="palette-label">${active.name}</span>
    <div class="palette-dots">${PREVIEW_THEMES.map(
      (t) =>
        `<button type="button" class="palette-dot palette-${t.id}" data-action="preview-palette" data-palette="${t.id}" aria-pressed="${t.id === previewPalette}" aria-label="${t.name} theme" title="${t.name}"></button>`,
    ).join('')}</div>
  </div>`;
}

function appBar(active: 'movies' | 'music'): string {
  return `<div class="app-bar">
    <span class="app-brand">${sharkMark('stage')}<span>bopfin</span></span>
    <div class="app-nav" role="group" aria-label="Dashboard view">
      <button type="button" data-action="stage" data-index="0" aria-current="${active === 'movies' ? 'page' : 'false'}">Movies &amp; TV</button>
      <button type="button" data-action="stage" data-index="1" aria-current="${active === 'music' ? 'page' : 'false'}">Music</button>
    </div>
    <span class="app-search" aria-hidden="true">Search 420 titles, 25k tracks…</span>
    ${paletteBar()}
  </div>`;
}

function panel(home: boolean): string {
  const cinema = icons.film + (home ? ' Movies & TV' : ' Movies & TV Dashboard');
  const music = icons.music + (home ? ' Music' : ' Music Shuffle & Playlists');
  if (home) {
    return `<div class="window-head">
      <div class="dots" aria-hidden="true"><i></i><i></i><i></i></div>
      ${options('Product preview', 'stage', [cinema, music], homeTab)}
      <span class="live"><i></i> Live preview</span>
    </div>
    <div class="app-shell" data-preview-palette="${previewPalette}">
      ${appBar(homeTab ? 'music' : 'movies')}
      <div class="app-body">${homeTab ? renderMusic(true) : renderCinema()}</div>
    </div>`;
  }
  return `${options('Showcase', 'stage', [music, cinema, icons.chip + ' Hardware Transcoding'], showTab)}
    <div class="card demo app-shell" data-preview-palette="${previewPalette}">
      ${showTab === 2 ? '' : `<div class="showcase-palette">${paletteBar()}</div>`}
      ${[() => renderMusic(false), renderCinema, renderTranscode][showTab]()}
    </div>`;
}

export function renderStage(home = false): string {
  if (!home && location.hash === '#music') showTab = 0;
  return home
    ? `<section class="window card content" id="stage" aria-label="Live Bopfin dashboard preview">${panel(true)}</section>`
    : `<section class="content subpage"><h1>Live <em>Showcase</em></h1>
       <p>Explore Bopfin’s Movies, Music, and 6 built-in themes right in your browser.</p>
       <div id="stage">${panel(false)}</div></section>`;
}

export function switchStage(el: HTMLElement): void {
  const home = !!el.closest('.window');
  const idx = Number(el.dataset.index);
  if (home) homeTab = idx;
  else showTab = idx;
  update('#stage', panel(home));
}

export function switchPalette(el: HTMLElement): void {
  const next = el.dataset.palette;
  if (!next || !PREVIEW_THEMES.some((t) => t.id === next)) return;
  previewPalette = next;
  const shell = document.querySelector<HTMLElement>('.app-shell');
  if (shell) shell.dataset.previewPalette = next;
  const active = PREVIEW_THEMES.find((t) => t.id === next)!;
  document.querySelectorAll<HTMLElement>('.palette-label').forEach((node) => {
    node.textContent = active.name;
  });
  document.querySelectorAll<HTMLElement>('[data-action="preview-palette"]').forEach((btn) => {
    btn.setAttribute('aria-pressed', String(btn.dataset.palette === next));
  });
}
