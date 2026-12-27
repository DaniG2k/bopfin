import { useCallback, useRef, useState, type RefObject } from "react";
import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight, TriangleAlert } from "lucide-react";
import { formatCount, plural } from "../../lib/format";
import { readStored, writeStored } from "../../lib/hooks";
import {
  DEFAULT_MUSIC_LIMIT,
  MUSIC_LIMIT_OPTIONS,
  MUSIC_LIMIT_STORAGE_KEY,
  isLargeAllView,
  pageBounds,
  parseMusicLimit,
  rangeSummary,
  storableMusicLimit,
  type MusicPageLimit,
} from "../../lib/musicPage";
import { SelectField } from "../../components/ui";

/** Height of the site header plus the sticky Music tab bar, with some air below them. */
const STICKY_OFFSET = 136;

interface MusicPaging {
  limit: MusicPageLimit;
  /** Zero-based requested page; clamp it with `pageBounds` once the total is known. */
  page: number;
  /** Goes on the element that a page change scrolls back to. */
  sectionRef: RefObject<HTMLElement | null>;
  changeLimit: (next: MusicPageLimit) => void;
  changePage: (next: number) => void;
  /** Corrects an out-of-range page without scrolling. */
  clampPage: (next: number) => void;
}

/**
 * Page size and position of one Music tab. The size (`200` unless changed) is remembered
 * across visits; a new `resetKey` (search, filter or sort) starts over from page 1.
 */
export function useMusicPaging(resetKey: string): MusicPaging {
  const [limit, setLimit] = useState<MusicPageLimit>(() => parseMusicLimit(readStored<unknown>(MUSIC_LIMIT_STORAGE_KEY, DEFAULT_MUSIC_LIMIT)));
  const [page, setPage] = useState(0);
  const [seenKey, setSeenKey] = useState(resetKey);
  const sectionRef = useRef<HTMLElement | null>(null);

  // Reset while rendering, not in an effect: effects would first fetch the old page of the new query.
  if (seenKey !== resetKey) {
    setSeenKey(resetKey);
    setPage(0);
  }

  const scrollToTop = () => {
    const section = sectionRef.current;
    if (!section) return;
    const top = Math.max(0, section.getBoundingClientRect().top + window.scrollY - STICKY_OFFSET);
    // Instant: animating past hundreds of rows would load all of them on the way.
    if (window.scrollY > top) window.scrollTo(0, top);
  };

  const changePage = (next: number) => {
    setPage(next);
    scrollToTop();
  };

  const changeLimit = (next: MusicPageLimit) => {
    setLimit(next);
    const storable = storableMusicLimit(next);
    if (storable) writeStored(MUSIC_LIMIT_STORAGE_KEY, storable);
    // Growing page 1 only adds items below, so the reader keeps their place.
    if (page > 0) changePage(0);
  };

  const clampPage = useCallback((next: number) => setPage(next), []);

  return { limit, page, sectionRef, changeLimit, changePage, clampPage };
}

export function MusicLimitSelect({
  value,
  onChange,
  noun,
}: {
  value: MusicPageLimit;
  onChange: (value: MusicPageLimit) => void;
  noun: string;
}) {
  return <SelectField value={value} options={MUSIC_LIMIT_OPTIONS} onChange={onChange} label={`Number of ${noun}s to show`} className="w-36" />;
}

/** Gentle notice shown while "Show all" is active on a large library. */
export function LargeAllNotice({
  total,
  limit,
  noun,
  virtualized = false,
  onReset,
}: {
  total: number;
  limit: MusicPageLimit;
  noun: string;
  /** Only the visible rows are in the DOM, so length costs little. */
  virtualized?: boolean;
  onReset: () => void;
}) {
  if (!isLargeAllView(total, limit)) return null;
  return (
    <div
      role="status"
      className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-edge bg-card px-4 py-2.5 text-sm text-muted"
    >
      <div className="flex min-w-0 flex-1 basis-60 items-center gap-2.5">
        <TriangleAlert className="size-4 shrink-0 text-violet" aria-hidden />
        <span>
          Showing all {plural(total, noun)}.{" "}
          {virtualized
            ? "They load as you scroll, so long jumps can take a moment to fill in."
            : "They load as you scroll, and the page gets heavier the further you go."}
        </span>
      </div>
      <button type="button" className="btn btn-sm btn-outline cursor-pointer" onClick={onReset}>
        Back to 200
      </button>
    </div>
  );
}

/** Previous / Next footer with the page size within reach. Renders nothing when everything fits on one page. */
export function MusicPaginationBar({
  total,
  limit,
  page,
  noun,
  onPage,
  onLimit,
}: {
  total: number;
  limit: MusicPageLimit;
  page: number;
  noun: string;
  onPage: (page: number) => void;
  onLimit: (limit: MusicPageLimit) => void;
}) {
  const bounds = pageBounds(total, limit, page);
  if (bounds.totalPages <= 1) return null;

  const step = "btn btn-sm btn-outline cursor-pointer disabled:cursor-not-allowed";
  return (
    <nav
      aria-label={`Pages of ${noun}s`}
      className="mt-6 flex flex-wrap items-center justify-center gap-x-4 gap-y-3 border-t border-edge pt-4 text-sm sm:justify-between"
    >
      <span className="text-muted tabular-nums" role="status">
        {rangeSummary(total, limit, bounds.page, noun)}
      </span>
      <div className="flex flex-wrap items-center justify-center gap-2">
        {bounds.totalPages > 2 && bounds.page > 0 && (
          <button type="button" className={step} aria-label="First page" onClick={() => onPage(0)}>
            <ChevronsLeft className="size-4" aria-hidden />
            First
          </button>
        )}
        <button type="button" className={step} aria-label="Previous page" disabled={bounds.page === 0} onClick={() => onPage(bounds.page - 1)}>
          <ChevronLeft className="size-4" aria-hidden />
          Previous
        </button>
        <span className="px-1 text-xs whitespace-nowrap text-muted tabular-nums">
          Page {formatCount(bounds.page + 1)} of {formatCount(bounds.totalPages)}
        </span>
        <button type="button" className={step} aria-label="Next page" disabled={bounds.page === bounds.totalPages - 1} onClick={() => onPage(bounds.page + 1)}>
          Next
          <ChevronRight className="size-4" aria-hidden />
        </button>
        {bounds.totalPages > 2 && bounds.page < bounds.totalPages - 1 && (
          <button type="button" className={step} aria-label="Last page" onClick={() => onPage(bounds.totalPages - 1)}>
            Last
            <ChevronsRight className="size-4" aria-hidden />
          </button>
        )}
      </div>
      <MusicLimitSelect value={limit} onChange={onLimit} noun={noun} />
    </nav>
  );
}
