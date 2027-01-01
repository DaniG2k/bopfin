import { memo, useRef, type CSSProperties, type ReactNode } from "react";
import { Disc3, Ellipsis, ListEnd, ListPlus, ListStart, MicVocal, Play, Trash2 } from "lucide-react";
import { api, errorMessage } from "../api/client";
import type { Track } from "../api/types";
import { formatClock } from "../lib/format";
import { refreshPlaylists, usePlaylists } from "../lib/playlists";
import { navigate, routes } from "../lib/router";
import { useAudioEngine } from "../context/AudioPlayerContext";
import { useTrackDeletion } from "../context/TrackDeletionContext";
import { useToast } from "../context/ToastContext";
import { MediaArt } from "./MediaArt";
import { QualityBadge } from "./QualityBadge";
import { Dropdown, FavoriteButton, MenuItem, MenuLabel, cx } from "./ui";

/** Animated equalizer shown on the track that is playing. */
export function EqBars({ playing, className }: { playing: boolean; className?: string }) {
  return (
    <span className={cx("inline-flex h-3.5 items-end gap-[2px]", className)} aria-label={playing ? "Playing" : "Paused"}>
      {[0, 0.25, 0.5].map((delay) => (
        <span
          key={delay}
          className={cx("w-[3px] origin-bottom rounded-sm bg-violet", playing ? "animate-eq h-full" : "h-1/3")}
          style={{ animationDelay: `-${delay}s` }}
        />
      ))}
    </span>
  );
}

function AddToPlaylistItems({ track, close }: { track: Track; close: () => void }) {
  const notify = useToast();
  const playlists = usePlaylists();

  const add = async (playlistId: string, name: string) => {
    close();
    try {
      await api.addPlaylistItems(playlistId, [track.id]);
      notify(`Added to “${name}”`, "success");
      void refreshPlaylists().catch(() => undefined);
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't add to the playlist."), "error");
    }
  };

  return (
    <>
      <MenuLabel>Add to playlist</MenuLabel>
      {playlists === null && <div className="px-3 py-2 text-xs text-muted">Loading playlists…</div>}
      {playlists?.length === 0 && <div className="px-3 py-2 text-xs text-muted">No playlists yet. Create one in Music → Playlists.</div>}
      {playlists?.map((playlist) => (
        <MenuItem key={playlist.id} icon={ListPlus} onSelect={() => void add(playlist.id, playlist.name)}>
          {playlist.name}
        </MenuItem>
      ))}
    </>
  );
}

/** The "…" menu every track row shares. `extra` appends context-specific actions (e.g. remove from playlist). */
export function TrackMenu({ track, extra }: { track: Track; extra?: (close: () => void) => ReactNode }) {
  const engine = useAudioEngine();
  const requestDeletion = useTrackDeletion();
  const trigger = useRef<HTMLButtonElement>(null);
  return (
    <Dropdown
      panelClassName="w-60 bg-card backdrop-filter-none"
      trigger={({ toggle, open }) => (
        <button
          ref={trigger}
          type="button"
          className={cx("icon-btn size-8 cursor-pointer", open && "bg-lilac text-violet")}
          onClick={toggle}
          aria-label={`More actions for ${track.title}`}
          aria-haspopup="menu"
          aria-expanded={open}
        >
          <Ellipsis className="size-4" aria-hidden />
        </button>
      )}
    >
      {(close) => (
        <>
          <MenuItem
            icon={ListStart}
            onSelect={() => {
              close();
              engine.playNext([track]);
            }}
          >
            Play next
          </MenuItem>
          <MenuItem
            icon={ListEnd}
            onSelect={() => {
              close();
              engine.addToQueue([track]);
            }}
          >
            Add to queue
          </MenuItem>
          <MenuItem
            icon={Disc3}
            onSelect={() => {
              close();
              navigate(routes.album(track.album_id));
            }}
          >
            Go to album
          </MenuItem>
          <MenuItem
            icon={MicVocal}
            onSelect={() => {
              close();
              navigate(routes.artist(track.artist_id));
            }}
          >
            Go to artist
          </MenuItem>
          {extra?.(close)}
          {requestDeletion && (
            <MenuItem
              icon={Trash2}
              danger
              onSelect={() => {
                close();
                trigger.current?.focus({ preventScroll: true });
                requestDeletion(track);
              }}
            >
              Delete track…
            </MenuItem>
          )}
          <div className="my-1 border-t border-edge" />
          <AddToPlaylistItems track={track} close={close} />
        </>
      )}
    </Dropdown>
  );
}

/** Column template shared by rows and list headers. */
export const TRACK_GRID =
  "grid grid-cols-[1.5rem_minmax(0,1fr)_auto] items-center gap-1 px-1 sm:gap-3 sm:px-3 md:grid-cols-[2rem_minmax(0,5fr)_minmax(0,3fr)_auto]";

export const TRACK_ROW_HEIGHT = 56;

interface TrackRowProps {
  track: Track;
  /** What the leading column shows when idle (list position or album track number). */
  number: number | null;
  /** This row is the track loaded in the player. */
  active: boolean;
  playing: boolean;
  onPlay: () => void;
  /** Album pages hide per-row artwork and the album column. */
  compact?: boolean;
  menuExtra?: (close: () => void) => ReactNode;
  style?: CSSProperties;
}

export const TrackRow = memo(function TrackRow({ track, number, active, playing, onPlay, compact = false, menuExtra, style }: TrackRowProps) {
  return (
    <div
      role="row"
      style={style}
      onClick={onPlay}
      className={cx(
        TRACK_GRID,
        "group/row h-14 cursor-pointer rounded-xl text-sm transition-colors hover:bg-lilac",
        active && "bg-lilac",
      )}
    >
      <div className="flex justify-center text-muted">
        {active ? (
          <EqBars playing={playing} />
        ) : (
          <>
            <span className="font-mono text-xs tabular-nums group-hover/row:hidden">{number ?? "–"}</span>
            <Play className="hidden size-4 fill-current text-ink group-hover/row:block" aria-hidden />
          </>
        )}
      </div>

      <div className="flex min-w-0 items-center gap-2 sm:gap-3">
        {!compact && <MediaArt src={track.art_url} title={track.album} variant="album" className="size-10 shrink-0 rounded-lg" />}
        <div className="min-w-0">
          <div className={cx("truncate font-medium", active ? "text-violet" : "text-ink")}>{track.title}</div>
          <div className="truncate text-xs text-muted">{track.artist}</div>
        </div>
      </div>

      <div className={cx("hidden min-w-0 truncate text-muted md:block", compact && "md:invisible")}>{track.album}</div>

      <div className="flex items-center gap-1.5">
        <span className="hidden sm:inline-flex">
          <QualityBadge track={track} />
        </span>
        <FavoriteButton kind="track" id={track.id} initial={track.favorite} className="icon-btn size-8" iconClassName="size-4" />
        <span className="w-11 text-right font-mono text-xs text-muted tabular-nums">{formatClock(track.duration_sec)}</span>
        <TrackMenu track={track} extra={menuExtra} />
      </div>
    </div>
  );
});

/** Sticky-ish column header matching `TrackRow`. */
export function TrackListHeader({ compact = false }: { compact?: boolean }) {
  return (
    <div className={cx(TRACK_GRID, "h-9 border-b border-edge text-[11px] font-semibold tracking-wider text-muted uppercase")} role="row">
      <span className="text-center">#</span>
      <span>Title</span>
      <span className={cx("hidden md:block", compact && "md:invisible")}>Album</span>
      <span className="pr-10 text-right">Time</span>
    </div>
  );
}
