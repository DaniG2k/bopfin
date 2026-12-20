import { Info, Play, Star } from "lucide-react";
import type { MediaItem } from "../api/types";
import { canResume, episodeCode, formatRuntime, mediaPills, progressRatio } from "../lib/format";
import { useVideoPlayer } from "../context/VideoPlayerContext";
import { MediaArt } from "./MediaArt";
import { ProgressBar, openItemDetail, remainingLabel } from "./PosterCard";
import { FavoriteButton, Pill } from "./ui";

/** Meta line shared by the hero and the detail modal: rating, year, certificate, runtime, tech pills. */
export function MediaMetaRow({ item, className = "" }: { item: MediaItem; className?: string }) {
  const runtime = formatRuntime(item.runtime_sec);
  return (
    <div className={`flex flex-wrap items-center gap-x-3 gap-y-2 text-sm font-medium text-ink ${className}`}>
      {item.rating !== null && item.rating > 0 && (
        <span className="inline-flex items-center gap-1 font-semibold text-violet">
          <Star className="size-4 fill-current" aria-hidden />
          {item.rating.toFixed(1)}
        </span>
      )}
      {item.year && <span>{item.year}</span>}
      {item.content_rating && <span className="rounded border border-edge px-1.5 text-xs leading-5">{item.content_rating}</span>}
      {runtime && <span>{runtime}</span>}
      <span className="flex flex-wrap gap-1.5">
        {mediaPills(item).map((pill) => (
          <Pill key={pill} tone={pill === "HDR" ? "hires" : "neutral"}>
            {pill}
          </Pill>
        ))}
      </span>
    </div>
  );
}

/** Featured title at the top of Cinema Home. */
export function HeroBillboard({ item }: { item: MediaItem }) {
  const { playVideo } = useVideoPlayer();
  const isEpisode = item.kind === "episode";
  const title = isEpisode && item.show_title ? item.show_title : item.title;
  const code = episodeCode(item);
  const resume = canResume(item);
  const remaining = remainingLabel(item);
  const backdrop = item.backdrop_url ?? item.thumb_url;

  return (
    <section className="relative mx-4 mt-4 flex min-h-[400px] items-center overflow-hidden rounded-3xl border border-edge bg-card shadow-card md:mx-12 md:mt-6 lg:min-h-[460px]" aria-label={`Featured: ${title}`}>
      {backdrop || !item.poster_url ? (
        <MediaArt
          key={item.id}
          src={backdrop}
          title={title}
          variant="backdrop"
          bare
          eager
          className="absolute inset-x-0 top-0 h-64 md:inset-y-0 md:left-[38%] md:h-auto"
          imgClassName="animate-kenburns object-[50%_20%]"
        />
      ) : (
        // Poster-only titles: a blurred wash of the one-sheet stands in for the backdrop.
        <div className="absolute inset-x-0 top-0 h-64 overflow-hidden bg-card md:inset-y-0 md:left-[38%] md:h-auto">
          <img src={item.poster_url} alt="" className="size-full scale-125 object-cover opacity-55 blur-3xl" draggable={false} />
          <MediaArt
            src={item.poster_url}
            title={title}
            variant="poster"
            eager
            className="absolute top-1/2 right-[10%] hidden aspect-[2/3] h-[78%] -translate-y-1/2 rounded-2xl shadow-panel ring-1 ring-edge lg:block"
          />
        </div>
      )}

      <div className="absolute inset-x-0 top-0 h-64 bg-gradient-to-t from-card from-20% via-card/15 to-transparent md:hidden" />
      <div className="absolute inset-y-0 left-[38%] hidden w-[38%] bg-gradient-to-r from-card via-card/95 to-transparent md:block" />

      <div className="animate-rise relative w-full px-4 pt-54 pb-7 wrap-anywhere md:w-[55%] md:p-8 lg:p-10">
        <div className="max-w-2xl">
          <div className="mb-3 flex items-center gap-2 text-xs font-bold tracking-widest text-violet uppercase">
            <span className="h-4 w-1 rounded-full bg-accent" aria-hidden />
            {isEpisode ? [code, item.title].filter(Boolean).join(" · ") : item.genres.slice(0, 3).join(" · ") || "Featured Film"}
          </div>

          <h1 className="font-display text-4xl leading-[1.02] text-balance text-ink sm:text-5xl lg:text-6xl">
            {title}
          </h1>

          {item.tagline && <p className="mt-3 text-lg font-medium text-ink italic">{item.tagline}</p>}

          <MediaMetaRow item={item} className="mt-4" />

          {item.overview && (
            <p className="mt-4 line-clamp-3 max-w-xl text-[15px] leading-relaxed text-ink md:text-base">{item.overview}</p>
          )}

          {resume && (
            <div className="mt-5 flex max-w-sm items-center gap-3">
              <ProgressBar ratio={progressRatio(item)} className="flex-1 rounded-full" />
              {remaining && <span className="text-xs font-medium text-muted">{remaining}</span>}
            </div>
          )}

          <div className="mt-6 flex flex-wrap items-center gap-2 lg:gap-3">
            <button type="button" className="btn btn-lg max-lg:px-3 max-lg:text-sm max-[22.5rem]:px-2 max-[22.5rem]:gap-1 max-[22.5rem]:text-xs btn-primary cursor-pointer" onClick={() => playVideo(item)}>
              <Play className="size-5 fill-current" aria-hidden />
              {resume ? "Resume" : "Play"}
            </button>
            <button type="button" className="btn btn-lg max-lg:px-3 max-lg:text-sm max-[22.5rem]:px-2 max-[22.5rem]:gap-1 max-[22.5rem]:text-xs btn-outline cursor-pointer" onClick={() => openItemDetail(item)}>
              <Info className="size-5" aria-hidden />
              More Info
            </button>
            <FavoriteButton kind="media" id={item.id} initial={item.favorite} className="icon-btn icon-btn-ring size-12 max-[22.5rem]:size-10" iconClassName="size-5" />
          </div>
        </div>
      </div>
    </section>
  );
}
