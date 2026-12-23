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

const paletteName = (): string => (PREVIEW_THEMES.find((t) => t.id === previewPalette) ?? PREVIEW_THEMES[0]).name;

function paletteBar(): string {
  return `<div class="palette-picker" role="group" aria-label="Preview color theme">
    <span class="palette-label">${paletteName()}</span>
    ${PREVIEW_THEMES.map(
      ({ id, name }) =>
        `<button type="button" class="palette-dot palette-${id}" data-action="preview-palette" data-palette="${id}" aria-pressed="${id === previewPalette}" aria-label="${name} theme" title="${name}"></button>`,
    ).join('')}
  </div>`;
}

/** The app's own navbar, and the only tab switcher in the window. */
function appBar(): string {
  return `<div class="app-bar">
    <span class="app-brand">${sharkMark('stage')}<span>bopfin</span></span>
    ${options('Library', 'stage', [`${icons.film} Movies &amp; TV`, `${icons.music} Music`], homeTab)}
    <span class="app-search" aria-hidden="true">${icons.search} Search <kbd>⌘K</kbd></span>
    ${paletteBar()}
  </div>`;
}

function panel(home: boolean): string {
  if (home) {
    return `<div class="app-shell" data-preview-palette="${previewPalette}">
      ${appBar()}
      <div class="app-body">${homeTab ? renderMusic(true) : renderCinema()}</div>
    </div>`;
  }
  const tabs = [`${icons.music} Music Shuffle &amp; Playlists`, `${icons.film} Movies &amp; TV Dashboard`, `${icons.chip} Hardware Transcoding`];
  return `${options('Showcase', 'stage', tabs, showTab)}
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
  document.querySelectorAll<HTMLElement>('.palette-label').forEach((node) => {
    node.textContent = paletteName();
  });
  document.querySelectorAll<HTMLElement>('[data-action="preview-palette"]').forEach((btn) => {
    btn.setAttribute('aria-pressed', String(btn.dataset.palette === next));
  });
}
