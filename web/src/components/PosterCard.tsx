import { Check, Play, Star } from "lucide-react";
import type { MediaItem, ShowSummary } from "../api/types";
import { canResume, episodeCode, formatRuntime, mediaPills, plural, progressRatio } from "../lib/format";
import { openDetail } from "../lib/router";
import { useVideoPlayer } from "../context/VideoPlayerContext";
import { MediaArt } from "./MediaArt";
import { Pill, cx } from "./ui";

export type CardEntity = MediaItem | ShowSummary;

export function isMediaItem(entity: CardEntity): entity is MediaItem {
  return "kind" in entity;
}

/** Episodes open their show; movies (and orphaned episodes) open their own detail. */
export function openItemDetail(entity: CardEntity): void {
  if (!isMediaItem(entity)) openDetail("show", entity.id);
  else if (entity.kind === "episode" && entity.show_id) openDetail("show", entity.show_id);
  else openDetail("movie", entity.id);
}

/** `1h 12m left` for anything in progress. */
export function remainingLabel(item: MediaItem): string | null {
  if (!canResume(item) || !item.runtime_sec) return null;
  const left = formatRuntime(item.runtime_sec - item.progress_sec);
  return left ? `${left} left` : null;
}

export function ProgressBar({ ratio, className }: { ratio: number; className?: string }) {
  if (ratio <= 0) return null;
  return (
    <div className={cx("h-1 overflow-hidden bg-soft", className)} role="progressbar" aria-valuenow={Math.round(ratio * 100)} aria-valuemin={0} aria-valuemax={100}>
      <div className="h-full progress-fill" style={{ width: `${Math.max(2, ratio * 100)}%` }} />
    </div>
  );
}

interface PosterCardProps {
  entity: CardEntity;
  /** `poster` is the 2:3 one-sheet, `landscape` the 16:9 still used for Continue Watching. */
  variant?: "poster" | "landscape";
  /** Print the title under the artwork (browse grids, where hover isn't available on touch). */
  caption?: boolean;
  className?: string;
}

export function PosterCard({ entity, variant = "poster", caption = false, className }: PosterCardProps) {
  const { playVideo } = useVideoPlayer();
  const media = isMediaItem(entity) ? entity : null;
  const show = isMediaItem(entity) ? null : entity;
  const landscape = variant === "landscape";

  const isEpisode = media?.kind === "episode";
  const heading = (isEpisode && media?.show_title) || entity.title;
  const code = media ? episodeCode(media) : null;
  const ratio = media ? progressRatio(media) : 0;
  const remaining = media ? remainingLabel(media) : null;
  const pills = media ? mediaPills(media).slice(0, 3) : [];

  const meta: string[] = [];
  if (media) {
    if (isEpisode) meta.push([code, media.title].filter(Boolean).join(" · "));
    else if (media.year) meta.push(String(media.year));
    const runtime = remaining ?? formatRuntime(media.runtime_sec);
    if (runtime) meta.push(runtime);
  } else if (show) {
    if (show.year) meta.push(String(show.year));
    meta.push(plural(show.season_count, "Season"));
    meta.push(plural(show.episode_count, "Episode"));
  }

  const art = landscape
    ? ((media ? (media.thumb_url ?? media.backdrop_url) : entity.backdrop_url) ?? null)
    : entity.poster_url;

  return (
    <article className={cx("group/card relative shrink-0", className)}>
      <div
        className={cx(
          "relative overflow-hidden rounded-2xl ring-1 ring-edge transition duration-300 ease-out-expo",
          "group-hover/card:z-10 group-hover/card:-translate-y-1.5 group-hover/card:scale-[1.04] group-hover/card:shadow-panel group-hover/card:ring-accent",
          "group-focus-within/card:ring-accent",
          landscape ? "aspect-video" : "aspect-[2/3]",
        )}
      >
        <MediaArt
          src={art}
          title={heading}
          subtitle={isEpisode ? code : (entity.year?.toString() ?? null)}
          variant={landscape ? "thumb" : "poster"}
          // Landscape cards print their own caption over the still.
          bare={landscape}
          className="absolute inset-0"
        />

        {/* The whole card opens the detail view. */}
        <button
          type="button"
          className="absolute inset-0 cursor-pointer"
          onClick={() => openItemDetail(entity)}
          aria-label={`${heading}${isEpisode && code ? ` ${code}` : ""}: details`}
        />

        {media?.completed && (
          <span className="pointer-events-none absolute top-2 right-2 flex size-6 items-center justify-center rounded-full bg-mint text-green ring-1 ring-edge backdrop-blur-sm" title="Watched">
            <Check className="size-3.5" aria-hidden />
          </span>
        )}

        {landscape ? (
          <div className="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/95 via-black/75 to-transparent px-3 pt-10 pb-3">
            <div className="truncate text-sm font-semibold text-on-art">{heading}</div>
            <div className="truncate text-xs text-on-art">{meta.join(" · ")}</div>
          </div>
        ) : (
          <div className="pointer-events-none absolute inset-x-0 bottom-0 translate-y-3 border-t border-edge bg-card/95 p-3 opacity-0 backdrop-blur-xl transition duration-300 ease-out-expo group-focus-within/card:translate-y-0 group-focus-within/card:opacity-100 group-hover/card:translate-y-0 group-hover/card:opacity-100">
            <div className="line-clamp-2 text-[13px] leading-snug font-semibold text-ink">{heading}</div>
            <div className="mt-0.5 flex items-center gap-1.5 truncate text-[11px] text-muted">
              {entity.rating !== null && entity.rating > 0 && (
                <span className="inline-flex items-center gap-0.5 font-semibold text-violet">
                  <Star className="size-3 fill-current" aria-hidden />
                  {entity.rating.toFixed(1)}
                </span>
              )}
              <span className="truncate">{meta.join(" · ")}</span>
            </div>
            {pills.length > 0 && (
              <div className="mt-2 flex flex-wrap gap-1">
                {pills.map((pill) => (
                  <Pill key={pill} tone={pill === "HDR" ? "hires" : "neutral"}>
                    {pill}
                  </Pill>
                ))}
              </div>
            )}
          </div>
        )}

        {media && (
          <button
            type="button"
            className={cx(
              "absolute flex size-11 scale-90 cursor-pointer items-center justify-center rounded-full bg-primary text-on-primary opacity-0 shadow-xl transition duration-200 hover:scale-105 hover:brightness-95 focus-visible:opacity-100 group-hover/card:scale-100 group-hover/card:opacity-100",
              landscape ? "top-1/2 left-1/2 -translate-x-1/2 -translate-y-[70%]" : "top-3 left-3",
            )}
            onClick={() => playVideo(media)}
            aria-label={`${canResume(media) ? "Resume" : "Play"} ${heading}`}
          >
            <Play className="ml-0.5 size-5 fill-current" aria-hidden />
          </button>
        )}

        <ProgressBar ratio={media?.completed ? 0 : ratio} className="pointer-events-none absolute inset-x-0 bottom-0" />
      </div>
      {caption && (
        <div className="mt-2 px-0.5">
          <div className="truncate text-[13px] font-medium text-ink">{heading}</div>
          <div className="truncate text-xs text-muted">{meta[0] ?? "\u00a0"}</div>
        </div>
      )}
    </article>
  );
}

/** Loading placeholder matching a card's footprint. */
export function PosterSkeleton({ variant = "poster", className }: { variant?: "poster" | "landscape"; className?: string }) {
  return <div className={cx("skeleton shrink-0 rounded-2xl", variant === "landscape" ? "aspect-video" : "aspect-[2/3]", className)} />;
}
