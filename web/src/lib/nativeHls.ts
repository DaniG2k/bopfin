/**
 * What the player has to work out by itself when the browser plays HLS without hls.js: whether
 * a stream really is over, and when the server needs to hear that somebody is still there.
 */

/** How far the end of a stream may be from where it was expected. */
const END_TOLERANCE_SEC = 10;
/** Containers often claim to be a little longer than their picture. */
const RUNTIME_TOLERANCE = 0.02;
/** With this much video in its buffer, a playing browser may not ask for more for a while. */
const LARGE_BUFFER_SEC = 45;

export interface HlsPlaylist {
  /** Seconds of video produced so far. */
  duration: number;
  /** The transcoder is done, and nothing will be added (RFC 8216, section 4.3.3.4). */
  finished: boolean;
}

export type PlaylistCheck =
  | { status: "ok"; playlist: HlsPlaylist; confirmedComplete: boolean }
  | { status: "transcode_failed" }
  | { status: "unavailable" };

export function parseHlsPlaylist(source: string): HlsPlaylist {
  const segments = source.matchAll(/^#EXTINF:([\d.]+)/gm);
  return {
    duration: [...segments].reduce((total, match) => total + Number(match[1]), 0),
    finished: /^#EXT-X-ENDLIST\s*$/m.test(source),
  };
}

/**
 * Value for `PUT /api/v1/media/:id/progress`'s `completed` field. For native HLS, sending `null`
 * lets the server auto-mark the title watched at 93% before the end of the stream is confirmed.
 */
export function progressCompleted(confirmedCompleted: boolean, nativeHls: boolean): boolean | null {
  if (confirmedCompleted) return true;
  return nativeHls ? false : null;
}

interface StreamEnd {
  /** Result of checking the HLS playlist when playback ended. */
  check: PlaylistCheck;
  /** Media time at which playback ended. */
  reached: number;
  /** Position in the title at which the stream begins. */
  offset: number;
  /** Length of the title as scanned, or 0 if unknown. */
  runtime: number;
  /** The stream is about to be replaced, because the viewer went somewhere else or it broke. */
  restartPending: boolean;
}

/**
 * What to do when the browser reports the end of a stream. WebKit also does that when segments
 * are gone, or when everything made so far has been played while the transcoder is still busy.
 * Neither may mark the title as watched.
 */
export function decideEnd({ check, reached, offset, runtime, restartPending }: StreamEnd): "complete" | "recover" | "ignore" {
  if (restartPending) return "ignore";
  if (check.status === "transcode_failed") return "recover";
  const missing = runtime - (offset + reached);
  if (check.status === "unavailable") {
    return runtime > 0 && missing <= END_TOLERANCE_SEC ? "complete" : "recover";
  }
  const { playlist, confirmedComplete } = check;
  const playedAll = playlist.finished && playlist.duration - reached <= END_TOLERANCE_SEC;
  if (!playedAll) return "recover";
  // When the server confirms FFmpeg exited cleanly with `#EXT-X-ENDLIST`, trust the finished
  // stream even when container runtime metadata disagrees.
  if (confirmedComplete) return "complete";
  // Without server confirmation, guard against a truncated playlist using the scanned runtime.
  const isWholeTitle = runtime <= 0 || missing <= Math.max(END_TOLERANCE_SEC, runtime * RUNTIME_TOLERANCE);
  return isWholeTitle ? "complete" : "recover";
}

interface PlaybackState {
  paused: boolean;
  /** Playback is over: it reached the end or failed for good. */
  over: boolean;
  /** Seconds of video in the buffer after the current position. */
  bufferedAhead: number;
}

/**
 * Whether the server has to be told that its HLS session is still wanted. Fetching segments does
 * that as well, but WebKit fetches nothing while it is paused or has plenty in its buffer.
 */
export function needsKeepAlive({ paused, over, bufferedAhead }: PlaybackState): boolean {
  return !over && (paused || bufferedAhead >= LARGE_BUFFER_SEC);
}
