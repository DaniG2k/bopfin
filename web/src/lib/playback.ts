import type { HlsQuality, MediaItem } from "../api/types";

/**
 * Decides between Direct Play and server-side HLS transcoding.
 *
 * Real libraries are full of `.avi` (Xvid/DivX), `.ogm` and HEVC `.mkv` files
 * that no browser `<video>` element can open, so anything that is not a
 * browser-native container + codec pair goes straight to HLS.
 */

const NATIVE_CONTAINERS = new Set(["mp4", "m4v", "webm"]);
const WEBM_VIDEO_CODECS = new Set(["vp8", "vp9", "av1"]);

/** Video codecs browsers can't be trusted to decode. */
const TRANSCODE_VIDEO_CODECS = new Set([
  "hevc",
  "h265",
  "mpeg4",
  "xvid",
  "divx",
  "msmpeg4",
  "msmpeg4v1",
  "msmpeg4v2",
  "msmpeg4v3",
  "mpeg1video",
  "mpeg2video",
  "vc1",
  "wmv1",
  "wmv2",
  "wmv3",
  "theora",
  "rv30",
  "rv40",
  "flv1",
  "h263",
  "prores",
  "mjpeg",
  "dvvideo",
]);

/** Audio codecs that play silently (or not at all) in most browsers; probed per-browser. */
const AUDIO_PROBES: Record<string, string> = {
  ac3: 'audio/mp4; codecs="ac-3"',
  eac3: 'audio/mp4; codecs="ec-3"',
  dts: 'audio/mp4; codecs="dtsc"',
  dca: 'audio/mp4; codecs="dtsc"',
  truehd: 'audio/mp4; codecs="mlpa"',
  mlp: 'audio/mp4; codecs="mlpa"',
};

let probeElement: HTMLVideoElement | null = null;

function canPlay(mime: string): boolean {
  probeElement ??= document.createElement("video");
  return probeElement.canPlayType(mime) !== "";
}

function containerTokens(container: string | null): string[] {
  if (!container) return [];
  return container
    .toLowerCase()
    .split(/[,\s]+/)
    .map((token) => token.replace(/^\./, ""))
    .filter(Boolean);
}

function isNativeContainer(item: MediaItem): boolean {
  const tokens = containerTokens(item.container);
  const video = (item.video_codec ?? "").toLowerCase();
  if (tokens.includes("matroska") || tokens.includes("mkv")) {
    // ffprobe reports WebM as "matroska,webm"; only genuine WebM codecs are native.
    return tokens.includes("webm") && WEBM_VIDEO_CODECS.has(video);
  }
  return tokens.some((token) => NATIVE_CONTAINERS.has(token));
}

export function needsTranscode(item: MediaItem): boolean {
  if (!isNativeContainer(item)) return true;
  const video = (item.video_codec ?? "").toLowerCase();
  if (TRANSCODE_VIDEO_CODECS.has(video)) return true;
  const probe = AUDIO_PROBES[(item.audio_codec ?? "").toLowerCase()];
  return probe !== undefined && !canPlay(probe);
}

const QUALITY_HEIGHT: Record<Exclude<HlsQuality, "original">, number> = {
  "1080p": 1080,
  "720p": 720,
  "480p": 480,
};

/** HLS ladders worth offering: never upscale past the source. */
export function hlsQualitiesFor(item: MediaItem): HlsQuality[] {
  const height = item.height ?? 0;
  const scaled = (Object.keys(QUALITY_HEIGHT) as Exclude<HlsQuality, "original">[]).filter(
    (quality) => height === 0 || QUALITY_HEIGHT[quality] <= Math.max(height, 480),
  );
  return ["original", ...scaled];
}
