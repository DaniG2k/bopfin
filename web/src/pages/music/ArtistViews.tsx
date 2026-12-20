import { useState } from "react";
import { MicVocal } from "lucide-react";
import { api } from "../../api/client";
import type { Artist } from "../../api/types";
import { plural } from "../../lib/format";
import { useAsync, useDebounced, useInfiniteSentinel } from "../../lib/hooks";
import { usePagedList } from "../../lib/paging";
import { Link, routes } from "../../lib/router";
import { useAudioEngine } from "../../context/AudioPlayerContext";
import { useAuth } from "../../context/AuthContext";
import { MediaArt } from "../../components/MediaArt";
import { EmptyState, ErrorState, SearchField, Spinner } from "../../components/ui";
import { AlbumCard } from "./AlbumViews";
import { ALBUM_GRID, BackLink, DetailHeader, PlayActions, TrackTable } from "./shared";

/** Rows shown on an artist page before "Show all" is pressed. */
const TRACK_PREVIEW = 50;

function ArtistCard({ artist }: { artist: Artist }) {
  return (
    <Link to={routes.artist(artist.id)} className="group/card block cursor-pointer text-center">
      <MediaArt
        src={artist.art_url}
        title={artist.name}
        variant="artist"
        className="mx-auto aspect-square w-full rounded-full shadow-card ring-1 ring-edge transition duration-300 ease-out-expo group-hover/card:-translate-y-1 group-hover/card:shadow-panel group-hover/card:ring-accent"
      />
      <div className="mt-3 truncate text-sm font-semibold text-ink">{artist.name}</div>
      <div className="truncate text-xs text-muted">
        {plural(artist.album_count, "album")} · {plural(artist.track_count, "track")}
      </div>
    </Link>
  );
}

export function ArtistsTab() {
  const { libraryRevision } = useAuth();
  const [search, setSearch] = useState("");
  const q = useDebounced(search.trim(), 250);
  const list = usePagedList((offset, limit, signal) => api.artists({ q, limit, offset }, signal), [q, libraryRevision]);
  const sentinel = useInfiniteSentinel(list.loadMore, list.hasMore && !list.loadingMore);

  return (
    <section aria-label="Artists">
      <div className="mb-5 flex flex-wrap items-center gap-2">
        <SearchField value={search} onChange={setSearch} placeholder="Filter artists" className="min-w-0 flex-1 sm:max-w-sm" />
        <span className="ml-auto text-sm text-muted tabular-nums">{!list.loading && plural(list.total, "artist")}</span>
      </div>
      {list.error && list.items.length === 0 ? (
        <ErrorState message={list.error} onRetry={list.reload} />
      ) : list.loading && list.items.length === 0 ? (
        <div className={ALBUM_GRID} aria-busy="true">
          {Array.from({ length: 14 }, (_, i) => (
            <div key={i}>
              <div className="skeleton aspect-square rounded-full" />
              <div className="skeleton mx-auto mt-3 h-3 w-2/3 rounded" />
            </div>
          ))}
        </div>
      ) : list.items.length === 0 ? (
        <EmptyState icon={MicVocal} title="No artists found" message={q ? "Try a different name." : "Artists appear here after a Music library has been scanned."} />
      ) : (
        <div className={`${ALBUM_GRID} transition-opacity ${list.loading ? "opacity-50" : ""}`}>
          {list.items.map((artist) => (
            <ArtistCard key={artist.id} artist={artist} />
          ))}
        </div>
      )}
      <div ref={sentinel} className="flex h-16 items-center justify-center">
        {list.loadingMore && <Spinner className="size-6 text-muted" />}
      </div>
    </section>
  );
}

export function ArtistDetail({ id }: { id: string }) {
  const engine = useAudioEngine();
  const { data, error, reload } = useAsync((signal) => api.artist(id, signal), [id]);
  const [showAll, setShowAll] = useState(false);

  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  if (!data) {
    return (
      <div className="flex h-[60vh] items-center justify-center">
        <Spinner className="size-8 text-muted" />
      </div>
    );
  }

  const { artist, albums, tracks } = data;
  const visible = showAll ? tracks : tracks.slice(0, TRACK_PREVIEW);

  return (
    <div className="animate-fade-in pb-16">
      <div className="px-4 pt-6 md:px-12">
        <BackLink to={routes.artists}>Artists</BackLink>
      </div>
      <DetailHeader
        art={artist.art_url}
        artTitle={artist.name}
        artVariant="artist"
        eyebrow="Artist"
        title={artist.name}
        facts={[plural(artist.album_count, "album"), plural(artist.track_count, "track")]}
      >
        <PlayActions tracks={tracks} label={artist.name} onShuffle={() => void engine.startShuffle({ artist_id: artist.id }, artist.name)} />
      </DetailHeader>

      {albums.length > 0 && (
        <section className="px-4 md:px-12">
          <h2 className="section-title mb-4">Albums</h2>
          <div className={ALBUM_GRID}>
            {albums.map((album) => (
              <AlbumCard key={album.id} album={album} />
            ))}
          </div>
        </section>
      )}

      {tracks.length > 0 && (
        <section className="mt-10 px-1 md:px-9">
          <h2 className="section-title mb-3 px-3">Tracks</h2>
          {/* Rows queue the artist's full track list, even while only a preview is rendered. */}
          <TrackTable tracks={visible} queue={tracks} label={artist.name} />
          {!showAll && tracks.length > TRACK_PREVIEW && (
            <div className="mt-4 text-center">
              <button type="button" className="btn btn-outline cursor-pointer rounded-full" onClick={() => setShowAll(true)}>
                Show all {plural(tracks.length, "track")}
              </button>
            </div>
          )}
        </section>
      )}
    </div>
  );
}
