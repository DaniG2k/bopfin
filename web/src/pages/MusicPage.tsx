import { useEffect, useRef, useState } from "react";
import { Dices, Disc3, Heart, ListMusic, MicVocal, Music, RefreshCw, Shuffle, Sparkles, type LucideIcon } from "lucide-react";
import { api } from "../api/client";
import type { MusicStats, ShuffleMode } from "../api/types";
import { formatBytes, formatCount, formatLibraryDuration } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { Link, routes, useRoute } from "../lib/router";
import { useAudioEngine, useAudioPlayer } from "../context/AudioPlayerContext";
import { useAuth } from "../context/AuthContext";
import { DeckCounter } from "../components/AudioPlayerBar";
import { GlidePill } from "../components/GlidePill";
import { Segmented, Spinner, cx } from "../components/ui";
import { AlbumDetail, AlbumsTab } from "./music/AlbumViews";
import { ArtistDetail, ArtistsTab } from "./music/ArtistViews";
import { PlaylistDetail, PlaylistsTab } from "./music/PlaylistViews";
import { ALL_TRACKS, filterLabel, type TrackFilter } from "./music/shared";
import { TracksTab } from "./music/TracksTab";

/** Genre pills shown before the row starts to scroll. */
const TOP_GENRES = 24;

const SHUFFLE_MODES: { id: ShuffleMode; label: string; icon: LucideIcon; title: string }[] = [
  { id: "smart", label: "Smart Shuffle", icon: Sparkles, title: "Artist-spaced: the same artist never clusters" },
  { id: "uniform", label: "Pure Random", icon: Dices, title: "Uniform Fisher–Yates over every matching track" },
];

const MODE_BLURB: Record<ShuffleMode, string> = {
  smart: "Every matching track is dealt exactly once, with each artist spread evenly across the deck so no one dominates a stretch.",
  uniform: "A cryptographically seeded Fisher–Yates shuffle over the whole library. Truly uniform: clusters and streaks included.",
};

type Tab = "songs" | "albums" | "artists" | "playlists";

const TABS: { id: Tab; label: string; to: string; icon: LucideIcon }[] = [
  { id: "songs", label: "Tracks", to: routes.songs, icon: Music },
  { id: "albums", label: "Albums", to: routes.albums, icon: Disc3 },
  { id: "artists", label: "Artists", to: routes.artists, icon: MicVocal },
  { id: "playlists", label: "Playlists", to: routes.playlists, icon: ListMusic },
];

function sameFilter(a: TrackFilter, b: TrackFilter): boolean {
  return a.kind === b.kind && a.genre === b.genre;
}

function matchingCount(filter: TrackFilter, stats: MusicStats | null): number | null {
  if (!stats) return null;
  if (filter.kind === "all") return stats.total_tracks;
  if (filter.kind === "lossless") return stats.lossless_tracks;
  if (filter.kind === "genre") return stats.genres.find((genre) => genre.name === filter.genre)?.count ?? null;
  return null; // The favorites count isn't part of the stats payload.
}

function Stat({ value, label }: { value: string; label: string }) {
  return (
    <div>
      <dd className="font-display text-xl text-ink tabular-nums md:text-2xl">{value}</dd>
      <dt className="text-[11px] font-semibold tracking-wider text-muted uppercase">{label}</dt>
    </div>
  );
}

/** The flagship: one button that deals the entire library into a single no-repeat deck. */
function ShuffleHero({ stats, filter, onFilter }: { stats: MusicStats | null; filter: TrackFilter; onFilter: (filter: TrackFilter) => void }) {
  const engine = useAudioEngine();
  const player = useAudioPlayer();
  const { starting, shuffleMode, source } = player;
  const count = matchingCount(filter, stats);
  const onDeck = source?.kind === "shuffle";

  const start = () =>
    void engine.startShuffle(
      {
        genre: filter.kind === "genre" ? filter.genre : null,
        lossless_only: filter.kind === "lossless",
        favorites_only: filter.kind === "favorites",
      },
      filterLabel(filter),
    );

  const buttonLabel =
    filter.kind === "all"
      ? "Shuffle Entire Library"
      : `Shuffle ${count !== null ? `${formatCount(count)} ` : ""}${filter.kind === "genre" ? filter.genre : filterLabel(filter)} Tracks`;

  const pills: { filter: TrackFilter; label: string; icon?: LucideIcon; count?: number }[] = [
    { filter: ALL_TRACKS, label: "All", count: stats?.total_tracks },
    { filter: { kind: "lossless", genre: "" }, label: "Lossless", icon: Sparkles, count: stats?.lossless_tracks },
    { filter: { kind: "favorites", genre: "" }, label: "Favorites", icon: Heart },
    ...(stats?.genres ?? [])
      .slice()
      .sort((a, b) => b.count - a.count)
      .slice(0, TOP_GENRES)
      .map((genre) => ({ filter: { kind: "genre" as const, genre: genre.name }, label: genre.name, count: genre.count })),
  ];

  const losslessShare = stats && stats.total_tracks > 0 ? Math.round((stats.lossless_tracks / stats.total_tracks) * 100) : 0;

  return (
    <section className="relative isolate overflow-hidden" aria-label="Library shuffle">
      <div className="record absolute top-8 right-[7%] -z-10 hidden w-[26%] max-w-80 lg:block" aria-hidden>
        <div className={cx("record-grooves", player.playing ? "animate-[spin_14s_linear_infinite]" : "animate-[spin_60s_linear_infinite]")} />
        <div className="absolute inset-[32%] grid place-items-center rounded-full border-4 border-mint bg-card shadow-card">
          <img src="/bopfin-logo.png" alt="" className="w-[70%]" />
        </div>
      </div>

      <div className="animate-rise px-4 pt-8 pb-6 md:px-12 md:pt-12">
        <div className="max-w-3xl lg:w-[65%]">
          <div className="inline-flex items-center gap-2 rounded-full bg-mint px-3 py-1.5 text-xs font-bold tracking-wider text-green uppercase">
            <span className="size-2 rounded-full bg-green" aria-hidden />
            True Global Shuffle
          </div>
          <h1 className="mt-3 font-display text-4xl leading-[1.03] text-balance text-ink sm:text-5xl lg:text-6xl">
            Your entire library.
            <br />
            <span className="text-violet">One perfect shuffle.</span>
          </h1>
          <p className="mt-4 max-w-2xl text-[15px] leading-relaxed text-muted md:text-base">{MODE_BLURB[shuffleMode]}</p>

          <div className="mt-7 flex flex-wrap items-center gap-4">
            <button
              type="button"
              onClick={start}
              disabled={starting || count === 0}
              className="btn btn-primary cursor-pointer btn-lg"
            >
              {starting ? <Spinner className="size-6" /> : <Shuffle className="size-6" aria-hidden />}
              {buttonLabel}
            </button>
            <Segmented value={shuffleMode} options={SHUFFLE_MODES} onChange={engine.setShuffleMode} label="Shuffle algorithm" />
          </div>

          {onDeck && (
            <div className="mt-4 inline-flex max-w-full items-center gap-2 rounded-full border border-green/25 bg-mint py-1 pr-1 pl-4">
              <DeckCounter state={player} />
              <button
                type="button"
                onClick={() => void engine.reshuffle()}
                disabled={starting}
                className="btn btn-sm cursor-pointer rounded-full text-green hover:bg-soft"
                title="Deal a brand-new order; the current track keeps playing"
              >
                <RefreshCw className={cx("size-3.5", starting && "animate-spin")} aria-hidden />
                Reshuffle
              </button>
            </div>
          )}
        </div>

        <dl className="mt-8 grid grid-cols-3 gap-y-4 rounded-3xl border border-edge bg-card px-4 py-5 text-center shadow-card sm:grid-cols-6">
          {stats ? (
            <>
              <Stat value={formatCount(stats.total_tracks)} label="Tracks" />
              <Stat value={formatCount(stats.total_albums)} label="Albums" />
              <Stat value={formatCount(stats.total_artists)} label="Artists" />
              <Stat value={formatLibraryDuration(stats.total_duration_sec)} label="Of music" />
              <Stat value={formatBytes(stats.total_size_bytes)} label="On disk" />
              <Stat value={`${losslessShare}%`} label="Lossless" />
            </>
          ) : (
            Array.from({ length: 5 }, (_, i) => <div key={i} className="skeleton h-11 w-20 rounded-lg" />)
          )}
        </dl>

        <div className="no-scrollbar -mx-4 mt-6 flex gap-2 overflow-x-auto px-4 md:-mx-12 md:px-12" role="radiogroup" aria-label="Filter the shuffle and the track list">
          {pills.map((pill) => {
            const selected = sameFilter(pill.filter, filter);
            const Icon = pill.icon;
            return (
              <button
                key={`${pill.filter.kind}:${pill.filter.genre}`}
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => onFilter(selected && pill.filter.kind !== "all" ? ALL_TRACKS : pill.filter)}
                className={cx("chip cursor-pointer backdrop-blur-sm", selected && "chip-active")}
              >
                {Icon && <Icon className="size-3.5" aria-hidden />}
                {pill.label}
                {pill.count !== undefined && <span className="font-mono text-[11px]">{formatCount(pill.count)}</span>}
              </button>
            );
          })}
        </div>
      </div>
    </section>
  );
}

/** Survives trips to an album / artist page and back. */
let rememberedFilter: TrackFilter = ALL_TRACKS;

function MusicHub({ tab }: { tab: Tab }) {
  const { libraryRevision } = useAuth();
  const stats = useAsync((signal) => api.musicStats(signal), [libraryRevision]);
  const [filter, setFilterState] = useState<TrackFilter>(rememberedFilter);
  const setFilter = (next: TrackFilter) => {
    rememberedFilter = next;
    setFilterState(next);
  };

  // Switching tabs keeps the reader at the tab bar instead of throwing them back to the hero.
  const tabsAnchor = useRef<HTMLDivElement | null>(null);
  const previousTab = useRef(tab);
  useEffect(() => {
    if (previousTab.current === tab) return;
    previousTab.current = tab;
    const anchor = tabsAnchor.current;
    if (!anchor) return;
    const top = anchor.getBoundingClientRect().top + window.scrollY - 64;
    if (window.scrollY > top) window.scrollTo(0, top);
  }, [tab]);

  return (
    <div className="pb-16">
      <ShuffleHero stats={stats.data} filter={filter} onFilter={setFilter} />

      <div ref={tabsAnchor} />
      <nav className="sticky top-16 z-30 bg-paper/90 px-4 py-2 backdrop-blur-xl md:px-12" aria-label="Music sections">
        <div className="switch no-scrollbar overflow-x-auto">
          <GlidePill value={tab} />
          {TABS.map(({ id, label, to, icon: Icon }) => (
            <Link
              key={id}
              to={to}
              keepScroll
              aria-current={tab === id ? "page" : undefined}
              className="nav-link"
            >
              <Icon className="hidden size-4 sm:block" aria-hidden />
              {label}
            </Link>
          ))}
        </div>
      </nav>

      <div className="px-4 pt-6 md:px-12">
        {tab === "songs" && <TracksTab filter={filter} />}
        {tab === "albums" && <AlbumsTab genre={filter.kind === "genre" ? filter.genre : ""} />}
        {tab === "artists" && <ArtistsTab />}
        {tab === "playlists" && <PlaylistsTab />}
      </div>
    </div>
  );
}

/** `/music/*`: the shuffle hub with its tabs, plus album / artist / playlist detail pages. */
export function MusicPage() {
  const { segments } = useRoute();
  const section = segments[1];
  const id = segments[2];

  if (id && section === "albums") return <AlbumDetail key={id} id={id} />;
  if (id && section === "artists") return <ArtistDetail key={id} id={id} />;
  if (id && section === "playlists") return <PlaylistDetail key={id} id={id} />;

  const tab: Tab = section === "albums" || section === "artists" || section === "playlists" ? section : "songs";
  return <MusicHub tab={tab} />;
}
