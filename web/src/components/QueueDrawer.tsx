import { Dices, ListX, Pause, Play, RefreshCw, Repeat, Repeat1, SkipBack, SkipForward, Sparkles, Square, X } from "lucide-react";
import { AUDIO_QUALITIES } from "../api/client";
import type { ShuffleMode } from "../api/types";
import type { QueueEntry } from "../lib/audioEngine";
import { formatClock, formatCount } from "../lib/format";
import { useAudioEngine, useAudioPlayer, useAudioProgress } from "../context/AudioPlayerContext";
import { DeckCounter, StreamPill } from "./AudioPlayerBar";
import { MediaArt } from "./MediaArt";
import { EqBars, TrackMenu } from "./TrackRow";
import { FavoriteButton, Scrubber, Segmented, cx, useEscape } from "./ui";

/** Upcoming rows rendered at once; the rest of the deck is summarised. */
const VISIBLE_UPCOMING = 100;

const SHUFFLE_OPTIONS: { id: ShuffleMode; label: string; icon: typeof Sparkles; title: string }[] = [
  { id: "smart", label: "Smart", icon: Sparkles, title: "Artist-spaced shuffle: the same artist never clusters" },
  { id: "uniform", label: "Pure Random", icon: Dices, title: "Uniform Fisher–Yates over every matching track" },
];

function QueueRow({ entry, onJump, onRemove }: { entry: QueueEntry; onJump: () => void; onRemove: () => void }) {
  const { track } = entry;
  return (
    <li className="group/q flex items-center gap-3 rounded-lg px-2 py-1.5 transition-colors hover:bg-lilac">
      <button type="button" onClick={onJump} className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left" aria-label={`Play ${track.title}`}>
        <MediaArt src={track.art_url} title={track.album} variant="album" className="size-10 shrink-0 rounded-lg" />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm font-medium text-ink">{track.title}</span>
          <span className="block truncate text-xs text-muted">
            {entry.manual && <span className="mr-1.5 font-semibold text-violet">Queued</span>}
            {track.artist}
          </span>
        </span>
        <span className="font-mono text-xs text-muted tabular-nums">{formatClock(track.duration_sec)}</span>
      </button>
      <TrackMenu track={track} />
      <button
        type="button"
        onClick={onRemove}
        className="icon-btn size-7 cursor-pointer opacity-0 group-hover/q:opacity-100 focus-visible:opacity-100"
        aria-label={`Remove ${track.title} from the queue`}
      >
        <X className="size-3.5" aria-hidden />
      </button>
    </li>
  );
}

/** Mobile gets full transport here, since the compact bar only has play / next. */
function DrawerTransport() {
  const engine = useAudioEngine();
  const { playing, repeat } = useAudioPlayer();
  const { currentTime, duration, buffered } = useAudioProgress();
  const RepeatIcon = repeat === "one" ? Repeat1 : Repeat;
  return (
    <div className="mt-4 md:hidden">
      <Scrubber value={currentTime} max={duration} buffered={buffered} onSeek={engine.seek} tooltip={formatClock} label="Seek" keyStep={5} />
      <div className="flex justify-between font-mono text-[11px] text-muted tabular-nums">
        <span>{formatClock(currentTime)}</span>
        <span>{formatClock(duration)}</span>
      </div>
      <div className="mt-1 flex items-center justify-center gap-4">
        <button type="button" onClick={engine.previous} className="icon-btn size-11 cursor-pointer" aria-label="Previous track">
          <SkipBack className="size-6 fill-current" aria-hidden />
        </button>
        <button type="button" onClick={engine.toggle} className="flex size-14 cursor-pointer items-center justify-center rounded-full bg-primary text-on-primary active:scale-95" aria-label={playing ? "Pause" : "Play"}>
          {playing ? <Pause className="size-6 fill-current" aria-hidden /> : <Play className="ml-0.5 size-6 fill-current" aria-hidden />}
        </button>
        <button type="button" onClick={() => void engine.next(false)} className="icon-btn size-11 cursor-pointer" aria-label="Next track">
          <SkipForward className="size-6 fill-current" aria-hidden />
        </button>
        <button type="button" onClick={engine.cycleRepeat} className={cx("icon-btn size-11 cursor-pointer", repeat !== "off" && "text-violet")} aria-label={`Repeat: ${repeat}`}>
          <RepeatIcon className="size-5" aria-hidden />
        </button>
      </div>
    </div>
  );
}

/** Slide-over queue: what is playing, what is next, and the controls for the shuffle deck. */
export function QueueDrawer() {
  const engine = useAudioEngine();
  const player = useAudioPlayer();
  const { queueOpen, current, queue, index, source, playing, starting, shuffleMode, quality } = player;

  useEscape(() => engine.setQueueOpen(false), queueOpen);
  if (!queueOpen || !current) return null;

  const upcoming = queue.slice(index + 1, index + 1 + VISIBLE_UPCOMING);
  const loadedAhead = queue.length - index - 1;
  const stillInDeck = source && source.kind !== "list" && !source.exhausted ? Math.max(0, source.total - source.nextOffset) : 0;
  const hidden = loadedAhead - upcoming.length + stillInDeck;
  const onDeck = source?.kind === "shuffle";

  return (
    <>
      <button type="button" className="animate-fade-in fixed inset-0 z-[55] cursor-default bg-black/50 sm:bg-black/25" aria-label="Close queue" tabIndex={-1} onClick={() => engine.setQueueOpen(false)} />
      <aside
        className="glass animate-slide-in-right fixed top-2 right-2 bottom-[var(--player-clearance)] z-[60] flex w-[min(420px,100%-1rem)] flex-col overflow-x-hidden overflow-y-auto overscroll-contain rounded-3xl border border-edge shadow-panel md:right-5"
        aria-label="Play queue"
      >
        <header className="border-b border-edge p-5">
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <h2 className="font-display text-xl text-ink">Queue</h2>
              <p className="mt-0.5 truncate text-sm text-muted">
                {onDeck ? "Shuffling " : "Playing "}
                <span className="font-medium text-ink">{source?.label ?? "your queue"}</span>
              </p>
            </div>
            <button type="button" className="icon-btn -mt-1 -mr-2 cursor-pointer" onClick={() => engine.setQueueOpen(false)} aria-label="Close queue">
              <X className="size-5" aria-hidden />
            </button>
          </div>

          <div className="mt-4 flex items-center gap-3">
            <MediaArt src={current.track.art_url} title={current.track.album} variant="album" className="size-16 shrink-0 rounded-lg shadow-lg ring-1 ring-edge" />
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <EqBars playing={playing} className="shrink-0" />
                <span className="truncate font-semibold text-ink">{current.track.title}</span>
              </div>
              <div className="truncate text-sm text-muted">{current.track.artist}</div>
              <div className="mt-1.5 flex items-center gap-2">
                <StreamPill track={current.track} quality={player.activeQuality} />
                <DeckCounter state={player} />
              </div>
            </div>
            <FavoriteButton key={current.track.id} kind="track" id={current.track.id} initial={current.track.favorite} />
            <TrackMenu track={current.track} />
          </div>

          <DrawerTransport />

          <div className="mt-4 flex flex-wrap items-center gap-2">
            <Segmented value={shuffleMode} options={SHUFFLE_OPTIONS} onChange={engine.setShuffleMode} label="Shuffle algorithm" />
            {onDeck && (
              <button type="button" className="btn btn-sm btn-outline cursor-pointer rounded-full" disabled={starting} onClick={() => void engine.reshuffle()}>
                <RefreshCw className={cx("size-3.5", starting && "animate-spin")} aria-hidden />
                Reshuffle
              </button>
            )}
          </div>

          {/* The compact bar has no room for the quality menu. */}
          <label className="mt-3 flex items-center justify-between gap-3 text-xs text-muted md:hidden">
            Streaming quality
            <select className="field w-auto cursor-pointer py-1.5 text-xs" value={quality} onChange={(event) => engine.setQuality(event.target.value as typeof quality)}>
              {AUDIO_QUALITIES.map((option) => (
                <option key={option.id} value={option.id}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
        </header>

        <div className="flex items-center justify-between px-5 pt-4 pb-2">
          <h3 className="text-[11px] font-bold tracking-widest text-muted uppercase">Next up</h3>
          <div className="flex items-center gap-1">
            {loadedAhead > 0 && (
              <button type="button" className="btn btn-sm cursor-pointer text-muted hover:text-violet" onClick={engine.clearUpcoming}>
                <ListX className="size-3.5" aria-hidden />
                Clear
              </button>
            )}
            <button type="button" className="btn btn-sm cursor-pointer text-muted hover:text-violet" onClick={engine.stop} title="Stop playback and close the player">
              <Square className="size-3 fill-current" aria-hidden />
              Stop
            </button>
          </div>
        </div>

        <div className="min-h-32 flex-1 overflow-y-auto overscroll-contain px-3 pb-4">
          {upcoming.length === 0 ? (
            <p className="px-2 py-10 text-center text-sm text-muted">
              {starting ? "Dealing a new deck…" : "Nothing else is queued. Add tracks with “Play next” or start a shuffle."}
            </p>
          ) : (
            <ul>
              {upcoming.map((entry) => (
                <QueueRow key={entry.key} entry={entry} onJump={() => engine.jumpTo(entry.key)} onRemove={() => engine.removeFromQueue(entry.key)} />
              ))}
            </ul>
          )}
          {hidden > 0 && (
            <p className="px-2 pt-4 text-center text-xs text-muted">
              + {formatCount(hidden)} more {onDeck ? "in the deck, dealt as you listen" : "to come"}
            </p>
          )}
        </div>
      </aside>
    </>
  );
}
