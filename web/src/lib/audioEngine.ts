import { ApiError, api, audioStreamUrl, errorMessage, type AudioQuality } from "../api/client";
import type { ShuffleMode, ShuffleRequest, ShuffleResponse, Track, TrackQuery } from "../api/types";
import { clamp, formatCount } from "./format";
import { readStored, writeStored } from "./hooks";

/**
 * The global audio engine. It owns the single persistent `<audio>` element and
 * lives outside React so music never stops while the user browses Movies, TV or
 * Settings. React reads it through `useSyncExternalStore` (see AudioPlayerContext).
 */

/** Tracks fetched per deck slice. */
const SLICE = 100;
/** Fetch the next slice once fewer than this many tracks remain ahead. */
const PREFETCH_AHEAD = 15;
/** Give up skipping after this many consecutive unplayable tracks. */
const MAX_ERROR_STREAK = 3;

export type RepeatMode = "off" | "all" | "one";
export type ToastTone = "info" | "success" | "error";

export interface QueueEntry {
  /** Stable per-queue identity (a track can be queued more than once). */
  key: string;
  track: Track;
  /** Zero-based position inside the source deck; `null` for manually queued tracks. */
  pos: number | null;
  manual: boolean;
}

export interface ShuffleFilters {
  library_id?: string | null;
  genre?: string | null;
  artist_id?: string | null;
  album_id?: string | null;
  playlist_id?: string | null;
  lossless_only?: boolean;
  favorites_only?: boolean;
  start_track_id?: string | null;
}

export type PlaySource =
  | {
      kind: "shuffle";
      label: string;
      sessionId: string;
      seed: number;
      mode: ShuffleMode;
      total: number;
      nextOffset: number;
      /** The server has no further tracks past `nextOffset`. */
      exhausted: boolean;
      request: ShuffleRequest;
    }
  | { kind: "query"; label: string; total: number; nextOffset: number; exhausted: boolean; query: TrackQuery }
  | { kind: "list"; label: string; total: number };

/** Sources that page further tracks in from the server. */
type LazySource = Exclude<PlaySource, { kind: "list" }>;

/** How a page fetch ended: `failed` is a network/server error, never "the deck ran out". */
type PageResult = "loaded" | "failed" | "stale";

export interface PlayerState {
  queue: QueueEntry[];
  /** Index of the current entry, `-1` when nothing is loaded. */
  index: number;
  source: PlaySource | null;
  playing: boolean;
  buffering: boolean;
  /** A shuffle deck is being dealt by the server. */
  starting: boolean;
  repeat: RepeatMode;
  /** Preferred shuffle algorithm for new decks. */
  shuffleMode: ShuffleMode;
  /** Preferred stream quality. */
  quality: AudioQuality;
  /** Quality the current track is actually streaming at (differs after an automatic transcode fallback). */
  activeQuality: AudioQuality;
  volume: number;
  muted: boolean;
  queueOpen: boolean;
}

export interface AudioProgress {
  currentTime: number;
  duration: number;
  buffered: number;
}

export interface QueryPlayback {
  query: TrackQuery;
  total: number;
  /** A contiguous run of the query's results… */
  tracks: Track[];
  /** …starting at this offset of the full result set. */
  baseOffset: number;
  /** Index inside `tracks` to start from. */
  index: number;
  label: string;
}

const STORE = {
  volume: "bopfin.audio.volume",
  muted: "bopfin.audio.muted",
  quality: "bopfin.audio.quality",
  repeat: "bopfin.audio.repeat",
  shuffleMode: "bopfin.audio.shuffleMode",
};

const QUALITIES: AudioQuality[] = ["original", "opus-192", "opus-128", "aac-192"];
const REPEATS: RepeatMode[] = ["off", "all", "one"];

function pick<T>(value: unknown, allowed: T[], fallback: T): T {
  return allowed.includes(value as T) ? (value as T) : fallback;
}

let entrySeq = 0;

function makeEntries(tracks: Track[], startPos: number | null, manual = false): QueueEntry[] {
  return tracks.map((track, i) => ({
    key: `q${++entrySeq}`,
    track,
    pos: startPos === null ? null : startPos + i,
    manual,
  }));
}

/** Where the deck's cursor sits after `deck`, a slice that started at `base`. */
function deckCursor(deck: ShuffleResponse, base: number): { nextOffset: number; exhausted: boolean } {
  const nextOffset = deck.next_offset ?? base + deck.tracks.length;
  return {
    nextOffset,
    exhausted: deck.exhausted === true || deck.tracks.length === 0 || nextOffset >= deck.total_tracks,
  };
}

export function shuffleModeLabel(mode: ShuffleMode): string {
  return mode === "smart" ? "Smart Shuffle" : "Pure Random";
}

/** `Track 14 / 1,697 • Smart Shuffle` for decks, `Track 3 / 12 • Album` otherwise. */
export function deckSummary(state: PlayerState): { position: number; total: number; label: string } | null {
  const { source, queue, index } = state;
  if (!source || index < 0) return null;
  let pos: number | null = null;
  for (let i = index; i >= 0 && pos === null; i--) pos = queue[i].pos;
  return {
    position: (pos ?? 0) + 1,
    total: Math.max(source.total, 1),
    label: source.kind === "shuffle" ? shuffleModeLabel(source.mode) : source.label,
  };
}

/** A shuffle deck the server is dealing right now. */
interface PendingDeal {
  /** The mode it was asked for, which is what the deck will be once it lands. */
  mode: ShuffleMode;
  /** Asks for the same deal again in another mode; that supersedes this one. */
  redo: (mode: ShuffleMode) => Promise<void>;
}

interface LoadOptions {
  autoplay: boolean;
  /** A new listen (resets scrobble accounting) rather than a quality switch / retry. */
  fresh: boolean;
  startAt?: number;
  quality?: AudioQuality;
}

export class AudioEngine {
  readonly audio: HTMLAudioElement;
  notify: (message: string, tone?: ToastTone) => void = () => undefined;

  private state: PlayerState;
  private progress: AudioProgress = { currentTime: 0, duration: 0, buffered: 0 };
  private readonly stateListeners = new Set<() => void>();
  private readonly progressListeners = new Set<() => void>();

  /** Bumped whenever the play source is replaced; stale async work checks it and bails. */
  private sourceToken = 0;
  /**
   * Bumped whenever the user takes hold of the transport: pause (which is also how a movie
   * takes over), picking a track, stop, clearing the queue. Async work that resolves under a
   * newer generation may still update the queue, but must never start playback by itself.
   */
  private transportGen = 0;
  private fetching: Promise<PageResult> | null = null;
  /** Set exactly while `state.starting` is true; see `replaceSource`. */
  private pendingDeal: PendingDeal | null = null;
  private readonly mediaActions = new Set<MediaSessionAction>();
  private listened = 0;
  private scrobbled = false;
  private lastTime = 0;
  private resumeAt: number | null = null;
  private triedFallback = false;
  private errorStreak = 0;

  constructor() {
    const audio = document.createElement("audio");
    audio.preload = "auto";
    audio.hidden = true;
    this.audio = audio;

    const volume = clamp(Number(readStored<number>(STORE.volume, 1)) || 0, 0, 1);
    const muted = readStored<boolean>(STORE.muted, false) === true;
    const quality = pick(readStored<unknown>(STORE.quality, "original"), QUALITIES, "original");
    audio.volume = volume;
    audio.muted = muted;

    this.state = {
      queue: [],
      index: -1,
      source: null,
      playing: false,
      buffering: false,
      starting: false,
      repeat: pick(readStored<unknown>(STORE.repeat, "off"), REPEATS, "off"),
      shuffleMode: pick<ShuffleMode>(readStored<unknown>(STORE.shuffleMode, "smart"), ["smart", "uniform"], "smart"),
      quality,
      activeQuality: quality,
      volume,
      muted,
      queueOpen: false,
    };

    audio.addEventListener("timeupdate", this.onTimeUpdate);
    audio.addEventListener("durationchange", this.onMetadata);
    audio.addEventListener("loadedmetadata", this.onMetadata);
    audio.addEventListener("progress", this.syncProgress);
    audio.addEventListener("seeked", this.onSeeked);
    audio.addEventListener("waiting", () => this.set({ buffering: true }));
    audio.addEventListener("canplay", () => this.set({ buffering: false }));
    audio.addEventListener("playing", this.onPlaying);
    audio.addEventListener("play", () => this.set({ playing: true }));
    audio.addEventListener("pause", this.onPause);
    audio.addEventListener("ended", () => void this.next(true));
    audio.addEventListener("error", this.onError);
  }

  // ── Store plumbing ─────────────────────────────────────────────────────────

  subscribe = (listener: () => void): (() => void) => {
    this.stateListeners.add(listener);
    return () => this.stateListeners.delete(listener);
  };

  getState = (): PlayerState => this.state;

  subscribeProgress = (listener: () => void): (() => void) => {
    this.progressListeners.add(listener);
    return () => this.progressListeners.delete(listener);
  };

  getProgress = (): AudioProgress => this.progress;

  get current(): QueueEntry | null {
    return this.state.queue[this.state.index] ?? null;
  }

  private set(patch: Partial<PlayerState>): void {
    const keys = Object.keys(patch) as (keyof PlayerState)[];
    if (keys.every((key) => this.state[key] === patch[key])) return;
    this.state = { ...this.state, ...patch };
    for (const listener of this.stateListeners) listener();
  }

  private setProgress(progress: AudioProgress): void {
    this.progress = progress;
    for (const listener of this.progressListeners) listener();
  }

  /** Attach to the document and the OS media controls. Idempotent. */
  mount(): void {
    if (!this.audio.isConnected) document.body.appendChild(this.audio);
    this.bindMediaSession();
  }

  unmount(): void {
    this.stop();
    this.unbindMediaSession();
    this.audio.remove();
  }

  // ── Starting playback ──────────────────────────────────────────────────────

  /** Plays a fixed list (album, artist, playlist, search result). */
  playTracks = (tracks: Track[], startIndex = 0, label = "Queue"): void => {
    if (tracks.length === 0) return;
    this.replaceSource();
    this.transportGen += 1;
    const queue = makeEntries(tracks, 0);
    const index = clamp(startIndex, 0, queue.length - 1);
    this.set({ queue, index, source: { kind: "list", label, total: queue.length } });
    this.load(queue[index], { autoplay: true, fresh: true });
  };

  /** Plays through a server-side track query in order, paging further results in as the queue drains. */
  playQuery = ({ query, total, tracks, baseOffset, index, label }: QueryPlayback): void => {
    if (tracks.length === 0) return;
    this.replaceSource();
    this.transportGen += 1;
    const queue = makeEntries(tracks, baseOffset);
    const start = clamp(index, 0, queue.length - 1);
    this.set({
      queue,
      index: start,
      source: { kind: "query", label, total, nextOffset: baseOffset + tracks.length, exhausted: false, query },
    });
    this.load(queue[start], { autoplay: true, fresh: true });
    void this.ensureAhead();
  };

  /**
   * True library-wide shuffle: the server deals one seeded permutation of every
   * matching track and we walk it slice by slice, so nothing repeats until the
   * whole deck has been played.
   */
  startShuffle = (filters: ShuffleFilters = {}, label = "Entire Library"): Promise<void> =>
    this.deal(filters, label, this.state.shuffleMode, ++this.transportGen);

  /** `gen` as for `redeal`: asking again in another mode must not undo a pause made since. */
  private async deal(filters: ShuffleFilters, label: string, mode: ShuffleMode, gen: number): Promise<void> {
    const request: ShuffleRequest = {
      mode,
      seed: null,
      library_id: filters.library_id ?? null,
      genre: filters.genre ?? null,
      artist_id: filters.artist_id ?? null,
      album_id: filters.album_id ?? null,
      playlist_id: filters.playlist_id ?? null,
      lossless_only: filters.lossless_only ?? false,
      favorites_only: filters.favorites_only ?? false,
      start_track_id: filters.start_track_id ?? null,
      limit: SLICE,
    };
    const token = this.replaceSource({ mode, redo: (next) => this.deal(filters, label, next, gen) });
    try {
      const deck = await api.shuffle(request);
      if (token !== this.sourceToken) return;
      if (deck.tracks.length === 0) {
        this.endDeal();
        this.notify("No tracks match this shuffle.");
        return;
      }
      this.applyDeck(deck, request, label, false, gen);
    } catch (cause) {
      if (token !== this.sourceToken) return;
      this.endDeal();
      this.notify(errorMessage(cause, "Couldn't start the shuffle."), "error");
    }
  }

  /** Deals a brand-new permutation. The current track keeps playing and becomes card one. */
  reshuffle = (mode: ShuffleMode | null = null, keepCurrent = true): Promise<void> =>
    this.redeal(mode, keepCurrent, this.transportGen);

  /**
   * `gen` is the transport generation the caller started under, so a deck that lands after
   * the user paused (or opened a movie) is adopted without starting playback.
   */
  private async redeal(mode: ShuffleMode | null, keepCurrent: boolean, gen: number): Promise<void> {
    const source = this.state.source;
    if (source?.kind !== "shuffle") return;
    // "The deck's own mode" means the one already being dealt, when this supersedes a mode switch.
    const requested = mode ?? this.pendingDeal?.mode ?? null;
    // Also drops any page of the old session that is still in flight.
    const token = this.replaceSource({
      mode: requested ?? source.mode,
      redo: (next) => this.redeal(next, keepCurrent, gen),
    });
    const keepId = keepCurrent ? (this.current?.track.id ?? null) : null;
    try {
      let deck: ShuffleResponse;
      try {
        deck = await api.reshuffle(source.sessionId, { mode: requested, keep_current_track_id: keepId, limit: SLICE });
      } catch (cause) {
        // The session can expire (server restart); deal a fresh deck with the same filters.
        if (!(cause instanceof ApiError) || cause.status !== 404) throw cause;
        deck = await api.shuffle({ ...source.request, mode: requested ?? source.mode, seed: null, start_track_id: keepId });
      }
      if (token !== this.sourceToken) return;
      if (deck.tracks.length === 0) {
        this.endDeal();
        return;
      }
      this.applyDeck(deck, source.request, source.label, keepCurrent, gen);
      if (keepCurrent) this.notify(`Deck reshuffled · ${formatCount(deck.total_tracks)} tracks`, "success");
    } catch (cause) {
      if (token !== this.sourceToken) return;
      this.endDeal();
      this.notify(errorMessage(cause, "Couldn't reshuffle."), "error");
    }
  }

  setShuffleMode = (mode: ShuffleMode): void => {
    writeStored(STORE.shuffleMode, mode);
    this.set({ shuffleMode: mode });
    // A deal in flight decides what the deck becomes, so it is what the choice is compared
    // against. Going smart → uniform → smart must supersede the uniform deal even though the
    // deck still on screen is smart, or that deal would land under a "Smart Shuffle" setting.
    const pending = this.pendingDeal;
    if (pending) {
      if (pending.mode !== mode) void pending.redo(mode);
      return;
    }
    const source = this.state.source;
    if (source?.kind === "shuffle" && source.mode !== mode) void this.reshuffle(mode);
  };

  /**
   * Every change of play source goes through here: it invalidates all async work in flight
   * (deals, reshuffles, page fetches). A cancelled deal returns without touching state, so
   * this is also the one place that settles `starting`: true only for the deal now beginning,
   * and never left over from one that was superseded, cleared or stopped.
   */
  private replaceSource(dealing: PendingDeal | null = null): number {
    const token = ++this.sourceToken;
    this.fetching = null;
    this.pendingDeal = dealing;
    this.set({ starting: dealing !== null });
    return token;
  }

  /** The current deal ended without a deck (it failed, or matched nothing): the old source carries on. */
  private endDeal(): void {
    this.pendingDeal = null;
    this.set({ starting: false });
  }

  /**
   * Installs a freshly dealt deck. Every deal (reshuffles included) is a new, immutable
   * server session, so its `session_id` is always adopted and pages of the previous
   * session are invalidated.
   */
  private applyDeck(deck: ShuffleResponse, request: ShuffleRequest, label: string, keepCurrent: boolean, gen: number): void {
    this.replaceSource();
    // The user paused, opened a movie or picked a track while the deck was being dealt:
    // the queue adopts the deck, but the transport stays exactly as they left it.
    const interrupted = gen !== this.transportGen;
    const keep = keepCurrent || (interrupted && this.state.playing) ? this.current : null;
    let queue: QueueEntry[];
    if (keep && deck.tracks[0]?.id === keep.track.id) {
      queue = [{ ...keep, pos: deck.offset, manual: false }, ...makeEntries(deck.tracks.slice(1), deck.offset + 1)];
    } else if (keep) {
      queue = [{ ...keep, pos: null, manual: false }, ...makeEntries(deck.tracks, deck.offset)];
    } else {
      queue = makeEntries(deck.tracks, deck.offset);
    }
    this.set({
      queue,
      index: 0,
      source: {
        kind: "shuffle",
        label,
        sessionId: deck.session_id,
        seed: deck.seed,
        mode: deck.mode,
        total: deck.total_tracks,
        ...deckCursor(deck, deck.offset),
        request: { ...request, mode: deck.mode },
      },
    });
    if (!keep) this.load(queue[0], { autoplay: !interrupted, fresh: true });
  }

  /**
   * Pages the next slice of the deck/query in before the queue runs dry. Resolves to how the
   * fetch ended; `null` means there was nothing to fetch (queue still long, or source exhausted).
   */
  private ensureAhead(): Promise<PageResult> | null {
    const { source, queue, index } = this.state;
    if (!source || source.kind === "list") return null;
    if (source.exhausted || source.nextOffset >= source.total) return null;
    if (queue.length - 1 - index > PREFETCH_AHEAD) return null;
    if (this.fetching) return this.fetching;

    const token = this.sourceToken;
    const offset = source.nextOffset;
    const run = async (): Promise<PageResult> => {
      try {
        let tracks: Track[];
        let total: number;
        let next: LazySource;
        let startPos = offset;
        if (source.kind === "shuffle") {
          let deck: ShuffleResponse;
          try {
            deck = await api.shuffleSlice(source.sessionId, offset, SLICE);
          } catch (cause) {
            if (!(cause instanceof ApiError) || cause.status !== 404) throw cause;
            // The session expired (server restart): carry on with a fresh deck.
            deck = await api.shuffle({ ...source.request, seed: null, start_track_id: null });
            startPos = deck.offset;
          }
          tracks = deck.tracks;
          total = deck.total_tracks;
          next = { ...source, sessionId: deck.session_id, seed: deck.seed, ...deckCursor(deck, startPos) };
        } else {
          const page = await api.tracks({ ...source.query, limit: SLICE, offset });
          tracks = page.items;
          total = page.total;
          const nextOffset = offset + tracks.length;
          next = { ...source, nextOffset, exhausted: tracks.length === 0 || nextOffset >= total };
        }
        if (token !== this.sourceToken) return "stale";
        this.set({
          queue: [...this.state.queue, ...makeEntries(tracks, startPos)],
          // An empty slice means the source is exhausted, whatever the total claimed.
          source: { ...next, total: tracks.length === 0 ? next.nextOffset : total },
        });
        return "loaded";
      } catch {
        // Offline or the server hiccuped: the next skip retries.
        return token === this.sourceToken ? "failed" : "stale";
      } finally {
        if (token === this.sourceToken) this.fetching = null;
      }
    };
    this.fetching = run();
    return this.fetching;
  }

  // ── Transport ──────────────────────────────────────────────────────────────

  private load(entry: QueueEntry | undefined, options: LoadOptions): void {
    const audio = this.audio;
    if (!entry) return;
    const quality = options.quality ?? this.state.quality;
    const startAt = options.startAt && options.startAt > 1 ? options.startAt : 0;
    if (options.fresh) {
      this.listened = 0;
      this.scrobbled = false;
      this.triedFallback = false;
    }
    this.resumeAt = startAt > 0 ? startAt : null;
    this.lastTime = startAt;
    audio.src = audioStreamUrl(entry.track.id, quality);
    audio.load();
    this.setProgress({ currentTime: startAt, duration: entry.track.duration_sec, buffered: 0 });
    this.set({ activeQuality: quality, playing: options.autoplay, buffering: options.autoplay });
    this.updateMediaMetadata(entry.track);
    if (options.autoplay) this.resume();
  }

  private resume(): void {
    this.audio.play().catch((cause: unknown) => {
      // AbortError: superseded by a newer load. NotAllowedError: the browser wants a user gesture.
      if (cause instanceof DOMException && cause.name === "NotAllowedError") {
        this.set({ playing: false, buffering: false });
      }
    });
  }

  private goTo(index: number, autoplay = true): void {
    const entry = this.state.queue[index];
    if (!entry) return;
    this.set({ index });
    this.load(entry, { autoplay, fresh: true });
    void this.ensureAhead();
  }

  /** Stops the element as well as the state, so the two can never disagree. */
  private halt(): void {
    this.audio.pause();
    this.set({ playing: false, buffering: false });
  }

  play = (): void => {
    const entry = this.current;
    if (!entry) return;
    this.set({ playing: true });
    if (!this.audio.currentSrc && !this.audio.src) {
      this.load(entry, { autoplay: true, fresh: true });
    } else {
      this.resume();
    }
  };

  /** Also what the Cinema Player calls when a movie takes over the speakers. */
  pause = (): void => {
    this.transportGen += 1;
    this.halt();
  };

  toggle = (): void => {
    if (this.state.playing) this.pause();
    else this.play();
  };

  /** `auto` is the element reaching the end of a track; anything else is the user skipping. */
  next = (auto = false): Promise<void> => {
    if (!auto) this.transportGen += 1;
    return this.advance(auto);
  };

  private async advance(auto: boolean): Promise<void> {
    const { queue, index, repeat } = this.state;
    if (index < 0) return;
    if (auto && repeat === "one") {
      this.load(queue[index], { autoplay: true, fresh: true });
      return;
    }
    if (index + 1 < queue.length) {
      this.goTo(index + 1);
      return;
    }
    const gen = this.transportGen;
    const pending = this.ensureAhead();
    if (pending) {
      const token = this.sourceToken;
      const key = queue[index].key;
      this.set({ buffering: true });
      const result = await pending;
      if (token !== this.sourceToken) return;
      const interrupted = gen !== this.transportGen;
      // The user picked another track, or resumed this one, while the page loaded: leave them to it.
      if (interrupted && (this.state.playing || this.current?.key !== key)) return;
      if (this.state.index + 1 < this.state.queue.length) {
        // After a pause (or a movie taking over) the next track is cued up, silent.
        this.goTo(this.state.index + 1, !interrupted);
        return;
      }
      if (result === "failed") {
        // Not the end of the deck: nothing wraps or reshuffles, and the next skip retries the page.
        if (this.audio.paused || this.audio.ended) this.halt();
        else this.set({ buffering: false });
        this.notify("Couldn't load the next tracks. Try again in a moment.", "error");
        return;
      }
    }
    // The whole deck / queue has been played.
    if (this.state.repeat === "all") {
      if (this.state.source?.kind === "shuffle") await this.redeal(null, false, gen);
      else this.goTo(0, gen === this.transportGen);
      return;
    }
    this.halt();
    if (!auto) this.notify("That's the end of the queue.");
  }

  previous = (): void => {
    const { index } = this.state;
    if (index < 0) return;
    this.transportGen += 1;
    if (this.audio.currentTime > 3 || index === 0) this.seek(0);
    else this.goTo(index - 1);
  };

  seek = (seconds: number): void => {
    if (!this.current) return;
    const target = clamp(seconds, 0, Math.max(0, this.duration() - 0.25));
    try {
      this.audio.currentTime = target;
    } catch {
      return; // Not seekable yet (still opening a transcoded stream).
    }
    this.lastTime = target;
    this.setProgress({ ...this.progress, currentTime: target });
  };

  seekBy = (delta: number): void => this.seek(this.audio.currentTime + delta);

  jumpTo = (key: string): void => {
    const index = this.state.queue.findIndex((entry) => entry.key === key);
    if (index === -1) return;
    this.transportGen += 1;
    this.goTo(index);
  };

  // ── Queue editing ──────────────────────────────────────────────────────────

  playNext = (tracks: Track[]): void => this.enqueue(tracks, true);

  addToQueue = (tracks: Track[]): void => this.enqueue(tracks, false);

  private enqueue(tracks: Track[], immediately: boolean): void {
    if (tracks.length === 0) return;
    const { queue, index } = this.state;
    if (index < 0) {
      this.playTracks(tracks, 0, "Queue");
      return;
    }
    // "Add to queue" lands behind anything already queued by hand, ahead of the deck.
    let at = index + 1;
    if (!immediately) while (queue[at]?.manual) at++;
    const entries = makeEntries(tracks, null, true);
    this.set({ queue: [...queue.slice(0, at), ...entries, ...queue.slice(at)] });
    const what = tracks.length === 1 ? `“${tracks[0].title}”` : `${formatCount(tracks.length)} tracks`;
    this.notify(immediately ? `${what} will play next` : `Added ${what} to the queue`, "success");
  }

  removeFromQueue = (key: string): void => {
    const { queue, index } = this.state;
    const at = queue.findIndex((entry) => entry.key === key);
    if (at === -1) return;
    const next = queue.filter((entry) => entry.key !== key);
    if (at < index) {
      this.set({ queue: next, index: index - 1 });
    } else if (at > index) {
      this.set({ queue: next });
    } else if (next.length === 0) {
      this.stop();
    } else {
      this.transportGen += 1;
      const nextIndex = Math.min(index, next.length - 1);
      this.set({ queue: next, index: nextIndex });
      this.load(next[nextIndex], { autoplay: this.state.playing, fresh: true });
    }
  };

  /** A deleted file is gone from every occurrence, including manually queued copies. */
  removeTrack = async (trackId: string): Promise<void> => {
    const { queue, index, source, playing, repeat } = this.state;
    // A pending page or deal may still contain the deleted song.
    this.replaceSource();
    if (!source || index < 0) return;

    const remaining: QueueEntry[] = [];
    let before = 0;
    let removedPositions = 0;
    for (const [i, entry] of queue.entries()) {
      if (entry.track.id === trackId) {
        if (i < index) before++;
        if (entry.pos !== null && source.kind !== "shuffle") removedPositions++;
      } else if (entry.pos !== null && removedPositions > 0) {
        remaining.push({ ...entry, pos: entry.pos - removedPositions });
      } else {
        remaining.push(entry);
      }
    }

    // Live queries shift left on deletion. Immutable shuffle decks keep their
    // original offsets and the server skips missing IDs when paging.
    let nextSource = source;
    if (source.kind === "query") {
      nextSource = { ...source, total: source.total - removedPositions, nextOffset: source.nextOffset - removedPositions };
    } else if (source.kind === "list") {
      nextSource = { ...source, total: source.total - removedPositions };
    }

    const nextIndex = index - before;
    const currentRemoved = this.current?.track.id === trackId;
    if (nextIndex < remaining.length) {
      this.set({ queue: remaining, index: nextIndex, source: nextSource });
      if (currentRemoved) {
        this.transportGen += 1;
        this.load(remaining[nextIndex], { autoplay: playing, fresh: true });
      }
      void this.ensureAhead();
      return;
    }

    // The loaded slice ran out. Release the deleted audio immediately and try
    // the next server page before deciding that the queue is finished.
    this.stop();
    if (nextSource.kind !== "list" && !nextSource.exhausted && nextSource.nextOffset < nextSource.total) {
      const token = this.sourceToken;
      const gen = this.transportGen;
      this.set({ source: nextSource });
      const result = await this.ensureAhead();
      if (token !== this.sourceToken) return;
      if (result === "loaded" && this.state.queue.length > 0) {
        this.set({ queue: [...remaining, ...this.state.queue] });
        this.goTo(remaining.length, playing && gen === this.transportGen);
      } else {
        this.stop();
        if (result === "failed") this.notify("Couldn't load the next tracks.", "error");
      }
    } else if (remaining.length > 0 && repeat === "all") {
      this.set({ queue: remaining, source: nextSource });
      this.goTo(0, playing);
    }
  };

  /** Drops everything after the current track and stops the deck from refilling. */
  clearUpcoming = (): void => {
    const { queue, index, source } = this.state;
    if (index < 0 || !source) return;
    this.replaceSource();
    this.transportGen += 1;
    const kept = queue.slice(0, index + 1);
    this.set({ queue: kept, source: { kind: "list", label: source.label, total: kept.length } });
  };

  /** Stops playback and dismisses the player bar. */
  stop = (): void => {
    this.replaceSource();
    this.transportGen += 1;
    this.audio.pause();
    this.audio.removeAttribute("src");
    this.audio.load();
    this.setProgress({ currentTime: 0, duration: 0, buffered: 0 });
    this.set({ queue: [], index: -1, source: null, playing: false, buffering: false, queueOpen: false });
    if ("mediaSession" in navigator) {
      navigator.mediaSession.metadata = null;
      navigator.mediaSession.playbackState = "none";
    }
  };

  // ── Preferences ────────────────────────────────────────────────────────────

  setVolume = (volume: number): void => {
    const value = clamp(volume, 0, 1);
    this.audio.volume = value;
    this.audio.muted = false;
    writeStored(STORE.volume, value);
    writeStored(STORE.muted, false);
    this.set({ volume: value, muted: false });
  };

  toggleMute = (): void => {
    const muted = !this.state.muted;
    this.audio.muted = muted;
    writeStored(STORE.muted, muted);
    this.set({ muted });
  };

  cycleRepeat = (): void => {
    const repeat = REPEATS[(REPEATS.indexOf(this.state.repeat) + 1) % REPEATS.length];
    writeStored(STORE.repeat, repeat);
    this.set({ repeat });
  };

  setQuality = (quality: AudioQuality): void => {
    writeStored(STORE.quality, quality);
    const changed = quality !== this.state.activeQuality;
    this.set({ quality });
    const entry = this.current;
    if (entry && changed) {
      this.triedFallback = false;
      this.load(entry, { autoplay: this.state.playing, fresh: false, startAt: this.audio.currentTime, quality });
    }
  };

  setQueueOpen = (queueOpen: boolean): void => this.set({ queueOpen });

  // ── Media element events ───────────────────────────────────────────────────

  private duration(): number {
    const native = this.audio.duration;
    if (Number.isFinite(native) && native > 0) return native;
    return this.current?.track.duration_sec ?? 0;
  }

  private bufferedEnd(): number {
    const ranges = this.audio.buffered;
    return ranges.length > 0 ? ranges.end(ranges.length - 1) : 0;
  }

  private syncProgress = (): void => {
    this.setProgress({
      currentTime: this.audio.currentTime,
      duration: this.duration(),
      buffered: this.bufferedEnd(),
    });
  };

  private onTimeUpdate = (): void => {
    const time = this.audio.currentTime;
    const delta = time - this.lastTime;
    // Only real listening counts: seeks and stalls produce deltas outside this window.
    if (delta > 0 && delta < 2 && !this.audio.paused) this.listened += delta;
    this.lastTime = time;
    this.syncProgress();
    this.maybeScrobble();
  };

  /** A play counts once 30 seconds or half the track has been heard, whichever comes first. */
  private maybeScrobble(): void {
    const entry = this.current;
    if (!entry || this.scrobbled) return;
    const duration = this.duration();
    const threshold = duration > 0 ? Math.min(30, duration * 0.5) : 30;
    if (this.listened < threshold) return;
    this.scrobbled = true;
    api.scrobble(entry.track.id).catch(() => undefined);
  }

  private onMetadata = (): void => {
    if (this.resumeAt !== null && this.audio.readyState >= 1) {
      const target = this.resumeAt;
      this.resumeAt = null;
      try {
        this.audio.currentTime = target;
      } catch {
        // Transcoded streams are not seekable; the track simply restarts.
      }
    }
    this.syncProgress();
    this.updatePositionState();
  };

  private onSeeked = (): void => {
    this.lastTime = this.audio.currentTime;
    this.updatePositionState();
  };

  private onPlaying = (): void => {
    this.errorStreak = 0;
    this.set({ playing: true, buffering: false });
    if ("mediaSession" in navigator) navigator.mediaSession.playbackState = "playing";
    this.updatePositionState();
  };

  private onPause = (): void => {
    // The element also pauses itself at the end of a track, right before `ended`.
    if (this.audio.ended) return;
    this.set({ playing: false, buffering: false });
    if ("mediaSession" in navigator) navigator.mediaSession.playbackState = "paused";
  };

  private onError = (): void => {
    const entry = this.current;
    if (!entry || !this.audio.error || !this.audio.getAttribute("src")) return;

    // Formats the browser can't decode natively (ALAC, APE, WavPack, DSD, WMA…) get a transparent transcode.
    if (this.state.activeQuality === "original" && !this.triedFallback) {
      this.triedFallback = true;
      const fallback: AudioQuality = this.audio.canPlayType('audio/ogg; codecs="opus"') ? "opus-192" : "aac-192";
      this.load(entry, { autoplay: this.state.playing, fresh: false, startAt: this.lastTime, quality: fallback });
      return;
    }

    this.errorStreak += 1;
    this.notify(`Can't play “${entry.track.title}”.`, "error");
    const hasNext = this.state.index + 1 < this.state.queue.length;
    if (this.errorStreak >= MAX_ERROR_STREAK || !hasNext || !this.state.playing) {
      this.set({ playing: false, buffering: false });
      return;
    }
    void this.advance(false);
  };

  // ── Media Session (lock screen, hardware keys, headset buttons) ────────────

  private bindMediaSession(): void {
    if (!("mediaSession" in navigator)) return;
    const handlers: [MediaSessionAction, MediaSessionActionHandler][] = [
      ["play", () => this.play()],
      ["pause", () => this.pause()],
      ["stop", () => this.pause()],
      ["previoustrack", () => this.previous()],
      ["nexttrack", () => void this.next(false)],
      ["seekbackward", (details) => this.seekBy(-(details.seekOffset ?? 10))],
      ["seekforward", (details) => this.seekBy(details.seekOffset ?? 10)],
      [
        "seekto",
        (details) => {
          if (typeof details.seekTime === "number") this.seek(details.seekTime);
        },
      ],
    ];
    for (const [action, handler] of handlers) {
      try {
        navigator.mediaSession.setActionHandler(action, handler);
        this.mediaActions.add(action);
      } catch {
        // This browser doesn't know the action; the others still register.
      }
    }
  }

  /** Hands every OS media control back, so no handler outlives the engine. */
  private unbindMediaSession(): void {
    if (!("mediaSession" in navigator)) return;
    for (const action of this.mediaActions) {
      try {
        navigator.mediaSession.setActionHandler(action, null);
      } catch {
        // Nothing to release.
      }
    }
    this.mediaActions.clear();
  }

  private updateMediaMetadata(track: Track): void {
    if (!("mediaSession" in navigator) || typeof MediaMetadata === "undefined") return;
    navigator.mediaSession.metadata = new MediaMetadata({
      title: track.title,
      artist: track.artist,
      album: track.album,
      artwork: track.art_url
        ? [{ src: new URL(track.art_url, window.location.origin).href, sizes: "512x512" }]
        : [],
    });
  }

  private updatePositionState(): void {
    if (!("mediaSession" in navigator) || typeof navigator.mediaSession.setPositionState !== "function") return;
    const duration = this.duration();
    if (duration <= 0) return;
    try {
      navigator.mediaSession.setPositionState({
        duration,
        position: clamp(this.audio.currentTime, 0, duration),
        playbackRate: this.audio.playbackRate || 1,
      });
    } catch {
      // Some browsers reject position state for streams of unknown length.
    }
  }
}
