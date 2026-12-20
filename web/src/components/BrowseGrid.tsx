import { useMemo, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { formatCount } from "../lib/format";
import { useInfiniteSentinel } from "../lib/hooks";
import type { PagedList } from "../lib/paging";
import { PosterCard, PosterSkeleton, type CardEntity } from "./PosterCard";
import { ChipRow, EmptyState, ErrorState, Spinner } from "./ui";

export const POSTER_GRID = "grid grid-cols-3 gap-x-3 gap-y-6 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7 2xl:grid-cols-8";

/** Genres seen so far per page, so the chips don't vanish while a genre filter narrows the results. */
const genreMemory = new Map<string, Set<string>>();

export function useGenreMemory(key: string, items: { genres: string[] }[]): string[] {
  return useMemo(() => {
    const known = genreMemory.get(key) ?? new Set<string>();
    genreMemory.set(key, known);
    for (const item of items) for (const genre of item.genres) known.add(genre);
    return [...known].sort((a, b) => a.localeCompare(b));
  }, [key, items]);
}

interface BrowseGridProps<T extends CardEntity & { id: string }> {
  title: string;
  /** Singular noun for the count line: `142 movies`. */
  noun: string;
  icon: LucideIcon;
  list: PagedList<T>;
  toolbar: ReactNode;
  genres: string[];
  genre: string;
  onGenre: (genre: string) => void;
  /** Any filter is active, which changes the empty-state copy. */
  filtered: boolean;
  emptyHint: string;
}

/** Filterable, infinitely scrolling poster wall shared by Movies and TV Shows. */
export function BrowseGrid<T extends CardEntity & { id: string }>({
  title,
  noun,
  icon,
  list,
  toolbar,
  genres,
  genre,
  onGenre,
  filtered,
  emptyHint,
}: BrowseGridProps<T>) {
  const sentinel = useInfiniteSentinel(list.loadMore, list.hasMore && !list.loadingMore);
  const firstLoad = list.loading && list.items.length === 0;

  return (
    <div className="animate-fade-in px-4 pt-8 pb-16 md:px-12">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="font-display text-3xl text-ink md:text-4xl">{title}</h1>
          <p className="mt-1 h-5 text-sm text-muted">
            {!firstLoad && `${formatCount(list.total)} ${list.total === 1 ? noun : `${noun}s`}${filtered ? " match" : ""}`}
          </p>
        </div>
        <div className="flex w-full flex-wrap items-center gap-2 sm:w-auto">{toolbar}</div>
      </div>

      {genres.length > 0 && (
        <div className="mt-5">
          <ChipRow value={genre} options={genres.map((name) => ({ id: name, label: name }))} onChange={onGenre} allLabel="All genres" label="Genre" />
        </div>
      )}

      <div className="mt-7">
        {list.error && list.items.length === 0 ? (
          <ErrorState message={list.error} onRetry={list.reload} />
        ) : firstLoad ? (
          <div className={POSTER_GRID}>
            {Array.from({ length: 21 }, (_, i) => (
              <PosterSkeleton key={i} />
            ))}
          </div>
        ) : list.items.length === 0 ? (
          <EmptyState icon={icon} title={filtered ? "Nothing matches those filters" : `No ${noun}s yet`} message={filtered ? "Try a different search, genre or year." : emptyHint} />
        ) : (
          <div className={`${POSTER_GRID} transition-opacity duration-200 ${list.loading ? "opacity-50" : ""}`}>
            {list.items.map((item) => (
              <PosterCard key={item.id} entity={item} caption />
            ))}
          </div>
        )}

        <div ref={sentinel} className="flex h-16 items-center justify-center">
          {list.loadingMore && <Spinner className="size-6 text-muted" />}
        </div>
      </div>
    </div>
  );
}
