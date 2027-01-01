import { memo, useMemo, useState } from "react";
import { Disc3, Play } from "lucide-react";
import { api, errorMessage } from "../../api/client";
import type { Album, AlbumSort, Track } from "../../api/types";
import { formatRuntime, plural } from "../../lib/format";
import { useDebounced } from "../../lib/hooks";
import { Link, routes } from "../../lib/router";
import { useAudioEngine } from "../../context/AudioPlayerContext";
import { useToast } from "../../context/ToastContext";
import { MediaArt } from "../../components/MediaArt";
import { ErrorState, Pill, SelectField, Spinner } from "../../components/ui";
import { MusicGridTab } from "./MusicGridTab";
import { ALBUM_GRID, BackLink, DetailHeader, PlayActions, TrackTable, useMusicDetail } from "./shared";

const SORTS: { id: AlbumSort; label: string }[] = [
  { id: "artist", label: "Artist" },
  { id: "title", label: "Title" },
  { id: "year", label: "Year" },
  { id: "added", label: "Recently added" },
];

/** Memoised: "Show all" keeps thousands of cards mounted while the toolbar around them re-renders. */
export const AlbumCard = memo(function AlbumCard({ album }: { album: Album }) {
  const engine = useAudioEngine();
  const notify = useToast();
  const [busy, setBusy] = useState(false);

  const play = async () => {
    setBusy(true);
    try {
      const { tracks } = await api.album(album.id);
      engine.playTracks(tracks, 0, album.title);
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't play that album."), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <article className="group/card relative">
      <div className="relative">
        <Link to={routes.album(album.id)} className="block cursor-pointer" aria-label={`${album.title} by ${album.artist}`}>
          <MediaArt
            src={album.art_url}
            title={album.title}
            subtitle={album.artist}
            variant="album"
            className="aspect-square w-full rounded-2xl shadow-card ring-1 ring-edge transition duration-300 ease-out-expo group-hover/card:-translate-y-1 group-hover/card:shadow-panel group-hover/card:ring-accent"
          />
        </Link>
        <button
          type="button"
          onClick={() => void play()}
          disabled={busy}
          className="absolute right-2.5 bottom-2.5 flex size-11 translate-y-2 cursor-pointer items-center justify-center rounded-full bg-primary text-on-primary opacity-0 shadow-xl transition duration-200 hover:scale-105 focus-visible:translate-y-0 focus-visible:opacity-100 group-hover/card:-translate-y-1 group-hover/card:opacity-100"
          aria-label={`Play ${album.title}`}
        >
          {busy ? <Spinner className="size-5" /> : <Play className="ml-0.5 size-5 fill-current" aria-hidden />}
        </button>
      </div>
      <Link to={routes.album(album.id)} className="mt-2.5 block cursor-pointer" tabIndex={-1}>
        <div className="truncate text-sm font-semibold text-ink">{album.title}</div>
        <div className="truncate text-xs text-muted">{[album.artist, album.year].filter(Boolean).join(" · ")}</div>
      </Link>
    </article>
  );
});

export function AlbumGridSkeleton({ count = 14 }: { count?: number }) {
  return (
    <div className={ALBUM_GRID} aria-busy="true">
      {Array.from({ length: count }, (_, i) => (
        <div key={i}>
          <div className="skeleton aspect-square rounded-lg" />
          <div className="skeleton mt-3 h-3 w-3/4 rounded" />
          <div className="skeleton mt-2 h-2.5 w-1/2 rounded" />
        </div>
      ))}
    </div>
  );
}

export function AlbumsTab({ genre }: { genre: string }) {
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<AlbumSort>("artist");
  const q = useDebounced(search.trim(), 250);

  return (
    <MusicGridTab
      label="Albums"
      noun="album"
      icon={Disc3}
      search={search}
      onSearch={setSearch}
      toolbar={<SelectField value={sort} options={SORTS} onChange={setSort} label="Sort albums" className="flex-1 sm:w-44 sm:flex-none" />}
      queryKey={JSON.stringify([q, genre, sort])}
      fetchPage={(offset, limit, signal) => api.albums({ q, genre, sort, limit, offset }, signal)}
      renderItem={(album) => <AlbumCard key={album.id} album={album} />}
      skeleton={<AlbumGridSkeleton />}
      emptyMessage={q || genre ? "Try a different filter." : "Albums appear here after a Music library has been scanned."}
    />
  );
}

/** Splits an album into discs when it has more than one. */
function byDisc(tracks: Track[]): { disc: number; tracks: Track[] }[] {
  const discs = new Map<number, Track[]>();
  for (const track of tracks) {
    const disc = track.disc_number ?? 1;
    discs.set(disc, [...(discs.get(disc) ?? []), track]);
  }
  return [...discs.entries()].sort(([a], [b]) => a - b).map(([disc, list]) => ({ disc, tracks: list }));
}

export function AlbumDetail({ id }: { id: string }) {
  const engine = useAudioEngine();
  const { data, error, reload } = useMusicDetail(id, api.album, routes.albums);
  const discs = useMemo(() => byDisc(data?.tracks ?? []), [data]);
  const ordered = useMemo(() => discs.flatMap((entry) => entry.tracks), [discs]);

  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  if (!data) {
    return (
      <div className="flex h-[60vh] items-center justify-center">
        <Spinner className="size-8 text-muted" />
      </div>
    );
  }

  const { album, tracks } = data;
  const losslessCount = tracks.filter((track) => track.lossless).length;
  const hiRes = tracks.some((track) => track.lossless && (track.sample_rate ?? 0) > 48000);

  return (
    <div className="animate-fade-in pb-16">
      <div className="px-4 pt-6 md:px-12">
        <BackLink to={routes.albums}>Albums</BackLink>
      </div>
      <DetailHeader
        art={album.art_url}
        artTitle={album.title}
        artVariant="album"
        eyebrow="Album"
        title={album.title}
        subtitle={
          <Link to={routes.artist(album.artist_id)} className="cursor-pointer transition hover:text-violet hover:underline">
            {album.artist}
          </Link>
        }
        facts={[album.year ? String(album.year) : null, album.genre, plural(album.track_count || tracks.length, "track"), formatRuntime(album.duration_sec)]}
      >
        <PlayActions tracks={ordered} label={album.title} onShuffle={() => void engine.startShuffle({ album_id: album.id }, album.title)} />
        {losslessCount > 0 && (
          <Pill tone={hiRes ? "hires" : "lossless"} title={`${losslessCount} of ${tracks.length} tracks are lossless`}>
            {hiRes ? "Hi-Res Lossless" : losslessCount === tracks.length ? "Lossless" : "Partly lossless"}
          </Pill>
        )}
      </DetailHeader>

      <div className="space-y-6 px-1 md:px-9">
        {discs.map(({ disc, tracks: discTracks }) => (
          <section key={disc}>
            {discs.length > 1 && (
              <h2 className="mb-1 flex items-center gap-2 px-3 text-sm font-semibold text-muted">
                <Disc3 className="size-4 text-muted" aria-hidden />
                Disc {disc}
              </h2>
            )}
            {/* Each disc plays into the full album so playback continues across discs. */}
            <TrackTable tracks={discTracks} queue={ordered} label={album.title} compact numbering="track" />
          </section>
        ))}
      </div>
    </div>
  );
}
