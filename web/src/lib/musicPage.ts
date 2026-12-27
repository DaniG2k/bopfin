import { formatCount, plural } from "./format";

/**
 * Page-size and bounds helpers for the Music library tabs (Tracks, Albums, Artists).
 * Defaulting to 200 keeps initial renders snappy on large libraries while letting the
 * user switch to 500 or All on demand.
 */

export type MusicPageLimit = "200" | "500" | "all";

export const DEFAULT_MUSIC_LIMIT: MusicPageLimit = "200";
export const MUSIC_LIMIT_STORAGE_KEY = "bopfin.music.pageLimit";
/** Libraries at or above this size show a gentle performance note when "Show all" is active. */
export const LARGE_ALL_THRESHOLD = 1000;

export const MUSIC_LIMIT_OPTIONS: { id: MusicPageLimit; label: string }[] = [
  { id: "200", label: "Show 200" },
  { id: "500", label: "Show 500" },
  { id: "all", label: "Show all" },
];

export function parseMusicLimit(raw: unknown): MusicPageLimit {
  return raw === "200" || raw === "500" || raw === "all" ? raw : DEFAULT_MUSIC_LIMIT;
}

/** Numeric page size, or `null` when showing every matching item. */
export function musicLimitNumber(limit: MusicPageLimit): number | null {
  if (limit === "200") return 200;
  if (limit === "500") return 500;
  return null;
}

/** Persist only bounded page sizes so "Show all" on a huge library doesn't slow down future visits. */
export function storableMusicLimit(limit: MusicPageLimit): "200" | "500" | null {
  return limit === "all" ? null : limit;
}

export interface PageBounds {
  /** Zero-based current page, clamped to `[0, totalPages - 1]`. */
  page: number;
  /** Total number of pages (at least 1). */
  totalPages: number;
  /** Zero-based offset into the full result set. */
  offset: number;
  /** Number of items visible on this page. */
  count: number;
  /** One-based first visible item (0 when empty). */
  start: number;
  /** One-based last visible item (0 when empty). */
  end: number;
}

export function pageBounds(total: number, limit: MusicPageLimit, requestedPage: number): PageBounds {
  const safeTotal = Math.max(0, Math.floor(total));
  const size = musicLimitNumber(limit);
  if (size === null) {
    return {
      page: 0,
      totalPages: 1,
      offset: 0,
      count: safeTotal,
      start: safeTotal > 0 ? 1 : 0,
      end: safeTotal,
    };
  }
  const totalPages = Math.max(1, Math.ceil(safeTotal / size));
  const page = Math.min(Math.max(0, Math.floor(requestedPage)), totalPages - 1);
  const offset = page * size;
  const count = Math.min(size, Math.max(0, safeTotal - offset));
  return {
    page,
    totalPages,
    offset,
    count,
    start: count > 0 ? offset + 1 : 0,
    end: count > 0 ? offset + count : 0,
  };
}

/** Toolbar count: `201–400 of 18,432 tracks` when split into pages, `18,432 tracks` otherwise. */
export function rangeSummary(total: number, limit: MusicPageLimit, page: number, noun: string): string {
  const { totalPages, start, end } = pageBounds(total, limit, page);
  return totalPages <= 1 ? plural(total, noun) : `${formatCount(start)}–${formatCount(end)} of ${plural(total, noun)}`;
}

export function isLargeAllView(total: number, limit: MusicPageLimit, threshold = LARGE_ALL_THRESHOLD): boolean {
  return limit === "all" && total >= threshold;
}
