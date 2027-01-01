import { useRef, type ReactNode } from "react";
import { ArrowLeft, ListEnd, Play, Shuffle } from "lucide-react";
import type { Track, TrackQuery } from "../../api/types";
import { ApiError } from "../../api/client";
import { useAsync } from "../../lib/hooks";
import { Link, navigate } from "../../lib/router";
import { useAuth } from "../../context/AuthContext";
import { useAudioEngine, useAudioSelector, useNowPlaying } from "../../context/AudioPlayerContext";
import { MediaArt, type ArtVariant } from "../../components/MediaArt";
import { TrackListHeader, TrackRow } from "../../components/TrackRow";
import { Spinner, cx } from "../../components/ui";

export const ALBUM_GRID = "grid grid-cols-2 gap-x-4 gap-y-7 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7";

/** The hero's filter pills: one selection drives both the shuffle deck and the track list. */
export interface TrackFilter {
  kind: "all" | "lossless" | "favorites" | "genre";
  genre: string;
}

export const ALL_TRACKS: TrackFilter = { kind: "all", genre: "" };

export function filterQuery(filter: TrackFilter): Pick<TrackQuery, "genre" | "lossless" | "favorite"> {
  return {
    genre: filter.kind === "genre" ? filter.genre : undefined,
    lossless: filter.kind === "lossless" ? true : undefined,
    favorite: filter.kind === "favorites" ? true : undefined,
  };
}

export function filterLabel(filter: TrackFilter): string {
  if (filter.kind === "lossless") return "Lossless";
  if (filter.kind === "favorites") return "Favorites";
  if (filter.kind === "genre") return filter.genre;
  return "Entire Library";
}

/** A library update can prune the album or artist currently on screen. */
export function useMusicDetail<T>(id: string, fetch: (id: string, signal: AbortSignal) => Promise<T>, parent?: string) {
  const { libraryRevision } = useAuth();
  const initialRevision = useRef(libraryRevision);
  return useAsync(async (signal) => {
    try {
      return await fetch(id, signal);
    } catch (cause) {
      if (parent && !signal.aborted && libraryRevision !== initialRevision.current && cause instanceof ApiError && cause.status === 404) {
        navigate(parent, { replace: true });
      }
      throw cause;
    }
  }, [id, libraryRevision]);
}

export function BackLink({ to, children }: { to: string; children: ReactNode }) {
  return (
    <Link to={to} className="inline-flex cursor-pointer items-center gap-1.5 text-sm font-medium text-muted transition hover:text-violet">
      <ArrowLeft className="size-4" aria-hidden />
      {children}
    </Link>
  );
}

/** Large artwork + title block at the top of album, artist and playlist pages. */
export function DetailHeader({
  art,
  artTitle,
  artVariant,
  eyebrow,
  title,
  subtitle,
  facts,
  children,
}: {
  art: string | null;
  artTitle: string;
  artVariant: ArtVariant;
  eyebrow: string;
  title: string;
  subtitle?: ReactNode;
  facts: (string | null | false)[];
  children?: ReactNode;
}) {
  return (
    <header className="relative isolate overflow-hidden">
      {/* A blurred wash of the artwork tints the page like a sleeve under glass. */}
      <MediaArt src={art} title={artTitle} variant={artVariant} bare className="absolute inset-0 -z-10 scale-125 opacity-35 blur-3xl" />
      <div className="absolute inset-0 -z-10 bg-gradient-to-b from-paper/30 via-paper/70 to-paper" />
      <div className="flex flex-col items-center gap-6 px-4 pt-8 pb-8 text-center md:flex-row md:items-end md:gap-8 md:px-12 md:text-left">
        <MediaArt
          src={art}
          title={artTitle}
          variant={artVariant}
          eager
          className={cx("size-48 shrink-0 shadow-panel ring-1 ring-edge md:size-56", artVariant === "artist" ? "rounded-full" : "rounded-xl")}
        />
        <div className="min-w-0 flex-1">
          <div className="text-xs font-bold tracking-[0.22em] text-muted uppercase">{eyebrow}</div>
          <h1 className="mt-2 font-display text-3xl leading-[1.05] text-balance text-ink md:text-5xl lg:text-6xl">{title}</h1>
          {subtitle && <div className="mt-2 text-base font-medium text-ink">{subtitle}</div>}
          <p className="mt-2 text-sm text-muted">{facts.filter(Boolean).join(" · ")}</p>
          {children && <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5 md:justify-start">{children}</div>}
        </div>
      </div>
    </header>
  );
}

/** Play / Shuffle / Queue trio used by every detail header. */
export function PlayActions({ tracks, label, onShuffle }: { tracks: Track[]; label: string; onShuffle: () => void }) {
  const engine = useAudioEngine();
  const starting = useAudioSelector((state) => state.starting);
  const disabled = tracks.length === 0;
  return (
    <>
      <button type="button" className="btn btn-lg btn-primary cursor-pointer rounded-full" disabled={disabled} onClick={() => engine.playTracks(tracks, 0, label)}>
        <Play className="size-5 fill-current" aria-hidden />
        Play
      </button>
      <button type="button" className="btn btn-lg btn-primary cursor-pointer rounded-full" disabled={disabled || starting} onClick={onShuffle}>
        {starting ? <Spinner className="size-5" /> : <Shuffle className="size-5" aria-hidden />}
        Shuffle
      </button>
      <button
        type="button"
        className="icon-btn icon-btn-ring size-12 cursor-pointer"
        disabled={disabled}
        onClick={() => engine.addToQueue(tracks)}
        aria-label="Add all to queue"
        title="Add all to queue"
      >
        <ListEnd className="size-5" aria-hidden />
      </button>
    </>
  );
}

/** A plain (non-virtualized) track list for albums, artists and playlists. */
export function TrackTable({
  tracks,
  queue,
  label,
  compact = false,
  numbering = "position",
  menuExtra,
}: {
  tracks: Track[];
  /** What playing a row queues, when the table shows only part of it (one disc of an album). Defaults to `tracks`. */
  queue?: Track[];
  /** Queue label, e.g. the album title. */
  label: string;
  compact?: boolean;
  numbering?: "position" | "track";
  menuExtra?: (track: Track, close: () => void) => ReactNode;
}) {
  const engine = useAudioEngine();
  const { trackId, playing } = useNowPlaying();
  return (
    <div role="table" aria-label={label}>
      <TrackListHeader compact={compact} />
      <div className="pt-1">
        {tracks.map((track, index) => (
          <TrackRow
            key={`${track.id}:${index}`}
            track={track}
            number={numbering === "track" ? track.track_number : index + 1}
            active={track.id === trackId}
            playing={playing}
            compact={compact}
            onPlay={() => engine.playTracks(queue ?? tracks, queue ? Math.max(0, queue.indexOf(track)) : index, label)}
            menuExtra={menuExtra ? (close) => menuExtra(track, close) : undefined}
          />
        ))}
      </div>
    </div>
  );
}
