import { icons } from '../icons';
import { options, update } from '../components';
import { shuffleLibrary, shufflePlaylist, trackAt, type ShuffleMode, type ShuffleResult } from '../shuffle';
import { duration, esc, num, qs, type Actions } from '../lib/dom';

const modes: ShuffleMode[] = ['smart', 'uniform', 'jellyfin'];
let mode = 0;
let result: ShuffleResult;
let playlist: number[] = [];
let playlistName = '';
let playIndex = 0;

function art(id: number): string {
  return `<span class="cover art-${id % 5}" aria-hidden="true"></span>`;
}

function trackRow(id: number, action: 'add' | 'remove' | 'track'): string {
  const song = trackAt(id);
  const added = action === 'add' && playlist.includes(id);
  const description = `${art(id)}<span class="track-name">${esc(song.title)}<small>${esc(song.artist)}</small></span><time>${duration(song.seconds)}</time>`;
  if (action === 'track')
    return `<button class="track" data-action="track" data-index="${id}">${description}${icons.play}</button>`;
  const label = action === 'remove' ? 'Remove' : added ? 'Added' : 'Add';
  return `<li class="track">${description}
    <button class="round" data-action="${action}" data-index="${id}" aria-label="${label} ${esc(song.title)}" ${added ? 'disabled' : ''}>
      ${action === 'remove' ? icons.cross : added ? icons.check : icons.plus}
    </button></li>`;
}

function deck(): string {
  const id = result.queue[playIndex];
  const current = trackAt(id);
  const upcoming = Array.from(
    { length: 5 },
    (_, i) => result.queue[(playIndex + i + 1) % result.queue.length],
  );
  return `<div class="now">
      <span class="live"><span class="eq"><i></i><i></i><i></i><i></i></span> Now Playing</span>
      ${art(id)}
      <div aria-live="polite"><h2>${esc(current.title)}</h2><p>${esc(current.artist)} · ${current.codec}</p></div>
      <div class="controls">
        <button class="btn primary" data-action="shuffle">${icons.shuffle} Shuffle</button>
        <button class="round" data-action="track" data-index="${upcoming[0]}" aria-label="Next track">${icons.next}</button>
      </div>
    </div>
    <div class="upcoming"><h3>Shuffle deck <small>25,000 tracks</small></h3>
      ${upcoming.map((id) => trackRow(id, 'track')).join('')}
      <a href="/showcase#music">Try playlists ${icons.arrowRight}</a>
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
      <span><strong>${repeats}</strong> Artist collisions</span>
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
    ${options('Shuffle mode', 'mode', ['Smart Shuffle <small>(Artist-Spaced)</small>', 'Pure Uniform', 'Jellyfin <small>(Page 1 Only)</small>'], mode)}
    <button class="btn primary" data-action="shuffle">${icons.shuffle} Shuffle All 25,000 Songs</button>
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
  return home ? `<div class="deck">${deck()}</div>` : `<div id="music">${sandbox()}</div>`;
}

function shuffle(): void {
  const home = !!qs('.deck');
  playIndex = 0;
  result = shuffleLibrary(home ? 'smart' : modes[mode]);
  if (home) update('.deck', deck());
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
    playIndex = result.queue.indexOf(Number(el.dataset.index));
    update('.deck', deck());
  },
  add: (el) => changePlaylist('add', Number(el.dataset.index)),
  remove: (el) => changePlaylist('remove', Number(el.dataset.index)),
  mix: () => changePlaylist('mix', 0),
};
