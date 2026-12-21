import type { MediaItem, Track } from "../api/types";

const numberFormat = new Intl.NumberFormat();

export function formatCount(value: number): string {
  return numberFormat.format(value);
}

export function plural(count: number, noun: string, pluralNoun = `${noun}s`): string {
  return `${formatCount(count)} ${count === 1 ? noun : pluralNoun}`;
}

/** Clock style: `3:07`, `1:02:45`. */
export function formatClock(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) seconds = 0;
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** Runtime style: `2h 14m`, `47m`. */
export function formatRuntime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  const minutes = Math.max(1, Math.round(seconds / 60));
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m}m`;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

/** Long-form library duration: `47 days`, `312 hours`. */
export function formatLibraryDuration(seconds: number): string {
  const hours = seconds / 3600;
  if (hours >= 72) return `${formatCount(Math.round(hours / 24))} days`;
  if (hours >= 1) return `${formatCount(Math.round(hours))} hours`;
  return `${Math.max(1, Math.round(seconds / 60))} min`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  const exponent = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** exponent;
  return `${value >= 100 || exponent === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[exponent]}`;
}

export function formatDate(iso: string | null): string {
  if (!iso) return "Never";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

/** A calendar day (`YYYY-MM-DD`) as the same day wherever the browser is. */
export function formatDay(day: string): string {
  return formatDate(/^\d{4}-\d{2}-\d{2}$/.test(day) ? `${day}T00:00:00` : day);
}

export function formatRelative(iso: string | null): string {
  if (!iso) return "never";
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return "—";
  const diff = Math.max(0, Date.now() - then) / 1000;
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  if (diff < 86400 * 30) return `${Math.floor(diff / 86400)}d ago`;
  return formatDate(iso);
}

// ── Video specs ─────────────────────────────────────────────────────────────

export function resolutionLabel(width: number | null, height: number | null): string | null {
  const w = width ?? 0;
  const h = height ?? 0;
  if (w === 0 && h === 0) return null;
  if (w >= 7000 || h >= 4000) return "8K";
  if (w >= 3200 || h >= 1800) return "4K";
  if (w >= 2400 || h >= 1300) return "1440p";
  if (w >= 1800 || h >= 1000) return "1080p";
  if (w >= 1200 || h >= 700) return "720p";
  if (w >= 700 || h >= 460) return "480p";
  return "SD";
}

export function channelsLabel(channels: number | null): string | null {
  if (!channels) return null;
  if (channels === 1) return "Mono";
  if (channels === 2) return "Stereo";
  if (channels === 6) return "5.1";
  if (channels === 7) return "6.1";
  if (channels === 8) return "7.1";
  return `${channels}ch`;
}

const CODEC_LABELS: Record<string, string> = {
  h264: "H.264",
  avc: "H.264",
  avc1: "H.264",
  hevc: "HEVC",
  h265: "HEVC",
  av1: "AV1",
  vp9: "VP9",
  vp8: "VP8",
  mpeg2video: "MPEG-2",
  mpeg4: "MPEG-4",
  vc1: "VC-1",
  aac: "AAC",
  ac3: "DD",
  eac3: "DD+",
  truehd: "TrueHD",
  dts: "DTS",
  "dts-hd": "DTS-HD",
  dca: "DTS",
  flac: "FLAC",
  alac: "ALAC",
  opus: "OPUS",
  vorbis: "VORBIS",
  mp3: "MP3",
  mp2: "MP2",
  wav: "WAV",
  pcm: "PCM",
  ape: "APE",
  wavpack: "WV",
  aiff: "AIFF",
  dsd: "DSD",
  wmav2: "WMA",
  subrip: "SRT",
  srt: "SRT",
  ass: "ASS",
  ssa: "SSA",
  webvtt: "VTT",
  mov_text: "TX3G",
  hdmv_pgs_subtitle: "PGS",
  dvd_subtitle: "VOBSUB",
};

export function codecLabel(codec: string | null | undefined): string | null {
  if (!codec) return null;
  const key = codec.toLowerCase();
  if (CODEC_LABELS[key]) return CODEC_LABELS[key];
  if (key.startsWith("pcm_")) return "PCM";
  return codec.toUpperCase();
}

export function containerLabel(container: string | null): string | null {
  if (!container) return null;
  const c = container.toLowerCase();
  if (c.includes("matroska")) return "MKV";
  if (c.includes("mp4") || c.includes("m4v")) return "MP4";
  if (c.includes("mov")) return "MOV";
  if (c.includes("webm")) return "WEBM";
  if (c.includes("avi")) return "AVI";
  if (c.includes("mpegts")) return "TS";
  return container.split(",")[0]!.toUpperCase();
}

/** Compact technical pills for a movie/episode: `4K`, `HDR`, `5.1`, `HEVC`. */
export function mediaPills(item: MediaItem): string[] {
  const pills: string[] = [];
  const res = resolutionLabel(item.width, item.height);
  if (res) pills.push(res);
  if (item.hdr) pills.push("HDR");
  const ch = channelsLabel(item.audio_channels);
  if (ch && ch !== "Stereo" && ch !== "Mono") pills.push(ch);
  const video = codecLabel(item.video_codec);
  if (video) pills.push(video);
  return pills;
}

export function episodeCode(item: MediaItem): string | null {
  if (item.season_number === null && item.episode_number === null) return null;
  const s = item.season_number !== null ? `S${item.season_number}` : "";
  const e = item.episode_number !== null ? `E${item.episode_number}` : "";
  return s && e ? `${s}:${e}` : s || e;
}

export function seasonLabel(seasonNumber: number): string {
  return seasonNumber === 0 ? "Specials" : `Season ${seasonNumber}`;
}

export function progressRatio(item: MediaItem): number {
  if (item.completed) return 1;
  if (!item.runtime_sec || item.progress_sec <= 0) return 0;
  return Math.min(1, item.progress_sec / item.runtime_sec);
}

/** A resume point is worth offering when it is past the cold open and before the credits. */
export function canResume(item: MediaItem): boolean {
  if (item.completed || item.progress_sec < 10) return false;
  return !item.runtime_sec || item.progress_sec < item.runtime_sec * 0.97;
}

export function languageName(code: string | null): string | null {
  if (!code || code === "und") return null;
  try {
    const name = new Intl.DisplayNames(undefined, { type: "language" }).of(code);
    return name && name !== code ? name : code.toUpperCase();
  } catch {
    return code.toUpperCase();
  }
}

// ── Audio quality ───────────────────────────────────────────────────────────

export interface AudioBadge {
  label: string;
  tone: "lossless" | "hires" | "lossy";
  title: string;
}

function sampleRateLabel(rate: number): string {
  const khz = rate / 1000;
  return `${Number.isInteger(khz) ? khz : khz.toFixed(1)}kHz`;
}

/**
 * `FLAC 96kHz` / `FLAC` / `MP3 320k`. The contract exposes sample rate and bitrate
 * (not bit depth), so hi-res is flagged from sample rates above 48 kHz.
 */
export function audioBadge(track: Pick<Track, "codec" | "lossless" | "bitrate_kbps" | "sample_rate" | "channels">): AudioBadge {
  const codec = codecLabel(track.codec) ?? "AUDIO";
  const details: string[] = [];
  if (track.sample_rate) details.push(sampleRateLabel(track.sample_rate));
  if (track.bitrate_kbps) details.push(`${formatCount(track.bitrate_kbps)} kbps`);
  const ch = channelsLabel(track.channels);
  if (ch) details.push(ch);
  const title = [track.lossless ? "Lossless" : "Lossy", ...details].join(" · ");

  if (track.lossless) {
    const hires = (track.sample_rate ?? 0) > 48000;
    return {
      label: hires && track.sample_rate ? `${codec} ${sampleRateLabel(track.sample_rate)}` : codec,
      tone: hires ? "hires" : "lossless",
      title,
    };
  }
  return {
    label: track.bitrate_kbps ? `${codec} ${track.bitrate_kbps}k` : codec,
    tone: "lossy",
    title,
  };
}

// ── Deterministic artwork seeds ─────────────────────────────────────────────

export function hashString(input: string): number {
  let hash = 2166136261;
  for (let i = 0; i < input.length; i++) {
    hash ^= input.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

export function initials(text: string, max = 2): string {
  const words = text.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) return words[0]!.slice(0, max).toUpperCase();
  return words
    .slice(0, max)
    .map((word) => word[0]!.toUpperCase())
    .join("");
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}
