import { sleeve, thumb } from '../artwork';
import { ALBUMS, type Format } from '../catalog';
import { FEATURED_ALBUMS } from '../data';
import { icons } from '../icons';
import { options, pill, update, type PillTone } from '../components';
import {
  albumStart,
  ARTIST_COUNT,
  LIBRARY_SIZE,
  shuffleLibrary,
  shufflePlaylist,
  trackAt,
  type ShuffleMode,
  type ShuffleResult,
} from '../shuffle';
import { duration, esc, num, qs, type Actions } from '../lib/dom';

const modes: ShuffleMode[] = ['smart', 'uniform', 'page'];
const MODE_NAMES: Record<ShuffleMode, string> = { smart: 'Smart Shuffle', uniform: 'Pure Random', page: 'Page only' };
const UP_NEXT = 5;

let mode = 0;
let result: ShuffleResult;
let playlist: number[] = [];
let playlistName = '';

// The preview player. It keeps time like the real one, but there is no audio behind it.
let playIndex = 0;
let position = 0;
let repeat = false;
let timer: number | undefined;
const favorites = new Set<number>();

const featured = FEATURED_ALBUMS.map((id) => ALBUMS.find((album) => album.id === id)!);

function formatTone(format: Format): PillTone {
  if (format.includes('24/')) return 'hires';
  return format.startsWith('FLAC') || format === 'ALAC' ? 'lossless' : 'lossy';
}

const formatPill = (format: Format): string => pill(format, formatTone(format));

const nowPlaying = (): number => result.queue[playIndex];

function equalizer(): string {
  return `<span class="eq${timer === undefined ? ' paused' : ''}" aria-hidden="true"><i></i><i></i><i></i></span>`;
}

// ── Homepage: the app's Music screen ─────────────────────────────────────────

function musicHeader(): string {
  return `<header class="music-head">
    <div>
      <h2>Music</h2>
      <p>${num(LIBRARY_SIZE)} tracks · ${ARTIST_COUNT} artists</p>
    </div>
    <span class="quality" title="Files stream untouched unless the browser can’t play the format">${icons.wave} Original quality</span>
    ${options('Shuffle algorithm', 'mode', ['Smart Shuffle', 'Pure Random'], modes.indexOf(result.mode))}
    <button type="button" class="btn primary" data-action="shuffle">${icons.shuffle} Shuffle All</button>
  </header>`;
}

function albumShelf(): string {
  const playingAlbum = trackAt(nowPlaying()).cover;
  return `<h3 class="shelf-title">Recently Added Albums</h3>
    <div class="rail album-rail">${featured
      .map(
        ({ id, title, artist }, i) => `<button type="button" class="album-card" data-action="album" data-index="${i}" ${id === playingAlbum ? 'aria-current="true"' : ''}>
        <span class="album-art">${sleeve(id)}<span class="album-play">${icons.play}</span></span>
        <strong>${esc(title)}</strong>
        <small>${esc(artist)}</small>
      </button>`,
      )
      .join('')}</div>`;
}

function queueRow(slot: number): string {
  const id = result.queue[slot];
  const { title, artist, album, cover, format, seconds } = trackAt(id);
  const active = slot === playIndex;
  return `<button type="button" class="queue-row" data-action="track" data-index="${id}" ${active ? 'aria-current="true"' : ''}>
    <span class="queue-number">${active ? equalizer() : num(slot + 1)}</span>
    ${thumb(cover)}
    <span class="track-name">${esc(title)}<small>${esc(artist)}</small></span>
    <span class="queue-album">${esc(album)}</span>
    ${formatPill(format)}
    <time>${duration(seconds)}</time>
  </button>`;
}

function upNext(): string {
  const slots = Array.from({ length: UP_NEXT }, (_, i) => (playIndex + i) % result.queue.length);
  return `<div class="shelf-row">
      <h3 class="shelf-title">Up Next</h3>
      <a class="text-link" href="/showcase#music">Full shuffle sandbox ${icons.arrowRight}</a>
    </div>
    <div class="queue-rows">${slots.map(queueRow).join('')}</div>`;
}

function playerBar(): string {
  const id = nowPlaying();
  const { title, artist, album, cover, format, seconds } = trackAt(id);
  const playing = timer !== undefined;
  return `<div class="player" role="region" aria-label="Music player">
    <div class="player-now">
      ${thumb(cover)}
      <div class="player-text" aria-live="polite">
        <strong>${esc(title)}</strong>
        <span>${esc(artist)} — ${esc(album)}</span>
      </div>
      <button type="button" class="icon-btn favorite" data-action="like-track" aria-pressed="${favorites.has(id)}" aria-label="Favorite ${esc(title)}" title="Favorite">${icons.favorite}</button>
    </div>
    <div class="player-transport">
      <button type="button" class="icon-btn" data-action="previous-track" aria-label="Previous track" title="Previous">${icons.previous}</button>
      <button type="button" class="player-play" data-action="play-track" aria-label="${playing ? 'Pause' : 'Play'}">${playing ? icons.pause : icons.play}</button>
      <button type="button" class="icon-btn" data-action="next-track" aria-label="Next track" title="Next">${icons.next}</button>
      <button type="button" class="icon-btn repeat" data-action="repeat" aria-pressed="${repeat}" aria-label="Repeat this track" title="Repeat this track">${icons.repeat}</button>
    </div>
    <div class="player-seek">
      <time id="elapsed">${duration(position)}</time>
      <span class="seek"><progress max="${seconds}" value="${position}" aria-hidden="true"></progress><input type="range" id="seek" min="0" max="${seconds}" value="${position}" aria-label="Seek" aria-valuetext="${duration(position)} of ${duration(seconds)}"></span>
      <time>${duration(seconds)}</time>
    </div>
    <div class="player-deck">
      ${formatPill(format)}
      <p class="deck-counter">Track <b>${num(playIndex + 1)}</b> / ${num(result.reachable)}<i>·</i><em>${MODE_NAMES[result.mode]}</em></p>
    </div>
  </div>`;
}

function musicDashboard(dealt = false): string {
  return `<div class="music-dash${dealt ? ' dealt' : ''}">${musicHeader()}${albumShelf()}${upNext()}</div>${playerBar()}`;
}

// ── /showcase: the shuffle sandbox ───────────────────────────────────────────

function trackRow(id: number, action: 'add' | 'remove'): string {
  const { title, artist, cover, format, seconds } = trackAt(id);
  const added = action === 'add' && playlist.includes(id);
  const label = action === 'remove' ? 'Remove' : added ? 'Added' : 'Add';
  return `<li class="track">${thumb(cover)}<span class="track-name">${esc(title)}<small>${esc(artist)}</small></span>${formatPill(format)}<time>${duration(seconds)}</time>
    <button class="round" data-action="${action}" data-index="${id}" aria-label="${label} ${esc(title)}" ${added ? 'disabled' : ''}>
      ${action === 'remove' ? icons.cross : added ? icons.check : icons.plus}
    </button></li>`;
}

function distribution(): string {
  const { buckets, repeats, artistsHeard, reachable } = result;
  const highest = Math.max(20, ...buckets);
  const bars = buckets
    .map((count, i) => {
      const height = (count * 100) / highest;
      return `<rect x="${i * 10 + 1}" y="${100 - height}" width="7" height="${height}" rx="3"><title>Tracks ${num(i * 250 + 1)}–${num(i * 250 + 250)} · ${count} plays</title></rect>`;
    })
    .join('');
  return `<div class="dist">
    <h3>Library distribution <small>First 1,000 plays · 100 buckets</small></h3>
    <svg role="img" aria-label="Plays per 250 tracks. ${buckets.filter(Boolean).length} of 100 buckets reached." viewBox="0 0 1000 100" preserveAspectRatio="none">
      ${bars}
    </svg>
    <div class="axis"><span>Track 1</span><span>${num(LIBRARY_SIZE)}</span></div>
    <div class="stats" aria-live="polite">
      <span><strong>${num(reachable)}</strong> Tracks in rotation</span>
      <span><strong>${artistsHeard}</strong> Artists heard</span>
      <span><strong>${repeats}</strong> Back-to-back artist repeats</span>
    </div>
  </div>`;
}

function lists(): string {
  return `<div>
      <h3>Up next <small>${num(result.reachable)} tracks</small></h3>
      <ol>${result.queue
        .slice(0, 40)
        .map((id) => trackRow(id, 'add'))
        .join('')}</ol>
    </div>
    <div>
      <h3>Playlist <small aria-live="polite">${playlist.length} ${playlist.length === 1 ? 'song' : 'songs'}</small></h3>
      <div class="name"><input id="playlist-name" value="${esc(playlistName)}" maxlength="60" placeholder="Name your playlist" aria-label="Playlist name">
        <button class="btn" data-action="mix" ${playlist.length < 2 ? 'disabled' : ''}>${icons.shuffle} Shuffle</button>
      </div>
      ${playlist.length ? `<ol>${playlist.map((id) => trackRow(id, 'remove')).join('')}</ol>` : `<div class="empty">${icons.music} Add songs with +</div>`}
    </div>`;
}

function sandbox(dealt = false): string {
  return `<div class="${dealt ? 'dealt' : ''}"><div class="toolbar">
    ${options('Shuffle mode', 'mode', ['Smart Shuffle <small>(Artist-Spaced)</small>', 'Pure Random', 'Page only <small>(Example)</small>'], mode)}
    <button class="btn primary" data-action="shuffle">${icons.shuffle} Shuffle ${num(result.reachable)} songs</button>
  </div>
  ${distribution()}
  <div class="lists">${lists()}</div></div>`;
}

// ── State ────────────────────────────────────────────────────────────────────

/** Page-only mode belongs to the comparison sandbox, never the homepage deck. */
const homeMode = (): ShuffleMode => (modes[mode] === 'page' ? 'smart' : modes[mode]);

function deal(next: ShuffleMode): void {
  result = shuffleLibrary(next);
  playIndex = 0;
  position = 0;
}

function pause(): void {
  window.clearInterval(timer);
  timer = undefined;
}

function play(): void {
  if (timer === undefined) timer = window.setInterval(tick, 1000);
}

const refresh = (dealt = false): void => update('.deck-wrap', musicDashboard(dealt));

export function renderMusic(home: boolean): string {
  pause();
  const selected = home ? homeMode() : modes[mode];
  if (result?.mode !== selected) {
    deal(selected);
    // Open mid-track, the way a visitor would find a player someone left paused.
    position = Math.round(trackAt(nowPlaying()).seconds * 0.38);
  }
  return home ? `<div class="deck-wrap">${musicDashboard()}</div>` : `<div id="music">${sandbox()}</div>`;
}

function shuffle(): void {
  if (qs('.deck-wrap')) {
    deal(homeMode());
    play();
    refresh(true);
  } else {
    deal(modes[mode]);
    update('#music', sandbox(true));
  }
}

/** Jump to a slot in the deck and play it from the top. */
function playSlot(slot: number): void {
  const { length } = result.queue;
  playIndex = (slot + length) % length;
  position = 0;
  play();
  refresh();
}

/** Deal a track into the next slot, so the rest of the deck still plays exactly once. */
function playNow(id: number): void {
  const { queue } = result;
  if (id === queue[playIndex]) return playSlot(playIndex);
  const from = queue.indexOf(id);
  const next = (playIndex + 1) % queue.length;
  [queue[from], queue[next]] = [queue[next], queue[from]];
  playSlot(next);
}

function showPosition(): void {
  const { seconds } = trackAt(nowPlaying());
  qs('#elapsed')!.textContent = duration(position);
  qs<HTMLProgressElement>('.seek progress')!.value = position;
  const input = qs<HTMLInputElement>('#seek')!;
  input.value = String(position);
  input.setAttribute('aria-valuetext', `${duration(position)} of ${duration(seconds)}`);
}

export function seek(seconds: number): void {
  position = seconds;
  showPosition();
}

function tick(): void {
  if (!qs('.player')) return pause();
  position += 1;
  if (position < trackAt(nowPlaying()).seconds) showPosition();
  else playSlot(repeat ? playIndex : playIndex + 1);
}

function changePlaylist(action: string, id: number): void {
  if (action === 'add' && !playlist.includes(id)) playlist.push(id);
  if (action === 'remove') playlist = playlist.filter((track) => track !== id);
  if (action === 'mix') {
    const mixed = shufflePlaylist(playlist);
    if (mixed.length > 1 && mixed.every((track, i) => track === playlist[i])) mixed.reverse();
    playlist = mixed;
  }
  const scrolled = qs('.lists ol')!.scrollTop;
  update('.lists', lists());
  qs('.lists ol')!.scrollTop = scrolled;
}

export function namePlaylist(name: string): void {
  playlistName = name;
}

export const musicActions: Actions = {
  mode: (el) => {
    mode = Number(el.dataset.index);
    shuffle();
  },
  shuffle,
  track: (el) => playSlot(result.queue.indexOf(Number(el.dataset.index))),
  album: (el) => playNow(albumStart(featured[Number(el.dataset.index)])),
  'play-track': () => {
    if (timer === undefined) play();
    else pause();
    refresh();
  },
  'next-track': () => playSlot(playIndex + 1),
  // Like the app: a few seconds in, "previous" restarts the track instead.
  'previous-track': () => playSlot(position > 3 ? playIndex : playIndex - 1),
  repeat: () => {
    repeat = !repeat;
    refresh();
  },
  'like-track': () => {
    const id = nowPlaying();
    if (!favorites.delete(id)) favorites.add(id);
    refresh();
  },
  add: (el) => changePlaylist('add', Number(el.dataset.index)),
  remove: (el) => changePlaylist('remove', Number(el.dataset.index)),
  mix: () => changePlaylist('mix', 0),
};
