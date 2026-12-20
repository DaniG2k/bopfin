import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Clapperboard, CornerDownLeft, Music, Search, Settings, Shuffle, Tv, type LucideIcon } from "lucide-react";
import { api, errorMessage, isAbort } from "../api/client";
import type { SearchResults } from "../api/types";
import { formatClock, plural } from "../lib/format";
import { IS_MAC, useDebounced } from "../lib/hooks";
import { navigate, openDetail, routes } from "../lib/router";
import { useAudioEngine } from "../context/AudioPlayerContext";
import { MediaArt, type ArtVariant } from "./MediaArt";
import { Modal, Spinner, cx } from "./ui";

const RESULTS_PER_KIND = 6;

interface Entry {
  key: string;
  group: string;
  title: string;
  subtitle: string;
  art?: { src: string | null; variant: ArtVariant; title: string; round?: boolean };
  icon?: LucideIcon;
  run: () => void;
}

function buildEntries(results: SearchResults, playTrack: (index: number) => void): Entry[] {
  return [
    ...results.movies.map<Entry>((movie) => ({
      key: `movie:${movie.id}`,
      group: "Movies",
      title: movie.title,
      subtitle: [movie.year, movie.genres.slice(0, 2).join(", ")].filter(Boolean).join(" · "),
      art: { src: movie.poster_url, variant: "poster", title: movie.title },
      run: () => openDetail("movie", movie.id),
    })),
    ...results.shows.map<Entry>((show) => ({
      key: `show:${show.id}`,
      group: "TV Shows",
      title: show.title,
      subtitle: [show.year, plural(show.season_count, "season")].filter(Boolean).join(" · "),
      art: { src: show.poster_url, variant: "poster", title: show.title },
      run: () => openDetail("show", show.id),
    })),
    ...results.tracks.map<Entry>((track, index) => ({
      key: `track:${track.id}`,
      group: "Tracks",
      title: track.title,
      subtitle: `${track.artist} — ${track.album} · ${formatClock(track.duration_sec)}`,
      art: { src: track.art_url, variant: "album", title: track.album },
      run: () => playTrack(index),
    })),
    ...results.albums.map<Entry>((album) => ({
      key: `album:${album.id}`,
      group: "Albums",
      title: album.title,
      subtitle: [album.artist, album.year].filter(Boolean).join(" · "),
      art: { src: album.art_url, variant: "album", title: album.title },
      run: () => navigate(routes.album(album.id)),
    })),
    ...results.artists.map<Entry>((artist) => ({
      key: `artist:${artist.id}`,
      group: "Artists",
      title: artist.name,
      subtitle: `${plural(artist.album_count, "album")} · ${plural(artist.track_count, "track")}`,
      art: { src: artist.art_url, variant: "artist", title: artist.name, round: true },
      run: () => navigate(routes.artist(artist.id)),
    })),
  ];
}

function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="rounded border border-edge bg-soft px-1.5 py-0.5 font-mono text-[10px] font-medium text-muted">{children}</kbd>
  );
}

/** ⌘K / `/` instant search across movies, shows, tracks, albums and artists (server-side FTS5). */
export function CommandSearch({ onClose }: { onClose: () => void }) {
  const engine = useAudioEngine();
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResults | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [cursor, setCursor] = useState(0);
  const listRef = useRef<HTMLDivElement | null>(null);
  const term = useDebounced(query.trim(), 140);

  useEffect(() => {
    if (!term) {
      setResults(null);
      setLoading(false);
      setError(null);
      return;
    }
    const controller = new AbortController();
    setLoading(true);
    api
      .search(term, RESULTS_PER_KIND, controller.signal)
      .then((data) => {
        setResults(data);
        setError(null);
        setCursor(0);
        setLoading(false);
      })
      .catch((cause: unknown) => {
        if (isAbort(cause)) return;
        setError(errorMessage(cause, "Search failed."));
        setLoading(false);
      });
    return () => controller.abort();
  }, [term]);

  const entries = useMemo<Entry[]>(() => {
    if (!term || !results) {
      return [
        { key: "go:shuffle", group: "Quick actions", title: "Shuffle Entire Library", subtitle: "Deal every track into one deck", icon: Shuffle, run: () => void engine.startShuffle() },
        { key: "go:movies", group: "Quick actions", title: "Movies", subtitle: "Browse the film library", icon: Clapperboard, run: () => navigate(routes.movies) },
        { key: "go:shows", group: "Quick actions", title: "TV Shows", subtitle: "Browse series", icon: Tv, run: () => navigate(routes.shows) },
        { key: "go:music", group: "Quick actions", title: "Music", subtitle: "Tracks, albums, artists and playlists", icon: Music, run: () => navigate(routes.music) },
        { key: "go:settings", group: "Quick actions", title: "Settings", subtitle: "Libraries, transcoding and users", icon: Settings, run: () => navigate(routes.settings) },
      ];
    }
    return buildEntries(results, (index) => engine.playTracks(results.tracks, index, `Search: ${term}`));
  }, [term, results, engine]);

  const active = Math.min(cursor, Math.max(0, entries.length - 1));

  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const choose = (entry: Entry | undefined) => {
    if (!entry) return;
    onClose();
    entry.run();
  };

  const searching = term !== "" && (loading || term !== query.trim());

  return (
    <Modal onClose={onClose} label="Search" className="max-w-2xl overflow-hidden" align="top" layer="z-[80]">
      <div className="flex items-center gap-3 border-b border-edge px-4">
        {searching ? <Spinner className="size-5 shrink-0 text-muted" /> : <Search className="size-5 shrink-0 text-muted" aria-hidden />}
        <input
          autoFocus
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "ArrowDown") {
              event.preventDefault();
              setCursor(Math.min(entries.length - 1, active + 1));
            } else if (event.key === "ArrowUp") {
              event.preventDefault();
              setCursor(Math.max(0, active - 1));
            } else if (event.key === "Enter") {
              event.preventDefault();
              choose(entries[active]);
            }
          }}
          placeholder="Search movies, shows, tracks, albums, artists…"
          className="h-14 min-w-0 flex-1 bg-transparent text-base text-ink placeholder:text-muted focus:outline-none"
          aria-label="Search the library"
          aria-controls="command-search-results"
          spellCheck={false}
          autoComplete="off"
        />
        <Kbd>Esc</Kbd>
      </div>

      <div ref={listRef} id="command-search-results" role="listbox" className="max-h-[60vh] overflow-y-auto overscroll-contain p-2">
        {error && <p className="px-3 py-6 text-center text-sm text-danger">{error}</p>}
        {!error && term && results && entries.length === 0 && (
          <p className="px-3 py-10 text-center text-sm text-muted">
            Nothing matches <span className="font-semibold text-ink">“{term}”</span>.
          </p>
        )}
        {!error &&
          entries.map((entry, index) => (
            <div key={entry.key}>
              {(index === 0 || entries[index - 1].group !== entry.group) && (
                <div className="px-3 pt-3 pb-1.5 text-[11px] font-bold tracking-widest text-muted uppercase">{entry.group}</div>
              )}
              <button
                type="button"
                role="option"
                aria-selected={index === active}
                data-index={index}
                onClick={() => choose(entry)}
                onPointerMove={() => index !== active && setCursor(index)}
                className={cx("flex w-full cursor-pointer items-center gap-3 rounded-xl px-3 py-2 text-left transition-colors", index === active ? "bg-lilac" : "hover:bg-soft")}
              >
                {entry.art ? (
                  <MediaArt
                    src={entry.art.src}
                    title={entry.art.title}
                    variant={entry.art.variant}
                    className={cx("shrink-0", entry.art.variant === "poster" ? "aspect-[2/3] w-8 rounded" : "size-10", entry.art.round ? "rounded-full" : "rounded")}
                  />
                ) : (
                  entry.icon && (
                    <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-soft text-muted">
                      <entry.icon className="size-5" aria-hidden />
                    </span>
                  )
                )}
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-sm font-semibold text-ink">{entry.title}</span>
                  <span className="block truncate text-xs text-muted">{entry.subtitle}</span>
                </span>
                {index === active && <CornerDownLeft className="size-4 shrink-0 text-muted" aria-hidden />}
              </button>
            </div>
          ))}
      </div>

      <div className="flex items-center gap-4 border-t border-edge px-4 py-2.5 text-[11px] text-muted">
        <span className="flex items-center gap-1.5">
          <Kbd>↑</Kbd>
          <Kbd>↓</Kbd> navigate
        </span>
        <span className="flex items-center gap-1.5">
          <Kbd>↵</Kbd> open
        </span>
        <span className="ml-auto flex items-center gap-1.5">
          <Kbd>{IS_MAC ? "⌘" : "Ctrl"} K</Kbd> or <Kbd>/</Kbd> anywhere
        </span>
      </div>
    </Modal>
  );
}
