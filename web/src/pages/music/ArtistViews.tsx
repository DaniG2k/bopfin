import { memo, useState } from "react";
import { MicVocal } from "lucide-react";
import { api } from "../../api/client";
import type { Artist } from "../../api/types";
import { plural } from "../../lib/format";
import { useDebounced } from "../../lib/hooks";
import { Link, routes } from "../../lib/router";
import { useAudioEngine } from "../../context/AudioPlayerContext";
import { MediaArt } from "../../components/MediaArt";
import { ErrorState, Spinner } from "../../components/ui";
import { AlbumCard } from "./AlbumViews";
import { MusicGridTab } from "./MusicGridTab";
import { ALBUM_GRID, BackLink, DetailHeader, PlayActions, TrackTable, useMusicDetail } from "./shared";

/** Rows shown on an artist page before "Show all" is pressed. */
const TRACK_PREVIEW = 50;

const ArtistCard = memo(function ArtistCard({ artist }: { artist: Artist }) {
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
});

function ArtistGridSkeleton() {
  return (
    <div className={ALBUM_GRID} aria-busy="true">
      {Array.from({ length: 14 }, (_, i) => (
        <div key={i}>
          <div className="skeleton aspect-square rounded-full" />
          <div className="skeleton mx-auto mt-3 h-3 w-2/3 rounded" />
        </div>
      ))}
    </div>
  );
}

export function ArtistsTab() {
  const [search, setSearch] = useState("");
  const q = useDebounced(search.trim(), 250);

  return (
    <MusicGridTab
      label="Artists"
      noun="artist"
      icon={MicVocal}
      search={search}
      onSearch={setSearch}
      queryKey={q}
      fetchPage={(offset, limit, signal) => api.artists({ q, limit, offset }, signal)}
      renderItem={(artist) => <ArtistCard key={artist.id} artist={artist} />}
      skeleton={<ArtistGridSkeleton />}
      emptyMessage={q ? "Try a different name." : "Artists appear here after a Music library has been scanned."}
    />
  );
}

export function ArtistDetail({ id }: { id: string }) {
  const engine = useAudioEngine();
  const { data, error, reload } = useMusicDetail(id, api.artist, routes.artists);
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
