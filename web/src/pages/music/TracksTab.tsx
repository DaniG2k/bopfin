import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { useWindowVirtualizer } from "@tanstack/react-virtual";
import { Music } from "lucide-react";
import { api, errorMessage, isAbort } from "../../api/client";
import type { Track, TrackQuery, TrackSort } from "../../api/types";
import { plural } from "../../lib/format";
import { useDebounced } from "../../lib/hooks";
import { useAudioEngine, useNowPlaying } from "../../context/AudioPlayerContext";
import { useAuth } from "../../context/AuthContext";
import { TRACK_ROW_HEIGHT, TrackListHeader, TrackRow } from "../../components/TrackRow";
import { EmptyState, FormError, SearchField, SelectField } from "../../components/ui";
import { filterLabel, filterQuery, type TrackFilter } from "./shared";

/** Rows fetched per request. The list holds a sparse cache of these pages. */
const PAGE = 100;
const OVERSCAN = 12;

const SORTS: { id: TrackSort; label: string }[] = [
  { id: "artist", label: "Artist" },
  { id: "title", label: "Title" },
  { id: "album", label: "Album" },
  { id: "added", label: "Recently added" },
  { id: "year", label: "Year" },
  { id: "plays", label: "Most played" },
];

interface VirtualRowProps {
  track: Track | undefined;
  index: number;
  start: number;
  active: boolean;
  playing: boolean;
  onPlayIndex: (index: number) => void;
}

/** Memoised so scrolling only renders the rows entering the window. */
const VirtualRow = memo(function VirtualRow({ track, index, start, active, playing, onPlayIndex }: VirtualRowProps) {
  const style = useMemo(
    () => ({ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${start}px)` }) as const,
    [start],
  );
  const onPlay = useCallback(() => onPlayIndex(index), [onPlayIndex, index]);
  if (!track) {
    return (
      <div style={style} className="flex h-14 items-center gap-3 px-3" aria-hidden>
        <div className="w-8" />
        <div className="skeleton size-10 rounded" />
        <div className="flex-1 space-y-2">
          <div className="skeleton h-3 w-1/3 rounded" />
          <div className="skeleton h-2.5 w-1/5 rounded" />
        </div>
      </div>
    );
  }
  return <TrackRow track={track} number={index + 1} active={active} playing={playing} onPlay={onPlay} style={style} />;
});

/**
 * Every track in the library in one window-virtualized list. Only the rows on
 * screen exist in the DOM, and only the pages scrolled through are fetched, so
 * an 18,000-track library scrolls at 60 fps.
 */
export function TracksTab({ filter }: { filter: TrackFilter }) {
  const engine = useAudioEngine();
  const { libraryRevision } = useAuth();
  const { trackId, playing } = useNowPlaying();
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<TrackSort>("artist");
  const q = useDebounced(search.trim(), 250);

  const query = useMemo<TrackQuery>(
    () => ({ q: q || undefined, sort, ...filterQuery(filter) }),
    [q, sort, filter],
  );
  const label = q ? `“${q}” in ${filterLabel(filter)}` : filter.kind === "all" ? "All Tracks" : filterLabel(filter);

  const pages = useRef(new Map<number, Track[]>());
  const pending = useRef(new Set<number>());
  const failed = useRef(new Set<number>());
  const generation = useRef(0);
  /** Cancels every page request of the current generation once a new query supersedes it. */
  const requests = useRef<AbortController | null>(null);
  const totalRef = useRef<number | null>(null);
  const [total, setTotal] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Bumped by Retry so the visible pages are requested again even though the scroll window hasn't moved. */
  const [retryGen, setRetryGen] = useState(0);
  const [, rerender] = useReducer((tick: number) => tick + 1, 0);

  const loadPage = useCallback(
    (page: number) => {
      if (pages.current.has(page) || pending.current.has(page) || failed.current.has(page)) return;
      pending.current.add(page);
      const mine = generation.current;
      requests.current ??= new AbortController();
      api
        .tracks({ ...query, limit: PAGE, offset: page * PAGE }, requests.current.signal)
        .then((response) => {
          if (mine !== generation.current) return;
          pending.current.delete(page);
          pages.current.set(page, response.items);
          totalRef.current = response.total;
          setTotal(response.total);
          rerender();
        })
        .catch((cause: unknown) => {
          if (mine !== generation.current || isAbort(cause)) return;
          pending.current.delete(page);
          failed.current.add(page);
          setError(errorMessage(cause, "Couldn't load tracks."));
        });
    },
    [query],
  );

  // A new query (or a finished scan) invalidates every cached page, and nothing waits for the
  // old one's answers: its requests are aborted, here and when the tab goes away.
  useEffect(() => {
    generation.current += 1;
    pages.current = new Map();
    pending.current = new Set();
    failed.current = new Set();
    totalRef.current = null;
    setTotal(null);
    setError(null);
    loadPage(0);
    return () => {
      requests.current?.abort();
      requests.current = null;
    };
  }, [loadPage, libraryRevision]);

  // The list scrolls with the window, so the virtualizer needs to know where it starts.
  const [listNode, setListNode] = useState<HTMLDivElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);
  useLayoutEffect(() => {
    const node = listNode;
    if (!node) return;
    const measure = () => {
      const top = node.getBoundingClientRect().top + window.scrollY;
      setScrollMargin((previous) => (Math.abs(previous - top) > 1 ? top : previous));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(document.body);
    return () => observer.disconnect();
  }, [listNode]);

  const count = total ?? 0;
  const virtualizer = useWindowVirtualizer({
    count,
    estimateSize: () => TRACK_ROW_HEIGHT,
    overscan: OVERSCAN,
    scrollMargin,
  });
  const items = virtualizer.getVirtualItems();
  const firstIndex = items[0]?.index ?? 0;
  const lastIndex = items[items.length - 1]?.index ?? 0;

  useEffect(() => {
    if (count === 0) return;
    for (let page = Math.floor(firstIndex / PAGE); page <= Math.floor(lastIndex / PAGE); page++) loadPage(page);
  }, [firstIndex, lastIndex, count, loadPage, retryGen]);

  /** Plays from a row, queueing the contiguous run of loaded pages; the engine pages the rest in. */
  const playAt = useCallback(
    (index: number) => {
      const firstPage = Math.floor(index / PAGE);
      const tracks: Track[] = [];
      for (let page = firstPage; pages.current.has(page); page++) tracks.push(...(pages.current.get(page) ?? []));
      if (tracks.length === 0) return;
      engine.playQuery({
        query,
        total: totalRef.current ?? tracks.length,
        tracks,
        baseOffset: firstPage * PAGE,
        index: index - firstPage * PAGE,
        label,
      });
    },
    [engine, query, label],
  );

  const retry = () => {
    failed.current = new Set();
    setError(null);
    // The very first page has no virtual rows to trigger it; later pages reload through the effect above.
    if (total === null) loadPage(0);
    setRetryGen((gen) => gen + 1);
  };

  return (
    <section aria-label="All tracks">
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchField value={search} onChange={setSearch} placeholder="Filter tracks, artists, albums" className="min-w-0 flex-1 sm:max-w-sm" />
        <SelectField value={sort} options={SORTS} onChange={setSort} label="Sort tracks" className="w-44" />
        <span className="ml-auto text-sm text-muted tabular-nums">{total !== null && plural(total, "track")}</span>
      </div>

      {error && (
        <div className="mb-4 flex items-center gap-3">
          <div className="flex-1">
            <FormError message={error} />
          </div>
          <button type="button" className="btn btn-outline cursor-pointer" onClick={retry}>
            Retry
          </button>
        </div>
      )}

      <TrackListHeader />

      {total === 0 ? (
        <EmptyState
          icon={Music}
          title={q || filter.kind !== "all" ? "No tracks match" : "No music yet"}
          message={q || filter.kind !== "all" ? "Try a different filter or search." : "Add a Music library in Settings and run a scan."}
        />
      ) : total === null && !error ? (
        <div className="pt-1" aria-busy="true">
          {Array.from({ length: 12 }, (_, i) => (
            <div key={i} className="relative h-14">
              <VirtualRow track={undefined} index={i} start={0} active={false} playing={false} onPlayIndex={playAt} />
            </div>
          ))}
        </div>
      ) : (
        <div ref={setListNode} role="table" aria-rowcount={count} className="relative mt-1" style={{ height: virtualizer.getTotalSize() }}>
          {items.map((item) => {
            const track = pages.current.get(Math.floor(item.index / PAGE))?.[item.index % PAGE];
            return (
              <VirtualRow
                key={item.key}
                track={track}
                index={item.index}
                start={item.start - virtualizer.options.scrollMargin}
                active={track !== undefined && track.id === trackId}
                playing={playing && track?.id === trackId}
                onPlayIndex={playAt}
              />
            );
          })}
        </div>
      )}
    </section>
  );
}
