import { useEffect } from "react";
import { Clapperboard, FolderPlus, Music, ScanLine, Shuffle } from "lucide-react";
import { api } from "../api/client";
import type { CinemaHome, MediaItem, ShowSummary } from "../api/types";
import { formatCount } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { Link, routes } from "../lib/router";
import { useAudioEngine, useAudioSelector } from "../context/AudioPlayerContext";
import { useAuth } from "../context/AuthContext";
import { useVideoPlayer } from "../context/VideoPlayerContext";
import { HeroBillboard } from "../components/HeroBillboard";
import { PosterCard, PosterSkeleton } from "../components/PosterCard";
import { PosterCarousel, RAIL_LANDSCAPE, RAIL_POSTER } from "../components/PosterCarousel";
import { EmptyState, ErrorState, Spinner } from "../components/ui";

/** Refresh cadence while a scan is filling the library. */
const SCAN_REFRESH_MS = 6000;

function isEmpty(home: CinemaHome): boolean {
  return (
    !home.hero &&
    home.continue_watching.length === 0 &&
    home.recently_added.length === 0 &&
    home.movies.length === 0 &&
    home.shows.length === 0 &&
    home.favorites.length === 0 &&
    home.genres.every((genre) => genre.items.length === 0)
  );
}

function Rail({ title, to, items, variant = "poster" }: { title: string; to?: string; items: (MediaItem | ShowSummary)[]; variant?: "poster" | "landscape" }) {
  if (items.length === 0) return null;
  return (
    <PosterCarousel title={title} to={to}>
      {items.map((item) => (
        <PosterCard key={item.id} entity={item} variant={variant} className={`snap-start ${variant === "landscape" ? RAIL_LANDSCAPE : RAIL_POSTER}`} />
      ))}
    </PosterCarousel>
  );
}

function HomeSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading your library">
      <div className="skeleton mx-4 mt-4 h-[460px] rounded-3xl md:mx-12" />
      <div className="mt-7 space-y-8">
        {[0, 1].map((row) => (
          <div key={row} className="px-4 md:px-12">
            <div className="skeleton mb-4 h-5 w-44 rounded" />
            <div className="flex gap-3 overflow-hidden">
              {Array.from({ length: 9 }, (_, i) => (
                <PosterSkeleton key={i} className={RAIL_POSTER} />
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/** A doorway from Cinema Home to the flagship music feature. */
function MusicStrip({ tracks }: { tracks: number }) {
  const engine = useAudioEngine();
  const starting = useAudioSelector((state) => state.starting);
  if (tracks === 0) return null;
  return (
    <section className="px-4 md:px-12">
      <div className="relative flex flex-wrap items-center justify-between gap-5 overflow-hidden rounded-3xl border border-edge bg-gradient-to-r from-mint via-card to-lilac shadow-card p-6 md:p-8">
        <div className="pointer-events-none absolute -top-24 -left-16 size-72 rounded-full bg-mint blur-3xl" aria-hidden />
        <div className="relative">
          <div className="text-xs font-bold tracking-[0.22em] text-green uppercase">Bopfin Music</div>
          <h2 className="mt-1 font-display text-2xl text-ink md:text-3xl">
            {formatCount(tracks)} tracks. One true shuffle.
          </h2>
          <p className="mt-1 max-w-xl text-sm text-muted">Every track in your library dealt into a single deck — no repeats until you've heard them all.</p>
        </div>
        <div className="relative flex flex-wrap gap-3">
          <button type="button" className="btn btn-lg btn-primary cursor-pointer rounded-full" disabled={starting} onClick={() => void engine.startShuffle()}>
            {starting ? <Spinner className="size-5" /> : <Shuffle className="size-5" aria-hidden />}
            Shuffle Entire Library
          </button>
          <Link to={routes.music} className="btn btn-lg btn-outline cursor-pointer rounded-full">
            <Music className="size-5" aria-hidden />
            Open Music
          </Link>
        </div>
      </div>
    </section>
  );
}

/** Cinema Home: hero billboard and the rails beneath it. */
export function HomePage() {
  const { libraryRevision, scan, system, isAdmin } = useAuth();
  const { watchRevision } = useVideoPlayer();
  const { data, error, loading, reload } = useAsync((signal) => api.cinemaHome(signal), [libraryRevision, watchRevision]);
  const scanning = scan?.scanning === true;
  const trackCount = system?.counts.tracks ?? 0;

  // New titles surface while the scan is still running, not only when it finishes.
  useEffect(() => {
    if (!scanning) return;
    const timer = window.setInterval(reload, SCAN_REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [scanning, reload]);

  if (!data) {
    if (error && !loading) return <ErrorState message={error} onRetry={reload} />;
    return <HomeSkeleton />;
  }

  if (isEmpty(data)) {
    return (
      <div className="pt-10">
        {scanning ? (
          <EmptyState
            icon={ScanLine}
            title="Scanning your library…"
            message={`${formatCount(scan?.files_scanned ?? 0)} files inspected so far. Titles appear here as soon as they are indexed.`}
            action={<Spinner className="size-6 text-green" />}
          />
        ) : (
          <EmptyState
            icon={Clapperboard}
            title={trackCount > 0 ? "No films or series yet" : "Your library is empty"}
            message={
              isAdmin
                ? "Point Bopfin at the folders that hold your movies, shows and music, then run a scan."
                : "Ask the server admin to add a library — it will appear here as soon as it has been scanned."
            }
            action={
              isAdmin && (
                <Link to={routes.settings} className="btn btn-primary cursor-pointer">
                  <FolderPlus className="size-4" aria-hidden />
                  Add a library
                </Link>
              )
            }
          />
        )}
        <MusicStrip tracks={trackCount} />
      </div>
    );
  }

  return (
    <div className="animate-fade-in pb-16">
      {data.hero ? <HeroBillboard item={data.hero} /> : <div className="h-8" />}
      <div className="relative mt-7 space-y-7 md:space-y-9">
        <Rail title="Continue Watching" items={data.continue_watching} variant="landscape" />
        <Rail title="Recently Added" items={data.recently_added} />
        <Rail title="Movies" to={routes.movies} items={data.movies} />
        <Rail title="TV Shows" to={routes.shows} items={data.shows} />
        <MusicStrip tracks={trackCount} />
        <Rail title="My Favorites" items={data.favorites} />
        {data.genres.map((genre) => (
          <Rail key={genre.name} title={genre.name} items={genre.items} />
        ))}
      </div>
    </div>
  );
}
