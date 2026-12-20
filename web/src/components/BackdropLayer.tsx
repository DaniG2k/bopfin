import { useEffect, useState, type CSSProperties } from "react";
import type { BackgroundPreset, SystemStatus } from "../api/types";
import { useAuth } from "../context/AuthContext";
import { cx } from "./ui";

export type BackdropScene = Exclude<BackgroundPreset, "default" | "custom">;

/**
 * How opaque the `--paper` wash over an image is, per theme. Each value is the lowest at
 * which ink, muted and violet text still clear WCAG AA (4.5:1) over the image's darkest
 * colour in the light theme and its brightest in the dark theme.
 */
interface Veil {
  light: number;
  dark: number;
}

export const BACKDROP_SCENES: { id: BackdropScene; name: string; caption: string; veil: Veil }[] = [
  { id: "ridge", name: "Beyond the Ridge", caption: "Sunrise over a mountain lake", veil: { light: 0.86, dark: 0.8 } },
  { id: "signal", name: "Midnight Signal", caption: "City lights after dark", veil: { light: 0.86, dark: 0.76 } },
  { id: "dunes", name: "Amber Dunes", caption: "Desert hills at golden hour", veil: { light: 0.83, dark: 0.8 } },
  { id: "tides", name: "Quiet Tides", caption: "A sailboat on a still bay", veil: { light: 0.82, dark: 0.8 } },
  { id: "afterglow", name: "Afterglow", caption: "Aurora over violet peaks", veil: { light: 0.85, dark: 0.81 } },
];

/** An upload can be anything, so its veil is budgeted for pure black and pure white. */
const CUSTOM_VEIL: Veil = { light: 0.88, dark: 0.81 };

/** The scenes are wide banners whose subject sits right of centre; keep it in frame when cropped. */
export const SCENE_FIT = "h-full w-full object-cover object-[70%_50%]";

export function sceneSrc(scene: BackdropScene): string {
  return `/backdrops/${scene}.svg`;
}

interface Backdrop {
  src: string;
  veil: Veil;
  custom: boolean;
}

function resolveBackdrop(system: SystemStatus | null): Backdrop | null {
  const preset = system?.background_preset ?? "default";
  if (preset === "custom") {
    return system?.background_url ? { src: system.background_url, veil: CUSTOM_VEIL, custom: true } : null;
  }
  const scene = BACKDROP_SCENES.find((entry) => entry.id === preset);
  return scene ? { src: sceneSrc(scene.id), veil: scene.veil, custom: false } : null;
}

function BackdropImage({ src, custom, onError }: { src: string; custom: boolean; onError: () => void }) {
  const [loaded, setLoaded] = useState(false);
  return (
    <img
      src={src}
      alt=""
      decoding="async"
      draggable={false}
      onLoad={() => setLoaded(true)}
      onError={onError}
      className={cx(
        "transition-opacity duration-700",
        // Photos get a light frost so busy detail never competes with the page.
        custom ? "h-full w-full scale-[1.02] object-cover blur-[6px]" : cx(SCENE_FIT, "saturate-[1.3]"),
        loaded ? "opacity-100" : "opacity-0",
      )}
    />
  );
}

/**
 * The server's chosen background, fixed behind every page. Renders nothing for the
 * default preset, which keeps Bopfin's own pastel wash.
 */
export function BackdropLayer() {
  const { system } = useAuth();
  const chosen = resolveBackdrop(system);
  const chosenSrc = chosen?.src ?? null;
  // An image that won't load (a removed upload, a dropped connection) counts as no backdrop at
  // all, so the pastel wash comes back instead of a blank page. Choosing it again retries.
  const [failedSrc, setFailedSrc] = useState<string | null>(null);
  useEffect(() => setFailedSrc(null), [chosenSrc]);
  const backdrop = chosen && chosen.src !== failedSrc ? chosen : null;
  const active = backdrop !== null;

  // The pastel wash (`#root::before`) would tint the image, so it steps aside.
  useEffect(() => {
    if (!active) return;
    const root = document.documentElement;
    root.dataset.backdrop = "";
    return () => {
      delete root.dataset.backdrop;
    };
  }, [active]);

  if (!backdrop) return null;
  return (
    <div className="pointer-events-none fixed inset-0 -z-10 overflow-hidden" aria-hidden>
      <BackdropImage key={backdrop.src} src={backdrop.src} custom={backdrop.custom} onError={() => setFailedSrc(backdrop.src)} />
      <div
        className="absolute inset-0 bg-paper opacity-(--veil-light) [[data-theme=dark]_&]:opacity-(--veil-dark)"
        style={{ "--veil-light": backdrop.veil.light, "--veil-dark": backdrop.veil.dark } as CSSProperties}
      />
    </div>
  );
}
