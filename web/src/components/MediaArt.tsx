import { useState, type CSSProperties } from "react";
import { Clapperboard } from "lucide-react";
import { hashString, initials } from "../lib/format";
import { cx } from "./ui";

export type ArtVariant = "poster" | "backdrop" | "thumb" | "album" | "artist";

interface MediaArtProps {
  src: string | null | undefined;
  /** Drives the deterministic fallback: the same title always gets the same artwork. */
  title: string;
  subtitle?: string | null;
  variant: ArtVariant;
  /** Sizing, aspect ratio and rounding live on the wrapper. */
  className?: string;
  imgClassName?: string;
  eager?: boolean;
  /** Fallback without typography, for surfaces that already print the title (hero, headers). */
  bare?: boolean;
}

/** Dark artwork grounds keep cover lettering readable in either theme. */
const PALETTES: [string, string, string][] = [
  ["#252047", "#433a84", "#5745cc"],
  ["#193439", "#155553", "#04775b"],
  ["#3b1e38", "#752f58", "#b01340"],
  ["#211b48", "#553673", "#6144c8"],
  ["#1c2448", "#304e75", "#4f46e5"],
  ["#1c333a", "#32556b", "#04775b"],
];

/** URLs that already 404'd this session, so remounts skip straight to the fallback. */
const failedSources = new Set<string>();

function fallbackStyle(seed: number, wide: boolean): CSSProperties {
  const [deep, mid, glow] = PALETTES[seed % PALETTES.length];
  const angle = 115 + ((seed >>> 4) % 90);
  const x = 15 + ((seed >>> 8) % 70);
  const y = wide ? 20 + ((seed >>> 12) % 40) : 8 + ((seed >>> 12) % 30);
  return {
    backgroundColor: deep,
    backgroundImage: [
      `radial-gradient(90% 70% at ${x}% ${y}%, ${glow}59 0%, transparent 62%)`,
      `linear-gradient(${angle}deg, ${mid} 0%, ${deep} 72%)`,
    ].join(","),
  };
}

/** Faint horizontal scanlines: reads as film stock on posters and as grooves on sleeves. */
const GRAIN: CSSProperties = {
  backgroundImage: "repeating-linear-gradient(0deg, rgb(255 255 255 / 0.035) 0 1px, transparent 1px 4px)",
};

const VINYL: CSSProperties = {
  backgroundImage:
    "repeating-radial-gradient(circle at center, #050506 0 1.2%, #17171a 1.2% 2.4%), conic-gradient(from 20deg, transparent 0 12%, rgb(255 255 255 / 0.14) 16%, transparent 22% 62%, rgb(255 255 255 / 0.1) 66%, transparent 72%)",
  backgroundBlendMode: "screen",
};

/** A small landscape for titles without server artwork. No external asset requests. */
function Horizon({ seed, wide }: { seed: number; wide: boolean }) {
  const x = wide ? 108 + (seed % 25) : 56 + (seed % 48);
  const y = 26 + ((seed >>> 4) % 14);
  const sky = ["#c9bdff", "#93efda", "#ffb7cb"][seed % 3];
  return (
    <svg className="absolute inset-0 size-full" viewBox="0 0 160 100" preserveAspectRatio="xMidYMid slice" aria-hidden>
      <g fill={sky}>
        <circle cx={x} cy={y} r="31" opacity=".08" />
        <circle cx={x} cy={y} r="23" opacity=".16" />
        <circle cx={x} cy={y} r="16" />
        <path d="M43 15l1 3 3 1-3 1-1 3-1-3-3-1 3-1zM99 8l.6 2 2 .6-2 .6-.6 2-.6-2-2-.6 2-.6zM130 22l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z" />
        <path d="M0 60Q35 20 76 47T160 41V100H0Z" opacity=".4" />
        <path d="M0 34Q38 73 93 49T160 51V100H0Z" opacity=".3" />
      </g>
      <path d="M0 56Q35 38 78 58T160 48V100H0Z" fill={PALETTES[seed % PALETTES.length][1]} />
      <path d="M0 66Q35 86 88 66T160 78V100H0Z" fill={PALETTES[seed % PALETTES.length][0]} />
    </svg>
  );
}

function Fallback({ title, subtitle, variant, bare }: Pick<MediaArtProps, "title" | "subtitle" | "variant" | "bare">) {
  const seed = hashString(`${variant === "album" || variant === "artist" ? "music" : "cinema"}:${title}`);
  const glow = PALETTES[seed % PALETTES.length][2];

  if (bare) {
    return (
      <div className="absolute inset-0" style={fallbackStyle(seed, variant !== "poster")}>
        {variant !== "album" && variant !== "artist" && <Horizon seed={seed} wide={variant !== "poster"} />}
        <div className="absolute inset-0" style={GRAIN} />
      </div>
    );
  }

  if (variant === "album") {
    return (
      <div className="@container absolute inset-0" style={fallbackStyle(seed, false)}>
        <div className="absolute inset-0" style={GRAIN} />
        <div
          className="absolute top-1/2 left-1/2 aspect-square w-[74%] -translate-x-1/2 -translate-y-[58%] rounded-full shadow-[0_6px_30px_rgb(0_0_0/0.7)]"
          style={VINYL}
        >
          <div
            className="absolute top-1/2 left-1/2 flex aspect-square w-[36%] -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full font-display font-extrabold text-on-art/95"
            style={{ backgroundColor: glow, fontSize: "8cqw" }}
          >
            {initials(title)}
            <span className="absolute size-[14%] rounded-full bg-theater" />
          </div>
        </div>
        <div className="absolute inset-x-[7cqw] bottom-[6cqw]">
          <div className="truncate font-display leading-tight font-bold text-on-art" style={{ fontSize: "8.5cqw" }}>
            {title}
          </div>
          {subtitle && (
            <div className="truncate font-medium text-on-art/90" style={{ fontSize: "6cqw" }}>
              {subtitle}
            </div>
          )}
        </div>
      </div>
    );
  }

  if (variant === "artist") {
    return (
      <div className="@container absolute inset-0 flex items-center justify-center" style={fallbackStyle(seed, false)}>
        <div className="absolute inset-0" style={GRAIN} />
        <span className="relative font-display font-extrabold tracking-tight text-on-art/90" style={{ fontSize: "34cqw" }}>
          {initials(title)}
        </span>
      </div>
    );
  }

  const wide = variant !== "poster";
  return (
    <div className="@container absolute inset-0" style={fallbackStyle(seed, wide)}>
      <Horizon seed={seed} wide={wide} />
      <div className="absolute inset-0" style={GRAIN} />
      <div className="absolute inset-0 bg-gradient-to-t from-black/80 via-black/55 to-transparent" />
      <Clapperboard
        className="absolute text-on-art/25"
        style={wide ? { top: "6cqw", right: "6cqw", width: "7cqw", height: "7cqw" } : { top: "9cqw", left: "9cqw", width: "13cqw", height: "13cqw" }}
        aria-hidden
      />
      <div className="absolute" style={wide ? { left: "6cqw", right: "20cqw", bottom: "6cqw" } : { left: "9cqw", right: "9cqw", bottom: "10cqw" }}>
        <div
          className="mb-[0.4em] truncate font-mono font-semibold tracking-[0.28em] text-on-art/90 uppercase"
          style={{ fontSize: wide ? "2.4cqw" : "4.6cqw" }}
        >
          {subtitle || "Bopfin Cinema"}
        </div>
        <div
          className={cx("font-display leading-[0.98] font-semibold tracking-tight break-words text-on-art", wide ? "line-clamp-2" : "line-clamp-4")}
          style={{ fontSize: wide ? "6.4cqw" : "13cqw" }}
        >
          {title}
        </div>
      </div>
    </div>
  );
}

/**
 * Artwork with a designed fallback. When `poster_url` / `art_url` is null or the
 * image 404s, a deterministic violet, mint or blush cover with the title set in
 * type is rendered instead, so an unmatched library still looks intentional.
 */
export function MediaArt({ src, title, subtitle, variant, className, imgClassName, eager = false, bare = false }: MediaArtProps) {
  const [loaded, setLoaded] = useState(false);
  const [broken, setBroken] = useState(false);
  const [seenSrc, setSeenSrc] = useState(src);
  if (seenSrc !== src) {
    setSeenSrc(src);
    setLoaded(false);
    setBroken(false);
  }

  const usable = src && !broken && !failedSources.has(src) ? src : null;
  // Callers may position the frame themselves (`absolute inset-0`); only default to `relative` otherwise.
  const positioned = /(?:^|\s)(?:absolute|fixed|sticky|relative)(?:\s|$)/.test(className ?? "");

  return (
    <div className={cx("isolate overflow-hidden bg-soft", !positioned && "relative", className)}>
      {usable ? (
        <>
          {!loaded && <div className="skeleton absolute inset-0" />}
          <img
            src={usable}
            alt=""
            loading={eager ? "eager" : "lazy"}
            decoding="async"
            draggable={false}
            onLoad={() => setLoaded(true)}
            onError={() => {
              failedSources.add(usable);
              setBroken(true);
            }}
            className={cx(
              "absolute inset-0 size-full object-cover transition-opacity duration-500",
              loaded ? "opacity-100" : "opacity-0",
              imgClassName,
            )}
          />
        </>
      ) : (
        <Fallback title={title} subtitle={subtitle} variant={variant} bare={bare} />
      )}
    </div>
  );
}
