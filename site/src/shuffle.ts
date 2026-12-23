/**
 * The shuffle engine behind the landing-page sandbox.
 *
 * Everything here really runs in the visitor's browser over a 25,000-track library:
 * a full Fisher–Yates for `uniform`, and for `smart` the same idea the server uses
 * (server/src/shuffle.rs): every artist's tracks fall due at evenly spaced points with
 * a random phase and a little jitter, so artists spread over the whole deck.
 */

import { ALBUMS, type Album, type Format } from './catalog';

export type ShuffleMode = 'smart' | 'uniform' | 'page';

export const LIBRARY_SIZE = 25_000;
export const BUCKET_COUNT = 100;
export const PLAY_WINDOW = 1_000;
export const PAGE_SIZE = 100;

export interface Track {
  index: number;
  title: string;
  artist: string;
  album: string;
  /** Sleeve artwork id. */
  cover: string;
  format: Format;
  seconds: number;
}

export interface ShuffleResult {
  mode: ShuffleMode;
  seed: number;
  elapsedMs: number;
  /** How many tracks the shuffle put in rotation. */
  reachable: number;
  /** Library positions in play order. */
  queue: number[];
  /** Where the next PLAY_WINDOW plays come from, in BUCKET_COUNT slices of the library. */
  buckets: number[];
  /** Same artist twice in a row, within the next PLAY_WINDOW plays. */
  repeats: number;
  /** Different artists heard within the next PLAY_WINDOW plays. */
  artistsHeard: number;
}

type Rand = () => number;

function mulberry32(seed: number): Rand {
  let t = seed >>> 0;
  return () => {
    t = (t + 0x6d2b79f5) >>> 0;
    let r = Math.imul(t ^ (t >>> 15), 1 | t);
    r ^= r + Math.imul(r ^ (r >>> 7), 61 | r);
    return ((r ^ (r >>> 14)) >>> 0) / 4294967296;
  };
}

function hash(value: number): number {
  let h = Math.imul(value + 0x9e3779b9, 0x85ebca6b);
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
}

/**
 * The library is stored the way a real one sits on disk: one artist's folder after another.
 * That is exactly why shuffling only the first page keeps you with a single artist.
 */
const artistOf = new Uint8Array(LIBRARY_SIZE);
const artistStart: number[] = [];
const artistCount: number[] = [];

(function buildLibrary(): void {
  // Bigger catalogs take up more of the shelf, but far from proportionally.
  const weights = ALBUMS.map((album) => album.tracks.length ** 0.2);
  const total = weights.reduce((a, b) => a + b, 0);
  let cursor = 0;
  ALBUMS.forEach((_, artist) => {
    const isLast = artist === ALBUMS.length - 1;
    const size = isLast ? LIBRARY_SIZE - cursor : Math.round((weights[artist] / total) * LIBRARY_SIZE);
    artistStart.push(cursor);
    artistCount.push(size);
    artistOf.fill(artist, cursor, cursor + size);
    cursor += size;
  });
})();

export const ARTIST_COUNT = ALBUMS.length;

/** Library position of an album's first track. */
export const albumStart = (album: Album): number => artistStart[ALBUMS.indexOf(album)];

export function trackAt(index: number): Track {
  const artist = artistOf[index];
  const { id, title, artist: name, format, length, tracks } = ALBUMS[artist];
  const track = (index - artistStart[artist]) % tracks.length;
  const [shortest, longest] = length;
  return {
    index,
    title: tracks[track],
    artist: name,
    album: title,
    cover: id,
    format,
    seconds: shortest + (hash(artist * 1009 + track) % (longest - shortest + 1)),
  };
}

function fisherYates(items: Uint32Array | number[], rand: Rand): void {
  for (let i = items.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    const tmp = items[i];
    items[i] = items[j];
    items[j] = tmp;
  }
}

function identity(length: number): Uint32Array {
  const ids = new Uint32Array(length);
  for (let i = 0; i < length; i++) ids[i] = i;
  return ids;
}

/** Every permutation of the whole library is equally likely. */
function uniformDeck(rand: Rand): Uint32Array {
  const deck = identity(LIBRARY_SIZE);
  fisherYates(deck, rand);
  return deck;
}

/** Fisher–Yates, then every artist is spread evenly over the entire deck. */
function smartDeck(rand: Rand): Uint32Array {
  const shuffled = uniformDeck(rand);
  const phase = Float64Array.from({ length: ARTIST_COUNT }, () => rand());
  const dealt = new Uint32Array(ARTIST_COUNT);
  const due = new Float64Array(LIBRARY_SIZE);
  for (let i = 0; i < LIBRARY_SIZE; i++) {
    const artist = artistOf[shuffled[i]];
    due[i] = (dealt[artist]++ + 0.75 * phase[artist] + 0.25 * rand()) / artistCount[artist];
  }
  const order = identity(LIBRARY_SIZE).sort((a, b) => due[a] - due[b]);
  const deck = order.map((position) => shuffled[position]);

  // Jitter can still land two tracks of one artist side by side: pull the next other artist forward.
  for (let i = 1; i < deck.length; i++) {
    const previous = artistOf[deck[i - 1]];
    if (artistOf[deck[i]] !== previous) continue;
    for (let j = i + 1; j < deck.length; j++) {
      if (artistOf[deck[j]] !== previous) {
        const tmp = deck[i];
        deck[i] = deck[j];
        deck[j] = tmp;
        break;
      }
    }
  }
  return deck;
}

/** What a page-only shuffle does: only the first loaded page of the sorted library is mixed. */
function pageOnlyDeck(rand: Rand): Uint32Array {
  const deck = identity(PAGE_SIZE);
  fisherYates(deck, rand);
  return deck;
}

const DECKS: Record<ShuffleMode, (rand: Rand) => Uint32Array> = {
  smart: smartDeck,
  uniform: uniformDeck,
  page: pageOnlyDeck,
};

function freshSeed(): number {
  const box = new Uint32Array(1);
  crypto.getRandomValues(box);
  return box[0];
}

export function shuffleLibrary(mode: ShuffleMode): ShuffleResult {
  const seed = freshSeed();
  const rand = mulberry32(seed);

  const started = performance.now();
  const deck = DECKS[mode](rand);
  const elapsedMs = performance.now() - started;

  const buckets = new Array<number>(BUCKET_COUNT).fill(0);
  const heard = new Set<number>();
  let repeats = 0;
  let previous = -1;
  for (let play = 0; play < PLAY_WINDOW; play++) {
    const index = deck[play % deck.length];
    const artist = artistOf[index];
    buckets[Math.floor((index / LIBRARY_SIZE) * BUCKET_COUNT)]++;
    heard.add(artist);
    if (artist === previous) repeats++;
    previous = artist;
  }

  return {
    mode,
    seed,
    elapsedMs,
    reachable: deck.length,
    queue: Array.from(deck),
    buckets,
    repeats,
    artistsHeard: heard.size,
  };
}

/** Shuffles a playlist and keeps one artist from playing twice in a row where possible. */
export function shufflePlaylist(tracks: number[]): number[] {
  const deck = [...tracks];
  fisherYates(deck, mulberry32(freshSeed()));
  for (let i = 1; i < deck.length; i++) {
    if (artistOf[deck[i]] !== artistOf[deck[i - 1]]) continue;
    const swap = deck.findIndex((t, j) => j > i && artistOf[t] !== artistOf[deck[i - 1]]);
    if (swap > 0) [deck[i], deck[swap]] = [deck[swap], deck[i]];
  }
  return deck;
}
