import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type Hls from "hls.js";
import {
  Airplay,
  ArrowLeft,
  Captions,
  Check,
  Maximize,
  Minimize,
  Pause,
  PictureInPicture2,
  Play,
  RotateCcw,
  RotateCw,
  Settings,
  SkipForward,
  TriangleAlert,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { ApiError, api, errorMessage, fetchHlsPlaylist, isAbort, keepHlsAlive, subtitleUrl, videoStreamUrl } from "../api/client";
import type { AirplayLinkRequest, HlsQuality, HlsSession, MediaStreamInfo } from "../api/types";
import { isAirPlaying, supportsAirPlay, useAirPlay } from "../lib/airplay";
import { channelsLabel, clamp, codecLabel, containerLabel, episodeCode, formatClock, languageName } from "../lib/format";
import { isTypingTarget, readStored, useAsync, useKeydown, useScrollLock, writeStored } from "../lib/hooks";
import { decideEnd, needsKeepAlive, progressCompleted } from "../lib/nativeHls";
import { hlsQualitiesFor, needsTranscode } from "../lib/playback";
import { RecoveryBudget } from "../lib/recovery";
import { activeCueText, parseVtt, type Cue } from "../lib/vtt";
import { useVideoPlayer, type VideoSession } from "../context/VideoPlayerContext";
import { MediaArt } from "./MediaArt";
import { Scrubber, Spinner, cx, useEscape } from "./ui";

const PROGRESS_SYNC_MS = 5000;
const HLS_MIME = "application/vnd.apple.mpegurl";
/**
 * How often to check whether the server needs to hear from a native HLS stream. It ends sessions
 * that nobody has fetched anything from for `--transcode-idle-secs`, two minutes by default.
 */
const HLS_KEEP_ALIVE_MS = 30_000;
/** Holding an arrow key must not start a transcoder per keystroke. */
const SEEK_DEBOUNCE_MS = 350;
const HUD_IDLE_MS = 3000;
const SEEK_STEP_SEC = 10;
/** Offer the next episode once this little of the current one remains. */
const NEXT_EPISODE_WINDOW_SEC = 30;
const NEXT_EPISODE_COUNTDOWN_SEC = 8;
const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2];
/** Bitmap subtitle formats can't be converted to WebVTT text. */
const IMAGE_SUBTITLE_CODECS = new Set(["hdmv_pgs_subtitle", "pgssub", "dvd_subtitle", "dvdsub", "dvb_subtitle", "xsub"]);

const STORE = {
  volume: "bopfin.video.volume",
  muted: "bopfin.video.muted",
  subtitleLanguage: "bopfin.video.subtitleLanguage",
};

interface StreamRequest {
  /** `direct` streams the original file; `hls` asks the server for a remux/transcode session. */
  mode: "direct" | "hls";
  quality: HlsQuality;
  audioTrack: number | null;
  /** Position (title timeline) the stream should begin at. */
  startSec: number;
  /** False to come back to a video that was paused. */
  autoplay: boolean;
  /** Bumped to force a fresh session with otherwise identical settings. */
  attempt: number;
}

const noop = () => undefined;

/** Media time up to which playback can go on without loading anything. */
function bufferedEnd(video: HTMLVideoElement): number {
  const { buffered, currentTime } = video;
  for (let i = 0; i < buffered.length; i++) {
    if (buffered.start(i) <= currentTime + 0.5 && buffered.end(i) >= currentTime) return buffered.end(i);
  }
  return currentTime;
}

function trackLabel(stream: MediaStreamInfo, ordinal: number): string {
  const name = languageName(stream.language) ?? stream.title ?? `Track ${ordinal}`;
  const extras = [stream.title && languageName(stream.language) ? stream.title : null, codecLabel(stream.codec)];
  if (stream.kind === "audio") extras.push(channelsLabel(stream.channels));
  if (stream.external) extras.push("External");
  const detail = extras.filter(Boolean).join(" · ");
  return detail ? `${name} — ${detail}` : name;
}

/** Mounts the player whenever a video session is open. */
export function CinemaVideoPlayerHost() {
  const { session } = useVideoPlayer();
  return session ? <CinemaVideoPlayer key={session.nonce} session={session} /> : null;
}

function CinemaVideoPlayer({ session }: { session: VideoSession }) {
  const { item } = session;
  const { playVideo, closeVideo } = useVideoPlayer();

  const containerRef = useRef<HTMLDivElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);

  /** `.avi`, `.ogm`, HEVC `.mkv`… can never Direct Play; they start on HLS immediately. */
  const transcodeOnly = useMemo(() => needsTranscode(item), [item]);
  const [request, setRequest] = useState<StreamRequest>(() => ({
    mode: transcodeOnly ? "hls" : "direct",
    quality: "original",
    audioTrack: null,
    startSec: session.startSec,
    autoplay: true,
    attempt: 0,
  }));
  const requestRef = useRef(request);
  requestRef.current = request;

  const [hlsInfo, setHlsInfo] = useState<HlsSession | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [errorText, setErrorText] = useState<string | null>(null);
  const [directFailed, setDirectFailed] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const [playing, setPlaying] = useState(false);
  const [waiting, setWaiting] = useState(true);
  const [ended, setEnded] = useState(false);
  const [position, setPosition] = useState(session.startSec);
  const [duration, setDuration] = useState(item.runtime_sec);
  const [bufferedTo, setBufferedTo] = useState(0);
  const [volume, setVolume] = useState(() => clamp(Number(readStored<number>(STORE.volume, 1)) || 0, 0, 1));
  const [muted, setMuted] = useState(() => readStored<boolean>(STORE.muted, false) === true);
  const [rate, setRate] = useState(1);
  const [fullscreen, setFullscreen] = useState(false);
  const [hudAwake, setHudAwake] = useState(true);
  const [menu, setMenu] = useState<"tracks" | "settings" | null>(null);
  const [airPlayLinked, setAirPlayLinked] = useState(false);

  const [subtitleIndex, setSubtitleIndex] = useState<number | null>(null);
  const [cues, setCues] = useState<Cue[] | null>(null);
  const [cueText, setCueText] = useState("");
  const [nextDismissed, setNextDismissed] = useState(false);
  const [countdown, setCountdown] = useState<number | null>(null);

  /** Title-timeline seconds that media time zero corresponds to (non-zero for mid-file HLS sessions). */
  const offsetRef = useRef(0);
  const positionRef = useRef(session.startSec);
  const durationRef = useRef(item.runtime_sec);
  const rateRef = useRef(1);
  const startedRef = useRef(false);
  const completedRef = useRef(false);
  /** Playlist the browser plays without hls.js, if it does. */
  const nativePlaylistRef = useRef<string | null>(null);
  /** The stream was loaded from an AirPlay link, which may expire during a long break. */
  const linkedRef = useRef(false);
  /** Ends the current stream on the server and in the browser. */
  const teardownRef = useRef<() => void>(noop);
  /** The current stream broke or was torn down: only a restart gets the video going again. */
  const streamLostRef = useRef(false);
  const [recovery] = useState(() => new RecoveryBudget());
  /** The title has ended or failed for good. */
  const overRef = useRef(false);
  overRef.current = ended || status === "error";
  const endedRef = useRef(false);
  endedRef.current = ended;
  const hudTimer = useRef(0);
  const restartTimer = useRef(0);
  /** True while a session restart is queued: the old session keeps ticking and must not overwrite the seek target. */
  const seekPendingRef = useRef(false);
  const noticeTimer = useRef(0);

  const airPlay = useAirPlay(videoRef);

  const detail = useAsync((signal) => api.media(item.id, signal), [item.id]);
  const streams = detail.data?.streams;
  const nextEpisode = detail.data?.next_episode ?? null;
  const audioStreams = useMemo(() => (streams ?? []).filter((stream) => stream.kind === "audio"), [streams]);
  const subtitleStreams = useMemo(
    () => (streams ?? []).filter((stream) => stream.kind === "subtitle" && !IMAGE_SUBTITLE_CODECS.has(stream.codec.toLowerCase())),
    [streams],
  );

  useScrollLock();

  const flash = useCallback((message: string) => {
    setNotice(message);
    window.clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(null), 4200);
  }, []);

  // ── Progress reporting ─────────────────────────────────────────────────────

  const syncProgress = useCallback(
    (options: { completed?: boolean; keepalive?: boolean } = {}) => {
      if (!startedRef.current) return;
      // Once a title has been finished, later position syncs must not un-finish it.
      if (options.completed) completedRef.current = true;
      const total = durationRef.current;
      void api
        .setProgress(
          item.id,
          {
            position_sec: Math.floor(positionRef.current),
            duration_sec: total > 0 ? Math.round(total) : null,
            completed: progressCompleted(completedRef.current, nativePlaylistRef.current !== null),
          },
          options.keepalive,
        )
        .catch(noop);
    },
    [item.id],
  );

  useEffect(() => {
    if (!playing) return;
    const timer = window.setInterval(() => syncProgress(), PROGRESS_SYNC_MS);
    return () => window.clearInterval(timer);
  }, [playing, syncProgress]);

  // ── Stream lifecycle ───────────────────────────────────────────────────────

  /** Replaces the current stream with a new one that carries on from the same position. */
  const restart = useCallback((patch: Partial<Omit<StreamRequest, "startSec" | "attempt">> = {}) => {
    setRequest((current) => ({ ...current, autoplay: true, ...patch, startSec: positionRef.current, attempt: current.attempt + 1 }));
  }, []);

  const queueRestart = useCallback(
    (delayMs: number) => {
      setWaiting(true);
      seekPendingRef.current = true;
      window.clearTimeout(restartTimer.current);
      restartTimer.current = window.setTimeout(() => restart(), delayMs);
    },
    [restart],
  );

  // Final sync when the player closes, and when the tab itself goes away. A page that goes into
  // the back/forward cache may never return, so its stream ends as well and starts anew if it does.
  useEffect(() => {
    let wasPlaying = true;
    const onPageHide = () => {
      const video = videoRef.current;
      // Before anything has loaded, the element is paused no matter what is about to happen.
      wasPlaying = video && video.readyState > 0 ? !video.paused : requestRef.current.autoplay;
      syncProgress({ keepalive: true });
      window.clearTimeout(restartTimer.current);
      streamLostRef.current = true;
      teardownRef.current();
    };
    const onPageShow = (event: PageTransitionEvent) => {
      // The end screen needs no stream. Seeking or playing again starts one.
      if (event.persisted && streamLostRef.current && !endedRef.current) restart({ autoplay: wasPlaying });
    };
    window.addEventListener("pagehide", onPageHide);
    window.addEventListener("pageshow", onPageShow);
    return () => {
      window.removeEventListener("pagehide", onPageHide);
      window.removeEventListener("pageshow", onPageShow);
      syncProgress({ keepalive: true });
    };
  }, [restart, syncProgress]);

  const computeDuration = useCallback(() => {
    const video = videoRef.current;
    const native = video && Number.isFinite(video.duration) && video.duration > 0 ? video.duration : 0;
    // A transcode playlist grows as it is produced, so the scanned runtime is the better total.
    const total = requestRef.current.mode === "direct" ? native || item.runtime_sec : Math.max(item.runtime_sec, offsetRef.current + native);
    durationRef.current = total;
    setDuration(total);
  }, [item.runtime_sec]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    const controller = new AbortController();
    let disposed = false;
    let hls: Hls | null = null;
    let sessionId: string | null = null;
    let linkToken: string | null = null;
    let retryTimer = 0;
    let keepAliveTimer = 0;

    setStatus("loading");
    setWaiting(true);
    setErrorText(null);
    setEnded(false);
    setHlsInfo(null);
    nativePlaylistRef.current = null;
    linkedRef.current = false;
    setAirPlayLinked(false);
    seekPendingRef.current = false;
    streamLostRef.current = false;
    recovery.interrupt();

    const begin = () => {
      video.playbackRate = rateRef.current;
      if (!request.autoplay) setPlaying(false);
      else video.play().catch(() => setPlaying(false));
    };
    const fail = (message: string) => {
      if (disposed) return;
      setStatus("error");
      setErrorText(message);
    };

    let onMetadata: (() => void) | null = null;
    const loadNatively = (url: string, onReady: () => void) => {
      onMetadata = onReady;
      video.addEventListener("loadedmetadata", onReady, { once: true });
      video.src = url;
      video.load();
    };

    // An Apple TV fetches the stream by itself and has no session cookie, so WebKit gets a
    // link of its own for each stream. It has to be there from the start: the picker only opens
    // during a tap, and AirPlay can be started from Control Center as well.
    const airPlayCapable = supportsAirPlay(video);
    /** A link for receivers, or `ownUrl`, which only this browser can load, if there is none to be had. */
    const linkOr = async (ownUrl: string, body: AirplayLinkRequest) => {
      try {
        // Never aborted: the server may have made the link already, and without the token nobody
        // could take it back.
        const link = await api.airplayCreate(body);
        if (disposed) void api.airplayRemove(link.token).catch(noop);
        else {
          linkToken = link.token;
          linkedRef.current = true;
          setAirPlayLinked(true);
        }
        return link.url;
      } catch (cause) {
        if (disposed || (cause instanceof ApiError && cause.status === 401)) throw cause;
        flash("AirPlay is temporarily unavailable. Playing on this device only.");
        return ownUrl;
      }
    };
    // WebKit only lets an element play with sound if `load()` or `play()` was called on it during a
    // user gesture. By the time the link is there, the tap that opened the player may no longer
    // count as one. If this doesn't run during a gesture either, it has no effect.
    if (airPlayCapable) video.load();

    if (request.mode === "direct") {
      offsetRef.current = 0;
      const onReady = () => {
        if (request.startSec > 0) video.currentTime = request.startSec;
        begin();
      };
      const ownUrl = videoStreamUrl(item.id);
      if (airPlayCapable) {
        linkOr(ownUrl, { media_id: item.id })
          .then((url) => {
            if (!disposed) loadNatively(url, onReady);
          })
          .catch((cause: unknown) => fail(errorMessage(cause, "Couldn't start the stream.")));
      } else loadNatively(ownUrl, onReady);
    } else {
      const start = request.startSec > 1 ? Math.floor(request.startSec) : 0;
      (async () => {
        const started = await api.hlsStart(
          item.id,
          { quality: request.quality, audio_track: request.audioTrack, start_sec: start > 0 ? start : null },
          controller.signal,
        );
        sessionId = started.session_id;
        if (disposed) {
          void api.hlsStop(sessionId, true).catch(noop);
          return;
        }
        setHlsInfo(started);

        // The server always transcodes from exactly `start_sec` when one is given, so the playlist's
        // clock restarts at zero there: media time 0 is `start` on the title's timeline. Always.
        offsetRef.current = start;

        const playNatively = (url: string) => {
          nativePlaylistRef.current = url;
          // Once the viewer is done with the stream, the server may end it.
          keepAliveTimer = window.setInterval(() => {
            const over = overRef.current || video.ended || video.error !== null;
            const bufferedAhead = bufferedEnd(video) - video.currentTime;
            if (needsKeepAlive({ paused: video.paused, over, bufferedAhead })) void keepHlsAlive(url).catch(noop);
          }, HLS_KEEP_ALIVE_MS);
          loadNatively(url, begin);
        };

        // hls.js feeds the element from a `blob:` URL, which can't be handed to an Apple TV.
        if (airPlayCapable && video.canPlayType(HLS_MIME)) {
          const url = await linkOr(started.playlist_url, { session_id: started.session_id });
          if (!disposed) playNatively(url);
          return;
        }

        const { default: HlsPlayer } = await import("hls.js");
        if (disposed) return;

        if (HlsPlayer.isSupported()) {
          const player = new HlsPlayer({
            startPosition: 0,
            maxBufferLength: 30,
            maxMaxBufferLength: 120,
            backBufferLength: 90,
            liveDurationInfinity: false,
          });
          hls = player;
          let manifestParsed = false;
          let networkRetries = 0;
          let mediaRecoveries = 0;

          player.on(HlsPlayer.Events.MANIFEST_PARSED, () => {
            manifestParsed = true;
            begin();
          });
          player.on(HlsPlayer.Events.LEVEL_LOADED, () => {
            networkRetries = 0;
          });
          player.on(HlsPlayer.Events.ERROR, (_event, data) => {
            if (!data.fatal || disposed) return;
            // The transcoder may still be writing its first segments: keep knocking for a while.
            if (data.type === HlsPlayer.ErrorTypes.NETWORK_ERROR && networkRetries < 10) {
              networkRetries += 1;
              retryTimer = window.setTimeout(
                () => {
                  if (disposed) return;
                  if (manifestParsed) player.startLoad();
                  else player.loadSource(started.playlist_url);
                },
                Math.min(networkRetries, 4) * 750,
              );
              return;
            }
            if (data.type === HlsPlayer.ErrorTypes.MEDIA_ERROR && mediaRecoveries < 3) {
              mediaRecoveries += 1;
              player.recoverMediaError();
              return;
            }
            fail(`The stream stopped unexpectedly (${data.details}).`);
          });
          player.loadSource(started.playlist_url);
          player.attachMedia(video);
        } else if (video.canPlayType(HLS_MIME)) {
          playNatively(started.playlist_url);
        } else {
          fail("This browser can't play HLS streams.");
        }
      })().catch((cause: unknown) => {
        if (!isAbort(cause)) fail(errorMessage(cause, "Couldn't start the transcoder."));
      });
    }

    const teardown = () => {
      if (disposed) return;
      disposed = true;
      controller.abort();
      window.clearTimeout(retryTimer);
      window.clearInterval(keepAliveTimer);
      if (onMetadata) video.removeEventListener("loadedmetadata", onMetadata);
      hls?.destroy();
      // Every HLS session is torn down server-side: on close, unmount, seek-restart and quality change.
      // So is every link. That these requests arrive is likely but not certain when the page goes
      // away, which is why the server also ends unused sessions and links by itself.
      if (sessionId) void api.hlsStop(sessionId, true).catch(noop);
      if (linkToken) void api.airplayRemove(linkToken).catch(noop);
      video.removeAttribute("src");
      video.load();
    };
    teardownRef.current = teardown;
    return teardown;
  }, [request, item.id, flash, recovery]);

  /** Direct Play could not decode the file: carry on from the same spot over HLS. */
  const fallBackToHls = useCallback(() => {
    if (requestRef.current.mode !== "direct") return;
    setDirectFailed(true);
    flash("Direct Play isn't supported for this file — switched to HLS transcoding.");
    restart({ mode: "hls" });
  }, [flash, restart]);

  /** The viewer picked another stream, or wants to try again. */
  const changeStream = useCallback(
    (patch: Partial<Pick<StreamRequest, "mode" | "quality" | "audioTrack">>) => {
      window.clearTimeout(restartTimer.current);
      seekPendingRef.current = false;
      recovery.reset();
      setMenu(null);
      restart(patch.mode === "direct" ? { ...patch, audioTrack: null } : patch);
    },
    [recovery, restart],
  );

  // ── Transport ──────────────────────────────────────────────────────────────

  const seekTo = useCallback((target: number) => {
    const video = videoRef.current;
    if (!video) return;
    const total = durationRef.current;
    const next = clamp(target, 0, total > 0 ? Math.max(0, total - 1) : Math.max(0, target));
    positionRef.current = next;
    setPosition(next);
    setEnded(false);
    window.clearTimeout(restartTimer.current);
    seekPendingRef.current = false;

    if (streamLostRef.current) {
      queueRestart(SEEK_DEBOUNCE_MS);
      return;
    }
    if (requestRef.current.mode === "direct") {
      video.currentTime = next;
      return;
    }
    const local = next - offsetRef.current;
    const seekable = video.seekable;
    const end = seekable.length > 0 ? seekable.end(seekable.length - 1) : 0;
    // WebKit reports an endless range until it has loaded a growing playlist.
    if (local >= 0 && local <= end && Number.isFinite(end)) {
      video.currentTime = local;
      return;
    }
    // Outside what this session has transcoded so far: restart it at the target.
    queueRestart(SEEK_DEBOUNCE_MS);
  }, [queueRestart]);

  const seekBy = useCallback((delta: number) => seekTo(positionRef.current + delta), [seekTo]);

  const togglePlay = useCallback(() => {
    const video = videoRef.current;
    if (!video) return;
    // The stream may be gone by now, or have begun in the middle of the title.
    if (endedRef.current) seekTo(0);
    // A restart plays by itself.
    if (seekPendingRef.current || streamLostRef.current) return;
    if (video.paused || video.ended) video.play().catch(noop);
    else video.pause();
  }, [seekTo]);

  const applyVolume = useCallback((value: number) => {
    const video = videoRef.current;
    if (!video) return;
    video.volume = clamp(value, 0, 1);
    video.muted = false;
  }, []);

  const toggleMute = useCallback(() => {
    const video = videoRef.current;
    if (video) video.muted = !video.muted;
  }, []);

  const applyRate = useCallback((value: number) => {
    rateRef.current = value;
    setRate(value);
    if (videoRef.current) videoRef.current.playbackRate = value;
  }, []);

  const toggleFullscreen = useCallback(() => {
    const container = containerRef.current;
    const video = videoRef.current as (HTMLVideoElement & { webkitEnterFullscreen?: () => void }) | null;
    if (document.fullscreenElement) void document.exitFullscreen().catch(noop);
    else if (container?.requestFullscreen) void container.requestFullscreen().catch(noop);
    else video?.webkitEnterFullscreen?.(); // iPhone only supports fullscreen on the video element itself
  }, []);

  const togglePip = useCallback(() => {
    const video = videoRef.current;
    if (!video) return;
    if (document.pictureInPictureElement) void document.exitPictureInPicture().catch(noop);
    else void video.requestPictureInPicture().catch(noop);
  }, []);

  const close = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen().catch(noop);
    if (document.pictureInPictureElement) void document.exitPictureInPicture().catch(noop);
    closeVideo();
  }, [closeVideo]);

  const playNext = useCallback(() => {
    if (!nextEpisode) return;
    // Skipping ahead mid-episode keeps the resume point; skipping the credits counts as watched.
    const inCredits = durationRef.current > 0 && durationRef.current - positionRef.current <= NEXT_EPISODE_WINDOW_SEC;
    syncProgress({ completed: inCredits });
    playVideo(nextEpisode);
  }, [nextEpisode, playVideo, syncProgress]);

  // ── Subtitles ──────────────────────────────────────────────────────────────

  const chooseSubtitle = useCallback((stream: MediaStreamInfo | null) => {
    setSubtitleIndex(stream?.index ?? null);
    writeStored(STORE.subtitleLanguage, stream?.language ?? null);
  }, []);

  // Re-enable the language the viewer used last time, when this title has it.
  useEffect(() => {
    const preferred = readStored<string | null>(STORE.subtitleLanguage, null);
    if (!preferred) return;
    const match = subtitleStreams.find((stream) => stream.language === preferred);
    if (match) setSubtitleIndex(match.index);
  }, [subtitleStreams]);

  useEffect(() => {
    setCues(null);
    if (subtitleIndex === null) return;
    const controller = new AbortController();
    fetch(subtitleUrl(item.id, subtitleIndex), { credentials: "same-origin", signal: controller.signal })
      .then((response) => {
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        return response.text();
      })
      .then((text) => setCues(parseVtt(text)))
      .catch((cause: unknown) => {
        if (isAbort(cause)) return;
        setSubtitleIndex(null);
        flash("Those subtitles couldn't be loaded.");
      });
    return () => controller.abort();
  }, [item.id, subtitleIndex, flash]);

  // Cues are painted from the title timeline, so they stay in sync across HLS restarts.
  useEffect(() => {
    if (!cues || cues.length === 0) {
      setCueText("");
      return;
    }
    let frame = 0;
    let last = "";
    const paint = () => {
      const video = videoRef.current;
      if (video) {
        const text = activeCueText(cues, offsetRef.current + video.currentTime);
        if (text !== last) {
          last = text;
          setCueText(text);
        }
      }
      frame = requestAnimationFrame(paint);
    };
    frame = requestAnimationFrame(paint);
    return () => cancelAnimationFrame(frame);
  }, [cues]);

  // ── HUD ────────────────────────────────────────────────────────────────────

  const wakeHud = useCallback(() => {
    setHudAwake(true);
    window.clearTimeout(hudTimer.current);
    hudTimer.current = window.setTimeout(() => {
      // Controls stay visible for as long as the keyboard is on one of them.
      if (!containerRef.current?.querySelector("[data-hud] :focus-visible")) setHudAwake(false);
    }, HUD_IDLE_MS);
  }, []);

  useEffect(() => {
    wakeHud();
    containerRef.current?.focus({ preventScroll: true });
    const video = videoRef.current;
    if (video) {
      video.volume = clamp(Number(readStored<number>(STORE.volume, 1)) || 0, 0, 1);
      video.muted = readStored<boolean>(STORE.muted, false) === true;
    }
    const onFullscreen = () => setFullscreen(document.fullscreenElement !== null);
    document.addEventListener("fullscreenchange", onFullscreen);
    return () => {
      document.removeEventListener("fullscreenchange", onFullscreen);
      window.clearTimeout(hudTimer.current);
      window.clearTimeout(restartTimer.current);
      window.clearTimeout(noticeTimer.current);
    };
  }, [wakeHud]);

  const remaining = Math.max(0, duration - position);
  const offerNext = nextEpisode !== null && !nextDismissed && duration > 120 && (ended || remaining <= NEXT_EPISODE_WINDOW_SEC);
  const showHud = hudAwake || !playing || menu !== null || ended || status === "error";
  const busy = status === "loading" || (waiting && !ended && status !== "error");

  // Auto-advance once the credits have run out.
  useEffect(() => {
    if (!ended || !nextEpisode || nextDismissed) {
      setCountdown(null);
      return;
    }
    setCountdown(NEXT_EPISODE_COUNTDOWN_SEC);
    const timer = window.setInterval(() => setCountdown((value) => (value === null ? null : value - 1)), 1000);
    return () => window.clearInterval(timer);
  }, [ended, nextEpisode, nextDismissed]);

  useEffect(() => {
    if (countdown !== null && countdown <= 0) playNext();
  }, [countdown, playNext]);

  useEscape(() => {
    if (menu) setMenu(null);
    else close();
  });

  // Capture phase: the player owns the keyboard while it is open.
  useKeydown(
    (event) => {
      if (event.metaKey || event.ctrlKey || event.altKey || isTypingTarget(event.target)) return;
      const target = event.target instanceof HTMLElement ? event.target : null;
      const onButton = target?.closest("button") != null;
      const onSlider = target?.closest('[role="slider"]') != null;
      const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
      let handled = true;

      if (key === " " || key === "Enter") {
        if (onButton) return; // let the focused control activate itself
        if (key === "Enter") return;
        togglePlay();
      } else if (key === "k") togglePlay();
      else if (key === "ArrowLeft" || key === "ArrowRight" || key === "ArrowUp" || key === "ArrowDown") {
        if (onSlider) return; // the focused slider handles its own arrows
        if (key === "ArrowLeft") seekBy(-SEEK_STEP_SEC);
        else if (key === "ArrowRight") seekBy(SEEK_STEP_SEC);
        else applyVolume((videoRef.current?.volume ?? 1) + (key === "ArrowUp" ? 0.05 : -0.05));
      } else if (key === "j") seekBy(-SEEK_STEP_SEC);
      else if (key === "l") seekBy(SEEK_STEP_SEC);
      else if (key === "m") toggleMute();
      else if (key === "f") toggleFullscreen();
      else if (key === "c") {
        if (subtitleIndex !== null) chooseSubtitle(null);
        else if (subtitleStreams.length > 0) chooseSubtitle(subtitleStreams[0]);
      } else if (key === "n") playNext();
      else if (key === "<" || key === ",") applyRate(SPEEDS[Math.max(0, SPEEDS.indexOf(rate) - 1)]);
      else if (key === ">" || key === ".") applyRate(SPEEDS[Math.min(SPEEDS.length - 1, SPEEDS.indexOf(rate) + 1)]);
      else if (/^[0-9]$/.test(key)) seekTo((durationRef.current * Number(key)) / 10);
      else handled = false;

      if (handled) {
        event.preventDefault();
        event.stopPropagation();
        wakeHud();
      }
    },
    true,
    true,
  );

  // ── Media element events ───────────────────────────────────────────────────

  const onTimeUpdate = () => {
    const video = videoRef.current;
    if (!video || video.readyState === 0 || video.seeking || seekPendingRef.current) return;
    const now = offsetRef.current + video.currentTime;
    positionRef.current = now;
    setPosition(now);
    recovery.progress(video.currentTime);
    setBufferedTo(offsetRef.current + bufferedEnd(video));
  };

  const onReady = () => {
    setStatus((current) => (current === "error" ? current : "ready"));
    setWaiting(false);
  };

  const onVideoError = () => {
    const video = videoRef.current;
    if (!video?.error || !video.getAttribute("src") || seekPendingRef.current) return;
    if (requestRef.current.mode === "direct") {
      // A link that expired during a long break says nothing about the file.
      const expired = linkedRef.current && video.error.code === MediaError.MEDIA_ERR_NETWORK;
      if (!expired || !recover()) fallBackToHls();
    } else if (nativePlaylistRef.current) recoverNativeHls();
  };

  /** Carries on from the same spot with a new stream, unless that has failed too often. */
  const recover = (): boolean => {
    const delayMs = recovery.next(performance.now());
    streamLostRef.current = true;
    if (delayMs === null) return false;
    queueRestart(delayMs);
    return true;
  };

  /** What hls.js does by retrying. */
  const recoverNativeHls = () => {
    if (recover()) return;
    setStatus("error");
    setErrorText("The stream stopped unexpectedly.");
  };

  const onEnded = async () => {
    const video = videoRef.current;
    const stream = requestRef.current;
    const playlistUrl = nativePlaylistRef.current;
    setPlaying(false);
    // The viewer is on the way to another position: this is not the end of the title.
    if (seekPendingRef.current) return;
    if (video && playlistUrl) {
      const reached = video.currentTime;
      const check = await fetchHlsPlaylist(playlistUrl);
      // Meanwhile the viewer may have gone somewhere else.
      if (requestRef.current !== stream || videoRef.current !== video || !video.ended) return;
      const verdict = decideEnd({
        check,
        reached,
        offset: offsetRef.current,
        runtime: item.runtime_sec,
        restartPending: seekPendingRef.current,
      });
      if (verdict === "recover") recoverNativeHls();
      if (verdict !== "complete") return;
    }
    setEnded(true);
    syncProgress({ completed: true });
  };

  const onLoadedData = () => {
    const video = videoRef.current;
    // Audio decodes but the picture doesn't (unsupported video codec inside a familiar container).
    if (video && requestRef.current.mode === "direct" && video.videoWidth === 0 && !isAirPlaying(video)) fallBackToHls();
  };

  // ── Presentation ───────────────────────────────────────────────────────────

  const isEpisode = item.kind === "episode";
  const heading = isEpisode && item.show_title ? item.show_title : item.title;
  const subheading = isEpisode ? [episodeCode(item), item.title].filter(Boolean).join(" · ") : item.year ? String(item.year) : null;

  const accel = hlsInfo?.hw_accel && hlsInfo.hw_accel !== "none" ? ` · ${hlsInfo.hw_accel}` : "";
  const streamBadge =
    request.mode === "direct"
      ? "Direct Play"
      : !hlsInfo
        ? "Starting stream"
        : hlsInfo.mode === "remux"
          ? `HLS Remux${accel}`
          : `HLS Transcode${request.quality === "original" ? "" : ` ${request.quality}`}${accel}`;

  const sourceFormat = [containerLabel(item.container), codecLabel(item.video_codec)].filter(Boolean).join(" · ");
  const selectedAudio = request.audioTrack ?? audioStreams[0]?.index ?? null;
  const VolumeIcon = muted || volume === 0 ? VolumeX : volume < 0.5 ? Volume1 : Volume2;
  const canDirect = !transcodeOnly && !directFailed;

  return (
    <div
      ref={containerRef}
      tabIndex={-1}
      role="dialog"
      aria-modal="true"
      aria-label={`Now playing: ${heading}`}
      className={cx("cinema animate-fade-in fixed inset-0 z-[100] overflow-hidden bg-theater text-white outline-none select-none", !showHud && "cursor-none")}
      onPointerMove={wakeHud}
      onPointerDown={wakeHud}
      onFocus={wakeHud}
      onBlur={wakeHud}
    >
      <video
        ref={videoRef}
        className="absolute inset-0 size-full object-contain"
        playsInline
        x-webkit-airplay="allow"
        onClick={(event) => {
          // Touch taps only wake the HUD (handled by the container); mouse clicks toggle playback.
          if ((event.nativeEvent as PointerEvent).pointerType !== "touch") togglePlay();
        }}
        onDoubleClick={toggleFullscreen}
        onLoadedMetadata={computeDuration}
        onLoadedData={onLoadedData}
        onDurationChange={computeDuration}
        onTimeUpdate={onTimeUpdate}
        onCanPlay={onReady}
        onPlaying={() => {
          startedRef.current = true;
          setPlaying(true);
          setEnded(false);
          onReady();
        }}
        onPlay={() => setPlaying(true)}
        onPause={() => {
          setPlaying(false);
          syncProgress();
        }}
        onWaiting={() => setWaiting(true)}
        onSeeking={() => recovery.interrupt()}
        onSeeked={() => setWaiting(false)}
        onEnded={() => void onEnded()}
        onVolumeChange={() => {
          const video = videoRef.current;
          if (!video) return;
          setVolume(video.volume);
          setMuted(video.muted);
          writeStored(STORE.volume, video.volume);
          writeStored(STORE.muted, video.muted);
        }}
        onRateChange={() => {
          // Reloading a stream resets the element's rate; put the viewer's choice back.
          const video = videoRef.current;
          if (video && video.playbackRate !== rateRef.current) video.playbackRate = rateRef.current;
        }}
        onError={onVideoError}
      />

      {/* Subtitles */}
      {cueText && (
        <div className={cx("pointer-events-none absolute inset-x-0 flex justify-center px-6 text-center transition-[bottom] duration-300", showHud ? "bottom-36" : "bottom-[7%]")}>
          <p className="max-w-4xl rounded-md bg-black/70 px-3 py-1 text-[clamp(1.05rem,2.5vw,2.1rem)] leading-snug font-medium whitespace-pre-line text-white [text-shadow:0_2px_6px_rgb(0_0_0/0.9)]">
            {cueText}
          </p>
        </div>
      )}

      {/* Buffering / preparing */}
      {busy && (
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-4">
          <Spinner className="size-14 text-violet" />
          {status === "loading" && request.mode === "hls" && (
            <div className="text-center">
              <div className="text-sm font-semibold text-ink">Preparing your stream…</div>
              <div className="mt-1 font-mono text-xs text-muted">{sourceFormat ? `${sourceFormat} → HLS` : "Transcoding to HLS"}</div>
            </div>
          )}
        </div>
      )}

      {/* Paused glyph */}
      {!playing && !busy && !ended && status === "ready" && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <span className="animate-pop flex size-20 items-center justify-center rounded-full bg-black/50 backdrop-blur-sm">
            <Play className="ml-1 size-9 fill-current" aria-hidden />
          </span>
        </div>
      )}

      {/* Fatal error */}
      {status === "error" && (
        <div className="absolute inset-0 flex items-center justify-center bg-black/80 p-6">
          <div className="max-w-md text-center">
            <TriangleAlert className="mx-auto size-10 text-violet" aria-hidden />
            <h2 className="mt-4 font-display text-2xl font-bold">Playback failed</h2>
            <p className="mt-2 text-sm leading-relaxed text-ink">{errorText ?? "The stream could not be played."}</p>
            <div className="mt-6 flex justify-center gap-3">
              <button
                type="button"
                className="btn btn-primary cursor-pointer"
                onClick={() => changeStream({ mode: canDirect ? request.mode : "hls" })}
              >
                Try again
              </button>
              <button type="button" className="btn btn-outline cursor-pointer" onClick={close}>
                Close
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Top bar */}
      <div
        data-hud
        className={cx(
          "absolute inset-x-0 top-0 flex items-start gap-3 bg-gradient-to-b from-black/90 via-black/75 to-transparent px-3 pt-3 pb-20 transition-opacity duration-300 md:px-6 md:pt-5",
          showHud ? "opacity-100" : "pointer-events-none opacity-0",
        )}
      >
        <button type="button" className="icon-btn size-11 cursor-pointer text-white" onClick={close} aria-label="Back to browsing" title="Back (Esc)">
          <ArrowLeft className="size-6" aria-hidden />
        </button>
        <div className="min-w-0 flex-1 pt-1">
          <div className="truncate font-display text-lg font-bold md:text-xl">{heading}</div>
          {subheading && <div className="truncate text-sm text-ink">{subheading}</div>}
        </div>
        <span
          className={cx(
            "mt-2 hidden shrink-0 rounded-md border px-2 py-1 font-mono text-[11px] font-semibold tracking-wider uppercase sm:block",
            request.mode === "direct" ? "border-green/40 bg-mint text-green" : "border-violet/40 bg-lilac text-violet",
          )}
        >
          {streamBadge}
        </span>
      </div>

      {(notice || airPlay.active) && (
        <div className="animate-rise pointer-events-none absolute inset-x-0 top-20 flex justify-center px-4">
          <div role="status" className="glass flex items-center gap-2 rounded-full border border-white/10 px-4 py-2 text-sm font-medium text-ink">
            {notice ?? (
              <>
                <Airplay className="size-4 shrink-0 text-violet" aria-hidden />
                {subtitleIndex === null ? "Playing over AirPlay" : "Playing over AirPlay · Subtitles stay on this screen"}
              </>
            )}
          </div>
        </div>
      )}

      {/* Next episode */}
      {offerNext && nextEpisode && (
        <div className="animate-rise absolute right-4 bottom-32 z-10 w-80 max-w-[calc(100vw-2rem)] overflow-hidden rounded-xl border border-white/15 bg-card/95 shadow-panel backdrop-blur md:right-8">
          <div className="flex gap-3 p-3">
            <MediaArt
              src={nextEpisode.thumb_url ?? nextEpisode.backdrop_url}
              title={nextEpisode.title}
              subtitle={episodeCode(nextEpisode)}
              variant="thumb"
              className="aspect-video w-28 shrink-0 rounded-md"
            />
            <div className="min-w-0 flex-1">
              <div className="text-[11px] font-bold tracking-widest text-violet uppercase">Next episode</div>
              <div className="mt-0.5 line-clamp-2 text-sm font-semibold">{[episodeCode(nextEpisode), nextEpisode.title].filter(Boolean).join(" · ")}</div>
            </div>
            <button type="button" className="icon-btn -mt-1 -mr-1 size-7 cursor-pointer" onClick={() => setNextDismissed(true)} aria-label="Dismiss next episode">
              <X className="size-4" aria-hidden />
            </button>
          </div>
          <button type="button" className="btn btn-primary w-full cursor-pointer rounded-none" onClick={playNext}>
            <Play className="size-4 fill-current" aria-hidden />
            {countdown !== null && countdown > 0 ? `Playing in ${countdown}` : "Play now"}
          </button>
        </div>
      )}

      {/* Bottom controls */}
      <div
        data-hud
        className={cx(
          "absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/75 to-transparent px-3 pt-24 pb-3 transition-opacity duration-300 md:px-6 md:pb-5",
          showHud ? "opacity-100" : "pointer-events-none opacity-0",
        )}
      >
        <div className="flex items-center gap-3">
          <span className="w-14 text-right font-mono text-xs text-ink tabular-nums">{formatClock(position)}</span>
          <Scrubber
            value={position}
            max={duration}
            buffered={bufferedTo}
            onSeek={seekTo}
            tooltip={formatClock}
            label="Seek"
            keyStep={SEEK_STEP_SEC}
            className="h-5 flex-1"
          />
          <span className="w-14 font-mono text-xs text-ink tabular-nums">-{formatClock(remaining)}</span>
        </div>

        {/* Panels are as wide as this row on phones. Next to their button they would be cut off. */}
        <div className="relative mt-1 flex items-center sm:gap-1 md:gap-2">
          <HudButton label={playing ? "Pause (Space)" : "Play (Space)"} onClick={togglePlay}>
            {playing ? <Pause className="size-7 fill-current" aria-hidden /> : <Play className="size-7 fill-current" aria-hidden />}
          </HudButton>
          <HudButton label="Back 10 seconds (←)" onClick={() => seekBy(-SEEK_STEP_SEC)}>
            <RotateCcw className="size-6" aria-hidden />
          </HudButton>
          <HudButton label="Forward 10 seconds (→)" onClick={() => seekBy(SEEK_STEP_SEC)}>
            <RotateCw className="size-6" aria-hidden />
          </HudButton>

          {/* The smallest phones have no room for it, and all of them have buttons for the volume. */}
          <div className="group/vol flex items-center max-[360px]:hidden">
            <HudButton label={muted ? "Unmute (M)" : "Mute (M)"} onClick={toggleMute}>
              <VolumeIcon className="size-6" aria-hidden />
            </HudButton>
            <div className="hidden w-0 overflow-hidden opacity-0 transition-all sm:pointer-fine:block duration-200 group-focus-within/vol:w-24 group-focus-within/vol:opacity-100 group-hover/vol:w-24 group-hover/vol:opacity-100">
              <Scrubber value={muted ? 0 : volume} max={1} onSeek={applyVolume} live label="Volume" fillClassName="bg-white" keyStep={0.05} className="mx-2 w-20" />
            </div>
          </div>

          <div className="min-w-0 flex-1 text-center sm:px-2">
            <span className="hidden truncate text-sm text-ink lg:block">
              {heading}
              {subheading && <span className="text-muted"> · {subheading}</span>}
            </span>
          </div>

          {nextEpisode && (
            <HudButton label="Next episode (N)" onClick={playNext}>
              <SkipForward className="size-6 fill-current" aria-hidden />
            </HudButton>
          )}

          <div className="lg:relative">
            <HudButton label="Audio & subtitles (C)" onClick={() => setMenu(menu === "tracks" ? null : "tracks")} active={menu === "tracks" || subtitleIndex !== null}>
              <Captions className="size-6" aria-hidden />
            </HudButton>
            {menu === "tracks" && (
              <HudPanel className="sm:w-[34rem]">
                <div className="grid gap-x-2 sm:grid-cols-2">
                  <div>
                    <PanelLabel>Audio</PanelLabel>
                    {audioStreams.length === 0 && <PanelNote>{detail.loading ? "Loading…" : "Default track"}</PanelNote>}
                    {audioStreams.map((stream, i) => (
                      <PanelOption
                        key={stream.index}
                        selected={stream.index === selectedAudio}
                        onSelect={() => {
                          if (stream.index === selectedAudio) setMenu(null);
                          // Browsers can't switch embedded audio tracks, so the server muxes the chosen one.
                          else changeStream({ mode: "hls", audioTrack: stream.index });
                        }}
                      >
                        {trackLabel(stream, i + 1)}
                      </PanelOption>
                    ))}
                  </div>
                  <div>
                    <PanelLabel>Subtitles</PanelLabel>
                    <PanelOption selected={subtitleIndex === null} onSelect={() => chooseSubtitle(null)}>
                      Off
                    </PanelOption>
                    {subtitleStreams.map((stream, i) => (
                      <PanelOption key={stream.index} selected={stream.index === subtitleIndex} onSelect={() => chooseSubtitle(stream)}>
                        {trackLabel(stream, i + 1)}
                      </PanelOption>
                    ))}
                    {subtitleStreams.length === 0 && !detail.loading && <PanelNote>No text subtitles found for this title.</PanelNote>}
                  </div>
                </div>
              </HudPanel>
            )}
          </div>

          <div className="lg:relative">
            <HudButton label="Quality & speed" onClick={() => setMenu(menu === "settings" ? null : "settings")} active={menu === "settings"}>
              <Settings className="size-6" aria-hidden />
            </HudButton>
            {menu === "settings" && (
              <HudPanel className="sm:w-[30rem]">
                <div className="grid gap-x-2 sm:grid-cols-2">
                  <div>
                    <PanelLabel>Quality</PanelLabel>
                    {canDirect && (
                      <PanelOption selected={request.mode === "direct"} onSelect={() => (request.mode === "direct" ? setMenu(null) : changeStream({ mode: "direct" }))} hint="Original file, untouched">
                        Direct Play
                      </PanelOption>
                    )}
                    {hlsQualitiesFor(item).map((quality) => {
                      const selected = request.mode === "hls" && request.quality === quality;
                      return (
                        <PanelOption
                          key={quality}
                          selected={selected}
                          onSelect={() => (selected ? setMenu(null) : changeStream({ mode: "hls", quality }))}
                          hint={quality === "original" ? "HLS at source resolution" : "Transcoded for slower connections"}
                        >
                          {quality === "original" ? "Original (HLS)" : quality}
                        </PanelOption>
                      );
                    })}
                  </div>
                  <div>
                    <PanelLabel>Speed</PanelLabel>
                    {SPEEDS.map((speed) => (
                      <PanelOption key={speed} selected={speed === rate} onSelect={() => applyRate(speed)}>
                        {speed === 1 ? "Normal" : `${speed}×`}
                      </PanelOption>
                    ))}
                  </div>
                </div>
              </HudPanel>
            )}
          </div>

          {document.pictureInPictureEnabled && (
            <HudButton label="Picture in picture" onClick={togglePip} className="max-sm:hidden">
              <PictureInPicture2 className="size-6" aria-hidden />
            </HudButton>
          )}
          {((airPlay.available && airPlayLinked) || airPlay.active) && (
            <HudButton label="AirPlay to another device" onClick={airPlay.showPicker} active={airPlay.active} pressed={airPlay.active}>
              <Airplay className="size-6" aria-hidden />
            </HudButton>
          )}
          <HudButton label={fullscreen ? "Exit full screen (F)" : "Full screen (F)"} onClick={toggleFullscreen}>
            {fullscreen ? <Minimize className="size-6" aria-hidden /> : <Maximize className="size-6" aria-hidden />}
          </HudButton>
        </div>
      </div>

      {/* Click-away layer for open menus */}
      {menu && <button type="button" className="absolute inset-0 z-0 cursor-default" aria-label="Close menu" tabIndex={-1} onClick={() => setMenu(null)} />}
    </div>
  );
}

// ── HUD pieces ───────────────────────────────────────────────────────────────

function HudButton({
  label,
  onClick,
  children,
  active,
  pressed,
  className,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
  active?: boolean;
  /** For buttons that are either on or off. */
  pressed?: boolean;
  className?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      aria-pressed={pressed}
      title={label}
      className={cx(
        // Narrower on phones, where eight of them share a row of 296 pixels, or nine from 360 on.
        "relative z-10 inline-flex h-11 w-9 shrink-0 cursor-pointer items-center justify-center rounded-full transition duration-150 sm:w-11 hover:scale-110 hover:bg-white/10 active:scale-95",
        active ? "text-violet" : "text-white",
        className,
      )}
    >
      {children}
    </button>
  );
}

function HudPanel({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div className={cx("glass animate-pop absolute right-0 bottom-full z-20 mb-3 max-h-[60vh] w-full overflow-y-auto rounded-xl border border-white/10 p-2 shadow-panel", className)}>
      {children}
    </div>
  );
}

function PanelLabel({ children }: { children: ReactNode }) {
  return <div className="px-3 pt-2 pb-1.5 text-[11px] font-bold tracking-widest text-muted uppercase">{children}</div>;
}

function PanelNote({ children }: { children: ReactNode }) {
  return <div className="px-3 py-2 text-sm text-muted">{children}</div>;
}

function PanelOption({ selected, onSelect, children, hint }: { selected: boolean; onSelect: () => void; children: ReactNode; hint?: string }) {
  return (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={selected}
      onClick={onSelect}
      className={cx("flex w-full cursor-pointer items-center gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors hover:bg-white/10", selected ? "font-semibold text-white" : "text-ink")}
    >
      <Check className={cx("size-4 shrink-0 text-violet", !selected && "invisible")} aria-hidden />
      <span className="min-w-0 flex-1">
        <span className="block truncate">{children}</span>
        {hint && <span className="block truncate text-xs font-normal text-muted">{hint}</span>}
      </span>
    </button>
  );
}
