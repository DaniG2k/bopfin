import { options, update } from '../components';
import { icons } from '../icons';
import { renderCinema } from './cinema';
import { renderMusic } from './music';
import { renderTranscode } from './transcode';

let homeTab = 0;
let showTab = 0;

function panel(home: boolean): string {
  const cinema = icons.film + (home ? ' Cinema Shelf' : ' Cinema Interface');
  const music = icons.music + (home ? ' Music Shuffle' : ' Music Shuffle & Playlists');
  if (home) {
    return `<div class="window-head">
      <div class="dots" aria-hidden="true"><i></i><i></i><i></i></div>
      ${options('Product preview', 'stage', [cinema, music], homeTab)}
      <span class="live"><i></i> Live preview</span>
    </div>${homeTab ? renderMusic(true) : renderCinema()}`;
  }
  return `${options('Showcase', 'stage', [music, cinema, icons.chip + ' Hardware Transcoding'], showTab)}
    <div class="card demo">${[() => renderMusic(false), renderCinema, renderTranscode][showTab]()}</div>`;
}

export function renderStage(home = false): string {
  if (!home && location.hash === '#music') showTab = 0;
  return home
    ? `<section class="window card content" id="stage" aria-label="Live preview">${panel(true)}</section>`
    : `<section class="content subpage"><h1>Live <em>Showcase</em></h1>
       <p>Explore Bopfin with sample media, right in your browser.</p>
       <div id="stage">${panel(false)}</div></section>`;
}

export function switchStage(el: HTMLElement): void {
  const home = !!el.closest('.window');
  if (home) homeTab = Number(el.dataset.index);
  else showTab = Number(el.dataset.index);
  update('#stage', panel(home));
}
