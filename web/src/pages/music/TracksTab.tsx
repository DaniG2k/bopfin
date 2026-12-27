import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { useWindowVirtualizer } from "@tanstack/react-virtual";
import { Music } from "lucide-react";
import { api, errorMessage, isAbort } from "../../api/client";
import type { Track, TrackQuery, TrackSort } from "../../api/types";
import { useDebounced } from "../../lib/hooks";
import { pageBounds, rangeSummary } from "../../lib/musicPage";
import { useAudioEngine, useNowPlaying } from "../../context/AudioPlayerContext";
import { useAuth } from "../../context/AuthContext";
import { TRACK_ROW_HEIGHT, TrackListHeader, TrackRow } from "../../components/TrackRow";
import { EmptyState, FormError, SearchField, SelectField } from "../../components/ui";
import { LargeAllNotice, MusicLimitSelect, MusicPaginationBar, useMusicPaging } from "./pagination";
import { filterLabel, filterQuery, type TrackFilter } from "./shared";

/** Rows fetched per request. Both 200 and 500 page windows align evenly on this chunk size. */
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
  globalIndex: number;
  start: number;
  active: boolean;
  playing: boolean;
  onPlayIndex: (index: number) => void;
}

/** Memoised so scrolling only renders the rows entering the window. */
const VirtualRow = memo(function VirtualRow({ track, globalIndex, start, active, playing, onPlayIndex }: VirtualRowProps) {
  const style = useMemo(
    () => ({ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${start}px)` }) as const,
    [start],
  );
  const onPlay = useCallback(() => onPlayIndex(globalIndex), [onPlayIndex, globalIndex]);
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
  return <TrackRow track={track} number={globalIndex + 1} active={active} playing={playing} onPlay={onPlay} style={style} />;
});

/**
 * Window-virtualized track list. Defaults to 200 tracks per page with options
 * for 500 per page or all matching tracks; pages are sparsely cached so switching
 * back and forth is instant while keeping DOM work bounded.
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
  const { limit, page, sectionRef, changeLimit, changePage } = useMusicPaging(JSON.stringify(query));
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

  const loadChunk = useCallback(
    (chunk: number) => {
      if (pages.current.has(chunk) || pending.current.has(chunk) || failed.current.has(chunk)) return;
      pending.current.add(chunk);
      const mine = generation.current;
      requests.current ??= new AbortController();
      api
        .tracks({ ...query, limit: PAGE, offset: chunk * PAGE }, requests.current.signal)
        .then((response) => {
          if (mine !== generation.current) return;
          pending.current.delete(chunk);
          pages.current.set(chunk, response.items);
          totalRef.current = response.total;
          setTotal(response.total);
          rerender();
        })
        .catch((cause: unknown) => {
          if (mine !== generation.current || isAbort(cause)) return;
          pending.current.delete(chunk);
          failed.current.add(chunk);
          setError(errorMessage(cause, "Couldn't load tracks."));
        });
    },
    [query],
  );

  // A new query (or a finished scan) invalidates every cached chunk. The first
  // one brings the new total, from which the visible page is clamped and then loaded.
  useEffect(() => {
    generation.current += 1;
    pages.current = new Map();
    pending.current = new Set();
    failed.current = new Set();
    totalRef.current = null;
    setTotal(null);
    setError(null);
    loadChunk(0);
    return () => {
      requests.current?.abort();
      requests.current = null;
    };
  }, [loadChunk, libraryRevision]);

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

  const bounds = useMemo(() => pageBounds(total ?? 0, limit, page), [total, limit, page]);
  const virtualizer = useWindowVirtualizer({
    count: bounds.count,
    estimateSize: () => TRACK_ROW_HEIGHT,
    overscan: OVERSCAN,
    scrollMargin,
  });
  const items = virtualizer.getVirtualItems();
  const firstLocal = items[0]?.index ?? 0;
  const lastLocal = items[items.length - 1]?.index ?? 0;

  useEffect(() => {
    // Right after a reset `bounds` still describes the previous results: wait for the new total.
    if (totalRef.current === null || bounds.count === 0) return;
    const firstGlobal = bounds.offset + firstLocal;
    const lastGlobal = bounds.offset + lastLocal;
    for (let chunk = Math.floor(firstGlobal / PAGE); chunk <= Math.floor(lastGlobal / PAGE); chunk++) {
      loadChunk(chunk);
    }
  }, [bounds.count, bounds.offset, firstLocal, lastLocal, loadChunk, retryGen]);

  /** Plays from a row, queueing the contiguous run of loaded chunks; the engine pages the rest in. */
  const playAt = useCallback(
    (globalIndex: number) => {
      const firstChunk = Math.floor(globalIndex / PAGE);
      const tracks: Track[] = [];
      for (let chunk = firstChunk; pages.current.has(chunk); chunk++) tracks.push(...(pages.current.get(chunk) ?? []));
      if (tracks.length === 0) return;
      engine.playQuery({
        query,
        total: totalRef.current ?? tracks.length,
        tracks,
        baseOffset: firstChunk * PAGE,
        index: globalIndex - firstChunk * PAGE,
        label,
      });
    },
    [engine, query, label],
  );

  const retry = () => {
    failed.current = new Set();
    setError(null);
    if (total === null) loadChunk(0);
    setRetryGen((gen) => gen + 1);
  };

  return (
    <section ref={sectionRef} aria-label="All tracks">
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchField value={search} onChange={setSearch} placeholder="Filter tracks, artists, albums" className="w-full sm:w-auto sm:max-w-sm sm:flex-1" />
        <SelectField value={sort} options={SORTS} onChange={setSort} label="Sort tracks" className="flex-1 sm:w-44 sm:flex-none" />
        <MusicLimitSelect value={limit} onChange={changeLimit} noun="track" />
        <span className="ml-auto text-sm text-muted tabular-nums">
          {total !== null && rangeSummary(total, limit, bounds.page, "track")}
        </span>
      </div>

      {total !== null && (
        <LargeAllNotice total={total} limit={limit} noun="track" virtualized onReset={() => changeLimit("200")} />
      )}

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
              <VirtualRow track={undefined} globalIndex={i} start={0} active={false} playing={false} onPlayIndex={playAt} />
            </div>
          ))}
        </div>
      ) : (
        <>
          <div ref={setListNode} role="table" aria-rowcount={bounds.count} className="relative mt-1" style={{ height: virtualizer.getTotalSize() }}>
            {items.map((item) => {
              const globalIndex = bounds.offset + item.index;
              const track = pages.current.get(Math.floor(globalIndex / PAGE))?.[globalIndex % PAGE];
              return (
                <VirtualRow
                  key={globalIndex}
                  track={track}
                  globalIndex={globalIndex}
                  start={item.start - virtualizer.options.scrollMargin}
                  active={track !== undefined && track.id === trackId}
                  playing={playing && track?.id === trackId}
                  onPlayIndex={playAt}
                />
              );
            })}
          </div>
          {total !== null && (
            <MusicPaginationBar
              total={total}
              limit={limit}
              page={bounds.page}
              noun="track"
              onPage={changePage}
              onLimit={changeLimit}
            />
          )}
        </>
      )}
    </section>
  );
}
