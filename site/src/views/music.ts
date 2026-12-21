import { FEATURED_ALBUMS } from '../data';
import { icons } from '../icons';
import { options, update } from '../components';
import { shuffleLibrary, shufflePlaylist, trackAt, type ShuffleMode, type ShuffleResult } from '../shuffle';
import { duration, esc, num, qs, type Actions } from '../lib/dom';

const modes: ShuffleMode[] = ['smart', 'uniform', 'page'];
let mode = 0;
let result: ShuffleResult;
let playlist: number[] = [];
let playlistName = '';
let playIndex = 0;

function art(id: number): string {
  return `<span class="cover art-${id % 5}" aria-hidden="true"></span>`;
}

function trackRow(id: number, action: 'add' | 'remove' | 'track', active = false): string {
  const song = trackAt(id);
  const added = action === 'add' && playlist.includes(id);
  const description = `${art(id)}<span class="track-name">${esc(song.title)}<small>${esc(song.artist)}</small></span><span class="codec-tag">${song.codec}</span><time>${duration(song.seconds)}</time>`;
  if (action === 'track')
    return `<button class="track${active ? ' is-playing' : ''}" data-action="track" data-index="${id}">${description}${active ? '<span class="eq"><i></i><i></i><i></i><i></i></span>' : icons.play}</button>`;
  const label = action === 'remove' ? 'Remove' : added ? 'Added' : 'Add';
  return `<li class="track">${description}
    <button class="round" data-action="${action}" data-index="${id}" aria-label="${label} ${esc(song.title)}" ${added ? 'disabled' : ''}>
      ${action === 'remove' ? icons.cross : added ? icons.check : icons.plus}
    </button></li>`;
}

function musicDashboard(): string {
  const id = result.queue[playIndex];
  const current = trackAt(id);
  const upcoming = Array.from(
    { length: 4 },
    (_, i) => result.queue[(playIndex + i + 1) % result.queue.length],
  );
  return `<div class="music-dash">
    <div class="music-hero">
      <div class="music-hero-copy">
        <span class="music-kicker">${icons.wave} True Library-Wide Shuffle</span>
        <h2>25,000 tracks, zero repeats</h2>
        <p>Artist-spaced Fisher-Yates shuffle across your entire lossless library in 6.5 ms.</p>
      </div>
      <div class="music-hero-actions">
        <button class="btn primary" data-action="shuffle">${icons.shuffle} Shuffle All</button>
        <a class="music-sandbox-link" href="/showcase#music">Full sandbox ${icons.arrowRight}</a>
      </div>
    </div>

    <div class="music-grid">
      <div class="music-albums">
        <div class="shelf-head">
          <h3>Recently Added Albums</h3>
          <span class="shelf-hint">FLAC · ALAC · Opus</span>
        </div>
        <div class="album-grid">
          ${FEATURED_ALBUMS.map(
            (alb) => `<button class="album-card" data-action="track" data-index="${alb.trackId}">
              <span class="cover album-cover art-${alb.art}" aria-hidden="true">
                <span class="album-badge">${alb.codec}</span>
              </span>
              <strong>${esc(alb.title)}</strong>
              <small>${esc(alb.artist)}</small>
            </button>`,
          ).join('')}
        </div>
      </div>

      <div class="music-queue">
        <div class="shelf-head">
          <h3>Up Next</h3>
          <span class="shelf-hint">Smart queue</span>
        </div>
        <div class="queue-rows">
          ${trackRow(id, 'track', true)}
          ${upcoming.map((trackId) => trackRow(trackId, 'track')).join('')}
        </div>
      </div>
    </div>

    <div class="mini-player" aria-live="polite">
      <div class="mini-player-meta">
        ${art(id)}
        <div class="mini-player-text">
          <strong>${esc(current.title)}</strong>
          <span>${esc(current.artist)}</span>
        </div>
        <span class="codec-tag">${current.codec}</span>
      </div>
      <div class="mini-player-rail" aria-hidden="true">
        <span class="mini-player-bar"></span>
      </div>
      <div class="mini-player-controls">
        <button class="round" data-action="shuffle" aria-label="Reshuffle library" title="Shuffle all">${icons.shuffle}</button>
        <button class="round mini-play" data-action="track" data-index="${upcoming[0]}" aria-label="Next track" title="Next track">${icons.next}</button>
      </div>
    </div>
  </div>`;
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
      <linearGradient id="bars" x2="0" y2="1"><stop stop-color="#8171ef"/><stop offset="1" stop-color="#c4bfff"/></linearGradient>
      <g fill="url(#bars)">${bars}</g>
    </svg>
    <div class="axis"><span>Track 1</span><span>25,000</span></div>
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

function sandbox(): string {
  return `<div class="toolbar">
    ${options('Shuffle mode', 'mode', ['Smart Shuffle <small>(Artist-Spaced)</small>', 'Pure Random', 'Page only <small>(Example)</small>'], mode)}
    <button class="btn primary" data-action="shuffle">${icons.shuffle} Shuffle ${num(result.reachable)} songs</button>
  </div>
  ${distribution()}
  <div class="lists">${lists()}</div>`;
}

export function renderMusic(home: boolean): string {
  // Page-only mode belongs to the comparison sandbox, never the homepage deck.
  const selected = home ? 'smart' : modes[mode];
  if (result?.mode !== selected) {
    result = shuffleLibrary(selected);
    playIndex = 0;
  }
  return home ? `<div class="deck-wrap">${musicDashboard()}</div>` : `<div id="music">${sandbox()}</div>`;
}

function shuffle(): void {
  const home = !!qs('.deck-wrap');
  playIndex = 0;
  result = shuffleLibrary(home ? 'smart' : modes[mode]);
  if (home) update('.deck-wrap', musicDashboard());
  else update('#music', sandbox());
}

function changePlaylist(action: string, id: number): void {
  if (action === 'add' && !playlist.includes(id)) playlist.push(id);
  if (action === 'remove') playlist = playlist.filter((track) => track !== id);
  if (action === 'mix') {
    const mixed = shufflePlaylist(playlist);
    if (mixed.length > 1 && mixed.every((track, i) => track === playlist[i])) mixed.reverse();
    playlist = mixed;
  }
  const position = qs('.lists ol')!.scrollTop;
  update('.lists', lists());
  qs('.lists ol')!.scrollTop = position;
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
  track: (el) => {
    const id = Number(el.dataset.index);
    const idx = result.queue.indexOf(id);
    if (idx >= 0) {
      playIndex = idx;
    } else {
      result.queue[0] = id;
      playIndex = 0;
    }
    update('.deck-wrap', musicDashboard());
  },
  add: (el) => changePlaylist('add', Number(el.dataset.index)),
  remove: (el) => changePlaylist('remove', Number(el.dataset.index)),
  mix: () => changePlaylist('mix', 0),
};
