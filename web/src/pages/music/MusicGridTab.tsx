import { useEffect, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import type { Paged } from "../../api/types";
import { formatCount, plural } from "../../lib/format";
import { useInfiniteSentinel } from "../../lib/hooks";
import { musicLimitNumber, pageBounds, rangeSummary } from "../../lib/musicPage";
import { usePagedList } from "../../lib/paging";
import { useAuth } from "../../context/AuthContext";
import { EmptyState, ErrorState, SearchField, Spinner, cx } from "../../components/ui";
import { LargeAllNotice, MusicLimitSelect, MusicPaginationBar, useMusicPaging } from "./pagination";
import { ALBUM_GRID } from "./shared";

/** Items appended per request while "Show all" is active (the server's own page cap). */
const ALL_CHUNK = 500;

interface MusicGridTabProps<T extends { id: string }> {
  /** Section name, e.g. `Albums`. */
  label: string;
  /** Singular noun for counts, e.g. `album`. */
  noun: string;
  icon: LucideIcon;
  search: string;
  onSearch: (value: string) => void;
  /** Extra controls between the search field and the page size. */
  toolbar?: ReactNode;
  /** Identifies the filter and sort `fetchPage` applies; a change restarts from page 1. */
  queryKey: string;
  fetchPage: (offset: number, limit: number, signal: AbortSignal) => Promise<Paged<T>>;
  /** Must return a keyed element. */
  renderItem: (item: T) => ReactNode;
  skeleton: ReactNode;
  emptyMessage: string;
}

/**
 * Searchable card grid behind the Albums and Artists tabs. Bounded sizes show one page at a
 * time; "Show all" appends chunks as the reader scrolls, so a huge library never lands in the
 * DOM in one go.
 */
export function MusicGridTab<T extends { id: string }>({
  label,
  noun,
  icon,
  search,
  onSearch,
  toolbar,
  queryKey,
  fetchPage,
  renderItem,
  skeleton,
  emptyMessage,
}: MusicGridTabProps<T>) {
  const { libraryRevision } = useAuth();
  const { limit, page, sectionRef, changeLimit, changePage, clampPage } = useMusicPaging(queryKey);
  const showAll = limit === "all";
  const pageSize = musicLimitNumber(limit) ?? ALL_CHUNK;
  const base = page * pageSize;

  const list = usePagedList((offset, count, signal) => fetchPage(base + offset, count, signal), [queryKey, base, libraryRevision], pageSize);
  // Leaving "Show all" can leave more items loaded than one page holds.
  const items = showAll ? list.items : list.items.slice(0, pageSize);

  const sentinel = useInfiniteSentinel(
    list.loadMore,
    showAll && list.hasMore && !list.loading && !list.loadingMore && !list.error && !list.loadMoreError,
  );

  // A scan can shrink the library below the page being viewed.
  const lastValidPage = pageBounds(list.total, limit, page).page;
  useEffect(() => {
    if (!list.loading && !list.error) clampPage(lastValidPage);
  }, [list.loading, list.error, lastValidPage, clampPage]);

  const totalKnown = !list.error && (list.total > 0 || !list.loading);

  return (
    <section ref={sectionRef} aria-label={label}>
      <div className="mb-5 flex flex-wrap items-center gap-2">
        <SearchField
          value={search}
          onChange={onSearch}
          placeholder={`Filter ${label.toLowerCase()}`}
          className="w-full sm:w-auto sm:max-w-sm sm:flex-1"
        />
        {toolbar}
        <MusicLimitSelect value={limit} onChange={changeLimit} noun={noun} />
        <span className="ml-auto text-sm text-muted tabular-nums">{totalKnown && rangeSummary(list.total, limit, page, noun)}</span>
      </div>

      {totalKnown && <LargeAllNotice total={list.total} limit={limit} noun={noun} onReset={() => changeLimit("200")} />}

      {list.error ? (
        <ErrorState message={list.error} onRetry={list.reload} />
      ) : items.length > 0 ? (
        <div className={cx(ALBUM_GRID, "transition-opacity", list.loading && "opacity-50")} aria-busy={list.loading}>
          {items.map(renderItem)}
        </div>
      ) : list.loading || list.total > 0 ? (
        skeleton
      ) : (
        <EmptyState icon={icon} title={`No ${label.toLowerCase()} found`} message={emptyMessage} />
      )}

      {/* A failed page keeps its controls, so the reader can step back from it. */}
      {(!list.error || page > 0) && (
        <MusicPaginationBar total={list.total} limit={limit} page={page} noun={noun} onPage={changePage} onLimit={changeLimit} />
      )}

      {showAll && (
        <div ref={sentinel} className="flex min-h-16 flex-wrap items-center justify-center gap-3 pt-4 text-sm text-muted tabular-nums">
          {!list.error && items.length > 0 && list.hasMore && (
            <>
              {list.loadingMore && <Spinner className="size-5" />}
              <span role="status">
                {list.loadMoreError ?? `Loaded ${formatCount(items.length)} of ${plural(list.total, noun)}`}
              </span>
              {list.loadMoreError && (
                <button type="button" className="btn btn-sm btn-outline cursor-pointer" onClick={list.loadMore}>
                  Try again
                </button>
              )}
            </>
          )}
        </div>
      )}
    </section>
  );
}
