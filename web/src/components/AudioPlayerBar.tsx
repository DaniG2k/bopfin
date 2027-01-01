import {
  AudioLines,
  Dices,
  ListMusic,
  Pause,
  Play,
  RefreshCw,
  Repeat,
  Repeat1,
  SkipBack,
  SkipForward,
  Sparkles,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-react";
import { AUDIO_QUALITIES, type AudioQuality } from "../api/client";
import type { Track } from "../api/types";
import { deckSummary, shuffleModeLabel, type PlayerState } from "../lib/audioEngine";
import { audioBadge, formatClock, formatCount } from "../lib/format";
import { Link, routes } from "../lib/router";
import { useAudioEngine, useAudioPlayer, useAudioProgress } from "../context/AudioPlayerContext";
import { useAuth } from "../context/AuthContext";
import { TrackMenu } from "./TrackRow";
import { MediaArt } from "./MediaArt";
import { Dropdown, FavoriteButton, MenuItem, MenuLabel, Pill, Scrubber, Spinner, cx } from "./ui";

const STREAM_LABELS: Record<Exclude<AudioQuality, "original">, string> = {
  "opus-192": "OPUS 192k",
  "opus-128": "OPUS 128k",
  "aac-192": "AAC 192k",
};

/** What is actually reaching the speakers: the source format when direct, the transcode target otherwise. */
export function StreamPill({ track, quality }: { track: Track; quality: AudioQuality }) {
  const source = audioBadge(track);
  if (quality === "original") {
    return (
      <Pill tone={source.tone} title={`${source.title} · bit-perfect direct stream`}>
        {source.label}
      </Pill>
    );
  }
  return (
    <Pill tone="lossy" title={`Transcoded from ${source.label} (${source.title})`}>
      {STREAM_LABELS[quality]}
    </Pill>
  );
}

/** `Track 14 / 1,697 • Smart Shuffle` */
export function DeckCounter({ state, className }: { state: PlayerState; className?: string }) {
  const deck = deckSummary(state);
  if (!deck) return null;
  return (
    <span className={cx("truncate font-mono text-[11px] tracking-wide text-muted", className)} title={state.source?.label}>
      Track <span className="font-semibold text-ink tabular-nums">{formatCount(deck.position)}</span> /{" "}
      <span className="tabular-nums">{formatCount(deck.total)}</span>
      <span className="mx-1.5 text-muted">•</span>
      <span className={state.source?.kind === "shuffle" ? "text-green" : undefined}>{deck.label}</span>
    </span>
  );
}

/** Scrubber + clocks. Isolated so the 4 Hz playhead doesn't re-render the whole bar. */
function SeekRow() {
  const engine = useAudioEngine();
  const { currentTime, duration, buffered } = useAudioProgress();
  return (
    <div className="flex w-full items-center gap-2.5">
      <span className="w-10 text-right font-mono text-[11px] text-muted tabular-nums">{formatClock(currentTime)}</span>
      <Scrubber value={currentTime} max={duration} buffered={buffered} onSeek={engine.seek} tooltip={formatClock} label="Seek" keyStep={5} className="flex-1" />
      <span className="w-10 font-mono text-[11px] text-muted tabular-nums">{formatClock(duration)}</span>
    </div>
  );
}

/** Hairline progress along the top edge of the compact (mobile) bar. */
function ProgressHairline() {
  const { currentTime, duration } = useAudioProgress();
  const ratio = duration > 0 ? Math.min(1, currentTime / duration) : 0;
  return (
    <div className="absolute inset-x-5 top-0 h-1 overflow-hidden rounded-full bg-edge md:hidden" aria-hidden>
      <div className="h-full progress-fill" style={{ width: `${ratio * 100}%` }} />
    </div>
  );
}

function QualityMenu({ quality, activeQuality }: { quality: AudioQuality; activeQuality: AudioQuality }) {
  const engine = useAudioEngine();
  const fellBack = activeQuality !== quality;
  return (
    <Dropdown
      panelClassName="w-64"
      trigger={({ toggle, open }) => (
        <button
          type="button"
          onClick={toggle}
          className={cx("icon-btn cursor-pointer", (open || quality !== "original") && "text-ink", open && "bg-soft")}
          aria-label="Audio quality"
          title="Audio quality"
          aria-haspopup="menu"
          aria-expanded={open}
        >
          <AudioLines className="size-[18px]" aria-hidden />
        </button>
      )}
    >
      {(close) => (
        <>
          <MenuLabel>Streaming quality</MenuLabel>
          {AUDIO_QUALITIES.map((option) => (
            <MenuItem
              key={option.id}
              active={option.id === quality}
              hint={option.hint}
              onSelect={() => {
                close();
                engine.setQuality(option.id);
              }}
            >
              {option.label}
            </MenuItem>
          ))}
          {fellBack && (
            <p className="px-3 pt-1 pb-2 text-xs leading-snug text-violet">
              This track's format can't be decoded by your browser, so it is being transcoded on the fly.
            </p>
          )}
        </>
      )}
    </Dropdown>
  );
}

/**
 * The persistent bottom player. It renders from the global audio engine, so it
 * keeps playing (and keeps its place in the shuffle deck) on every page.
 */
export function AudioPlayerBar() {
  const { isAdmin } = useAuth();
  const engine = useAudioEngine();
  const player = useAudioPlayer();
  const { current, playing, buffering, starting, source, repeat, shuffleMode, volume, muted, queueOpen } = player;

  if (!current) {
    if (!starting) return null;
    return (
      <div className="player-bar flex h-[72px] items-center justify-center gap-3 text-sm font-medium text-ink md:h-[88px]">
        <Spinner className="size-5 text-green" />
        Dealing the shuffle deck…
      </div>
    );
  }

  const { track } = current;
  const onDeck = source?.kind === "shuffle";
  const ModeIcon = shuffleMode === "smart" ? Sparkles : Dices;
  const RepeatIcon = repeat === "one" ? Repeat1 : Repeat;
  const VolumeIcon = muted || volume === 0 ? VolumeX : volume < 0.5 ? Volume1 : Volume2;
  const nextMode = shuffleMode === "smart" ? "uniform" : "smart";

  const playButton = (
    <button
      type="button"
      onClick={engine.toggle}
      className="flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-full bg-primary text-on-primary transition hover:scale-105 active:scale-95"
      aria-label={playing ? "Pause" : "Play"}
    >
      {buffering && playing ? <Spinner className="size-5" /> : playing ? <Pause className="size-5 fill-current" aria-hidden /> : <Play className="ml-0.5 size-5 fill-current" aria-hidden />}
    </button>
  );

  return (
    <div className="player-bar" role="region" aria-label="Music player">
      <ProgressHairline />
      <div className="grid h-[72px] grid-cols-[minmax(0,1fr)_auto] items-center gap-3 px-3 md:h-[88px] md:grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)_minmax(0,1fr)] md:gap-6 md:px-5">
        {/* Now playing */}
        <div className="flex min-w-0 items-center gap-2 lg:gap-3">
          <Link to={routes.album(track.album_id)} className="shrink-0" aria-label={`Open album ${track.album}`}>
            <MediaArt src={track.art_url} title={track.album} variant="album" className="size-12 rounded-xl shadow-card ring-1 ring-edge md:size-14" />
          </Link>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="truncate text-sm font-semibold text-ink">{track.title}</span>
              <span className="hidden shrink-0 lg:inline-flex">
                <StreamPill track={track} quality={player.activeQuality} />
              </span>
            </div>
            <div className="truncate text-xs text-muted">
              <Link to={routes.artist(track.artist_id)} className="transition hover:text-violet hover:underline">
                {track.artist}
              </Link>
              <span className="mx-1 text-muted">—</span>
              <Link to={routes.album(track.album_id)} className="transition hover:text-violet hover:underline">
                {track.album}
              </Link>
            </div>
            <DeckCounter state={player} className="block md:hidden" />
          </div>
          <div className="flex shrink-0 items-center">
            <FavoriteButton key={track.id} kind="track" id={track.id} initial={track.favorite} className="icon-btn hidden shrink-0 sm:inline-flex" />
            {isAdmin && <TrackMenu key={track.id} track={track} />}
          </div>
        </div>

        {/* Transport (desktop) */}
        <div className="hidden flex-col items-center gap-1 md:flex">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => engine.setShuffleMode(nextMode)}
              className={cx("icon-btn cursor-pointer", onDeck && "text-green hover:text-green")}
              aria-label={`Shuffle mode: ${shuffleModeLabel(shuffleMode)}. Switch to ${shuffleModeLabel(nextMode)}`}
              title={
                shuffleMode === "smart"
                  ? "Smart Shuffle — artists are spaced apart across the deck. Click for Pure Random."
                  : "Pure Random — uniform Fisher–Yates over every track. Click for Smart Shuffle."
              }
            >
              <ModeIcon className="size-[18px]" aria-hidden />
            </button>
            <button type="button" onClick={engine.previous} className="icon-btn cursor-pointer" aria-label="Previous track">
              <SkipBack className="size-5 fill-current" aria-hidden />
            </button>
            {playButton}
            <button type="button" onClick={() => void engine.next(false)} className="icon-btn cursor-pointer" aria-label="Next track">
              <SkipForward className="size-5 fill-current" aria-hidden />
            </button>
            <button
              type="button"
              onClick={engine.cycleRepeat}
              className={cx("icon-btn cursor-pointer", repeat !== "off" && "text-violet hover:text-violet")}
              aria-label={`Repeat: ${repeat}`}
              title={repeat === "off" ? "Repeat is off" : repeat === "all" ? (onDeck ? "Repeat: reshuffle and keep going" : "Repeat queue") : "Repeat this track"}
            >
              <RepeatIcon className="size-[18px]" aria-hidden />
            </button>
          </div>
          <SeekRow />
        </div>

        {/* Deck + output (desktop) */}
        <div className="hidden min-w-0 flex-col items-end gap-1 md:flex">
          <div className="flex max-w-full items-center gap-1.5">
            <DeckCounter state={player} />
            {onDeck && (
              <button
                type="button"
                onClick={() => void engine.reshuffle()}
                disabled={starting}
                className="icon-btn size-7 cursor-pointer text-green hover:text-green"
                aria-label="Reshuffle the deck"
                title="Reshuffle — deal a brand-new order (the current track keeps playing)"
              >
                <RefreshCw className={cx("size-3.5", starting && "animate-spin")} aria-hidden />
              </button>
            )}
          </div>
          <div className="flex items-center gap-1">
            <QualityMenu quality={player.quality} activeQuality={player.activeQuality} />
            <button type="button" onClick={engine.toggleMute} className="icon-btn cursor-pointer" aria-label={muted ? "Unmute" : "Mute"}>
              <VolumeIcon className="size-[18px]" aria-hidden />
            </button>
            <Scrubber value={muted ? 0 : volume} max={1} onSeek={engine.setVolume} live label="Volume" fillClassName="bg-violet" keyStep={0.05} className="w-16 lg:w-24" />
            <button
              type="button"
              onClick={() => engine.setQueueOpen(!queueOpen)}
              className={cx("icon-btn ml-1 cursor-pointer", queueOpen && "bg-lilac text-violet")}
              aria-label="Queue"
              aria-pressed={queueOpen}
              title="Queue"
            >
              <ListMusic className="size-[18px]" aria-hidden />
            </button>
          </div>
        </div>

        {/* Transport (mobile) */}
        <div className="flex items-center gap-1 md:hidden">
          {playButton}
          <button type="button" onClick={() => void engine.next(false)} className="icon-btn cursor-pointer" aria-label="Next track">
            <SkipForward className="size-5 fill-current" aria-hidden />
          </button>
          <button type="button" onClick={() => engine.setQueueOpen(!queueOpen)} className={cx("icon-btn cursor-pointer", queueOpen && "bg-lilac text-violet")} aria-label="Queue" aria-pressed={queueOpen}>
            <ListMusic className="size-5" aria-hidden />
          </button>
        </div>
      </div>
    </div>
  );
}
