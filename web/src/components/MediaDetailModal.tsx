import { useMemo, useState, type ReactNode } from "react";
import { Check, Eye, EyeOff, Play, RotateCcw, Star, X } from "lucide-react";
import { api, errorMessage } from "../api/client";
import type { MediaDetail, MediaItem, MediaStreamInfo, Season, ShowDetail } from "../api/types";
import {
  canResume,
  channelsLabel,
  codecLabel,
  containerLabel,
  episodeCode,
  formatBytes,
  formatDate,
  formatRuntime,
  languageName,
  plural,
  progressRatio,
  resolutionLabel,
  seasonLabel,
} from "../lib/format";
import { useAsync } from "../lib/hooks";
import { needsTranscode } from "../lib/playback";
import { closeDetail, detailTarget, useRoute } from "../lib/router";
import { useToast } from "../context/ToastContext";
import { useVideoPlayer } from "../context/VideoPlayerContext";
import { MediaMetaRow } from "./HeroBillboard";
import { MediaArt } from "./MediaArt";
import { PosterCard, ProgressBar, remainingLabel } from "./PosterCard";
import { ErrorState, FavoriteButton, Modal, Pill, Spinner, cx } from "./ui";

/** Rich detail sheet for movies and shows, driven by `?movie=` / `?show=` in the URL. */
export function MediaDetailModal() {
  const target = detailTarget(useRoute());
  if (!target) return null;
  return (
    <Modal onClose={closeDetail} label="Title details" className="max-w-4xl overflow-hidden" align="top">
      {target.kind === "movie" ? <MovieDetail key={target.id} id={target.id} /> : <ShowDetailView key={target.id} id={target.id} />}
    </Modal>
  );
}

// ── Shared chrome ────────────────────────────────────────────────────────────

function DetailHeader({
  backdrop,
  poster,
  title,
  eyebrow,
  children,
}: {
  backdrop: string | null;
  poster: string | null;
  title: string;
  eyebrow?: string | null;
  children: ReactNode;
}) {
  return (
    <header className="relative">
      <div className="relative aspect-[16/7] max-h-[50vh] min-h-52 w-full overflow-hidden">
        <MediaArt src={backdrop ?? poster} title={title} variant="backdrop" bare eager className="absolute inset-0" imgClassName={cx("object-[50%_22%]", !backdrop && "scale-110 blur-2xl")} />
        <div className="absolute inset-0 bg-gradient-to-t from-card via-card/15 to-transparent" />
        <div className="absolute inset-0 bg-gradient-to-r from-card/20 via-transparent to-transparent" />
      </div>
      <button
        type="button"
        onClick={closeDetail}
        className="icon-btn absolute z-10 top-3 right-3 cursor-pointer bg-soft text-ink backdrop-blur hover:bg-lilac"
        aria-label="Close details"
      >
        <X className="size-5" aria-hidden />
      </button>
      <div className="relative -mt-32 bg-gradient-to-t from-card via-card via-70% to-transparent px-5 pt-24 pb-5 sm:px-9">
        {eyebrow && <div className="mb-2 text-xs font-bold tracking-[0.2em] text-ink uppercase">{eyebrow}</div>}
        <h2 className="max-w-2xl wrap-anywhere font-display text-3xl leading-[1.05] text-balance text-ink sm:text-5xl">
          {title}
        </h2>
        <div className="mt-4 flex flex-wrap items-center gap-2.5">{children}</div>
      </div>
    </header>
  );
}

function DetailLoading() {
  return (
    <div className="flex h-[60vh] items-center justify-center text-muted">
      <Spinner className="size-7" />
    </div>
  );
}

function PlayButton({ item, label }: { item: MediaItem; label?: string }) {
  const { playVideo } = useVideoPlayer();
  const resume = canResume(item);
  return (
    <>
      <button type="button" className="btn btn-lg btn-primary cursor-pointer" onClick={() => playVideo(item)}>
        <Play className="size-5 fill-current" aria-hidden />
        {label ?? (resume ? "Resume" : "Play")}
      </button>
      {resume && (
        <button
          type="button"
          className="icon-btn icon-btn-ring size-11 cursor-pointer"
          onClick={() => playVideo(item, { restart: true })}
          title="Play from the beginning"
          aria-label="Play from the beginning"
        >
          <RotateCcw className="size-[18px]" aria-hidden />
        </button>
      )}
    </>
  );
}

function WatchedToggle({ item, onChanged }: { item: MediaItem; onChanged: () => void }) {
  const notify = useToast();
  const [busy, setBusy] = useState(false);
  const watched = item.completed;
  const toggle = async () => {
    setBusy(true);
    try {
      await api.setProgress(item.id, {
        position_sec: 0,
        duration_sec: item.runtime_sec || null,
        completed: !watched,
      });
      onChanged();
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't update watch status."), "error");
    } finally {
      setBusy(false);
    }
  };
  return (
    <button
      type="button"
      disabled={busy}
      onClick={() => void toggle()}
      className="icon-btn icon-btn-ring size-11 cursor-pointer"
      title={watched ? "Mark as unwatched" : "Mark as watched"}
      aria-label={watched ? "Mark as unwatched" : "Mark as watched"}
    >
      {watched ? <EyeOff className="size-[18px]" aria-hidden /> : <Eye className="size-[18px]" aria-hidden />}
    </button>
  );
}

function SideFact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <p className="text-sm leading-relaxed">
      <span className="text-muted">{label}: </span>
      <span className="text-ink">{children}</span>
    </p>
  );
}

// ── Movie (or stand-alone episode) ───────────────────────────────────────────

function streamLabel(stream: MediaStreamInfo): string {
  const parts = [languageName(stream.language) ?? stream.title ?? `Track ${stream.index}`, codecLabel(stream.codec)];
  if (stream.kind === "audio") parts.push(channelsLabel(stream.channels));
  if (stream.external) parts.push("External");
  return parts.filter(Boolean).join(" · ");
}

function TechSpecs({ detail }: { detail: MediaDetail }) {
  const { item, streams } = detail;
  const resolution = resolutionLabel(item.width, item.height);
  const audio = streams.filter((stream) => stream.kind === "audio");
  const subtitles = streams.filter((stream) => stream.kind === "subtitle");
  const transcode = needsTranscode(item);

  const specs: [string, string | null][] = [
    ["Resolution", item.width && item.height ? `${item.width}×${item.height}${resolution ? ` (${resolution})` : ""}` : resolution],
    ["Video", [codecLabel(item.video_codec), item.hdr ? "HDR" : null].filter(Boolean).join(" · ") || null],
    ["Audio", [codecLabel(item.audio_codec), channelsLabel(item.audio_channels)].filter(Boolean).join(" · ") || null],
    ["Container", containerLabel(item.container)],
    ["File size", item.file_size > 0 ? formatBytes(item.file_size) : null],
    ["Added", formatDate(item.added_at)],
  ];

  return (
    <section className="rounded-xl border border-edge bg-soft p-5">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <h3 className="section-title text-base md:text-base">Technical Specs</h3>
        <Pill tone={transcode ? "hires" : "lossless"} title={transcode ? "This file is converted to HLS on the fly for your browser" : "The original file is streamed untouched"}>
          {transcode ? "HLS Transcode" : "Direct Play"}
        </Pill>
      </div>
      <dl className="grid grid-cols-2 gap-x-6 gap-y-4 sm:grid-cols-3">
        {specs.map(
          ([label, value]) =>
            value && (
              <div key={label}>
                <dt className="text-[11px] font-semibold tracking-wider text-muted uppercase">{label}</dt>
                <dd className="mt-0.5 font-mono text-sm text-ink">{value}</dd>
              </div>
            ),
        )}
      </dl>
      {(audio.length > 0 || subtitles.length > 0) && (
        <div className="mt-5 grid gap-4 border-t border-edge pt-4 sm:grid-cols-2">
          {(
            [
              ["Audio tracks", audio],
              ["Subtitles", subtitles],
            ] as const
          ).map(
            ([label, list]) =>
              list.length > 0 && (
                <div key={label}>
                  <div className="mb-2 text-[11px] font-semibold tracking-wider text-muted uppercase">{label}</div>
                  <ul className="flex flex-wrap gap-1.5">
                    {list.map((stream) => (
                      <li key={stream.index} className="rounded-md border border-edge bg-soft px-2 py-1 text-xs text-muted">
                        {streamLabel(stream)}
                      </li>
                    ))}
                  </ul>
                </div>
              ),
          )}
        </div>
      )}
    </section>
  );
}

function MovieDetail({ id }: { id: string }) {
  const { watchRevision } = useVideoPlayer();
  const { data, error, reload } = useAsync((signal) => api.media(id, signal), [id, watchRevision]);

  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  if (!data) return <DetailLoading />;

  const { item, similar, next_episode: nextEpisode } = data;
  const isEpisode = item.kind === "episode";
  const remaining = remainingLabel(item);

  return (
    <div className="animate-fade-in">
      <DetailHeader
        backdrop={item.backdrop_url ?? item.thumb_url}
        poster={item.poster_url}
        title={item.title}
        eyebrow={isEpisode ? [item.show_title, episodeCode(item)].filter(Boolean).join(" · ") : null}
      >
        <PlayButton item={item} />
        <FavoriteButton kind="media" id={item.id} initial={item.favorite} className="icon-btn icon-btn-ring size-11" />
        <WatchedToggle item={item} onChanged={reload} />
      </DetailHeader>

      <div className="space-y-8 px-5 pt-2 pb-8 sm:px-9">
        {remaining && (
          <div className="flex max-w-sm items-center gap-3">
            <ProgressBar ratio={progressRatio(item)} className="flex-1 rounded-full" />
            <span className="text-xs font-medium text-muted">{remaining}</span>
          </div>
        )}

        <div className="grid gap-6 md:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
          <div>
            <MediaMetaRow item={item} />
            {item.tagline && <p className="mt-4 text-base font-medium text-muted italic">{item.tagline}</p>}
            <p className="mt-3 text-[15px] leading-relaxed text-ink">
              {item.overview || "No synopsis is available for this title yet. Add a TMDB API key in Settings to fetch rich metadata."}
            </p>
          </div>
          <div className="space-y-2">
            {item.genres.length > 0 && <SideFact label="Genres">{item.genres.join(", ")}</SideFact>}
            {item.completed && (
              <SideFact label="Status">
                <span className="inline-flex items-center gap-1 text-green">
                  <Check className="size-3.5" aria-hidden /> Watched
                </span>
              </SideFact>
            )}
            {nextEpisode && (
              <SideFact label="Up next">
                {[episodeCode(nextEpisode), nextEpisode.title].filter(Boolean).join(" · ")}
              </SideFact>
            )}
          </div>
        </div>

        <TechSpecs detail={data} />

        {similar.length > 0 && (
          <section>
            <h3 className="section-title mb-4">More Like This</h3>
            <div className="grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5">
              {similar.slice(0, 10).map((other) => (
                <PosterCard key={other.id} entity={other} />
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}

// ── Show ─────────────────────────────────────────────────────────────────────

/** Regular seasons in order, specials (season 0) last. */
function orderedSeasons(seasons: Season[]): Season[] {
  return [...seasons].sort((a, b) => (a.season_number || Number.MAX_SAFE_INTEGER) - (b.season_number || Number.MAX_SAFE_INTEGER));
}

/** The episode a "Play" press should start: in-progress first, then the first unwatched, then the pilot. */
function upNext(seasons: Season[]): MediaItem | null {
  const episodes = seasons.flatMap((season) => season.episodes);
  return episodes.find(canResume) ?? episodes.find((episode) => !episode.completed) ?? episodes[0] ?? null;
}

function EpisodeRow({ episode }: { episode: MediaItem }) {
  const { playVideo } = useVideoPlayer();
  const remaining = remainingLabel(episode);
  return (
    <li>
      <button
        type="button"
        onClick={() => playVideo(episode)}
        className="group/ep flex w-full cursor-pointer items-center gap-4 rounded-xl p-3 text-left transition hover:bg-lilac"
      >
        <span className="hidden w-7 shrink-0 text-center font-display text-xl font-bold text-muted sm:block">
          {episode.episode_number ?? "–"}
        </span>
        <div className="relative aspect-video w-32 shrink-0 overflow-hidden rounded-lg ring-1 ring-edge sm:w-40">
          <MediaArt
            src={episode.thumb_url ?? episode.backdrop_url}
            title={episode.title}
            subtitle={episodeCode(episode)}
            variant="thumb"
            className="absolute inset-0"
          />
          <span className="absolute inset-0 flex items-center justify-center bg-black/45 opacity-0 transition group-hover/ep:opacity-100">
            <span className="flex size-10 items-center justify-center rounded-full bg-primary text-on-primary">
              <Play className="ml-0.5 size-4 fill-current" aria-hidden />
            </span>
          </span>
          <ProgressBar ratio={episode.completed ? 0 : progressRatio(episode)} className="absolute inset-x-0 bottom-0" />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline justify-between gap-3">
            <h4 className="truncate text-[15px] font-semibold text-ink">
              <span className="text-muted sm:hidden">{episode.episode_number}. </span>
              {episode.title}
            </h4>
            <span className="flex shrink-0 items-center gap-2 text-xs text-muted">
              {episode.completed && <Check className="size-3.5 text-green" aria-label="Watched" />}
              {remaining ?? formatRuntime(episode.runtime_sec)}
            </span>
          </div>
          <p className="mt-1 line-clamp-2 text-sm leading-snug text-muted">{episode.overview || "No synopsis available."}</p>
        </div>
      </button>
    </li>
  );
}

function ShowBody({ detail }: { detail: ShowDetail }) {
  const { show } = detail;
  const seasons = useMemo(() => orderedSeasons(detail.seasons), [detail.seasons]);
  const next = useMemo(() => upNext(seasons), [seasons]);
  const [selected, setSelected] = useState<number | null>(null);
  const seasonNumber = selected ?? next?.season_number ?? seasons[0]?.season_number ?? 1;
  const season = seasons.find((candidate) => candidate.season_number === seasonNumber) ?? seasons[0];

  const started = next !== null && (canResume(next) || seasons.some((s) => s.episodes.some((episode) => episode.completed)));
  const nextCode = next ? episodeCode(next) : null;

  return (
    <div className="animate-fade-in">
      <DetailHeader backdrop={show.backdrop_url} poster={show.poster_url} title={show.title} eyebrow="Series">
        {next && <PlayButton item={next} label={`${canResume(next) ? "Resume" : started ? "Continue" : "Play"}${nextCode ? ` ${nextCode}` : ""}`} />}
      </DetailHeader>

      <div className="space-y-8 px-5 pt-2 pb-8 sm:px-9">
        <div className="grid gap-6 md:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
          <div>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm font-medium text-ink">
              {show.rating !== null && show.rating > 0 && (
                <span className="inline-flex items-center gap-1 font-semibold text-violet">
                  <Star className="size-4 fill-current" aria-hidden />
                  {show.rating.toFixed(1)}
                </span>
              )}
              {show.year && <span>{show.year}</span>}
              <span>{plural(show.season_count, "Season")}</span>
              <span>{plural(show.episode_count, "Episode")}</span>
            </div>
            <p className="mt-3 text-[15px] leading-relaxed text-ink">
              {show.overview || "No synopsis is available for this series yet. Add a TMDB API key in Settings to fetch rich metadata."}
            </p>
          </div>
          <div className="space-y-2">
            {show.genres.length > 0 && <SideFact label="Genres">{show.genres.join(", ")}</SideFact>}
            <SideFact label="Added">{formatDate(show.added_at)}</SideFact>
          </div>
        </div>

        {season ? (
          <section>
            <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
              <h3 className="section-title">Episodes</h3>
              {seasons.length > 6 ? (
                <select
                  className="field w-auto cursor-pointer py-2"
                  value={season.season_number}
                  onChange={(event) => setSelected(Number(event.target.value))}
                  aria-label="Season"
                >
                  {seasons.map((option) => (
                    <option key={option.season_number} value={option.season_number}>
                      {seasonLabel(option.season_number)} ({option.episodes.length})
                    </option>
                  ))}
                </select>
              ) : (
                seasons.length > 1 && (
                  <div className="no-scrollbar flex gap-2 overflow-x-auto" role="tablist" aria-label="Season">
                    {seasons.map((option) => (
                      <button
                        key={option.season_number}
                        type="button"
                        role="tab"
                        aria-selected={option.season_number === season.season_number}
                        onClick={() => setSelected(option.season_number)}
                        className={cx("chip cursor-pointer", option.season_number === season.season_number && "chip-active")}
                      >
                        {seasonLabel(option.season_number)}
                      </button>
                    ))}
                  </div>
                )
              )}
            </div>
            <ul className="-mx-3 divide-y divide-edge">
              {season.episodes.map((episode) => (
                <EpisodeRow key={episode.id} episode={episode} />
              ))}
            </ul>
          </section>
        ) : (
          <p className="text-sm text-muted">No episodes have been scanned for this series yet.</p>
        )}
      </div>
    </div>
  );
}

function ShowDetailView({ id }: { id: string }) {
  const { watchRevision } = useVideoPlayer();
  const { data, error, reload } = useAsync((signal) => api.show(id, signal), [id, watchRevision]);
  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  if (!data) return <DetailLoading />;
  return <ShowBody detail={data} />;
}
