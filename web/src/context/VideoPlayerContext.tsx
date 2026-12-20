import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import type { MediaItem } from "../api/types";
import { canResume } from "../lib/format";
import { useAudioEngine } from "./AudioPlayerContext";

export interface VideoSession {
  item: MediaItem;
  /** Where playback should begin, in seconds of the title's own timeline. */
  startSec: number;
  /** Changes on every open so the player remounts cleanly, even for the same title. */
  nonce: number;
}

export interface PlayVideoOptions {
  /** Ignore the saved resume point and start from the beginning. */
  restart?: boolean;
  startSec?: number;
}

interface VideoPlayerContextValue {
  session: VideoSession | null;
  /** Opens the full-screen Cinema Player. Music is paused for as long as it is open. */
  playVideo: (item: MediaItem, options?: PlayVideoOptions) => void;
  closeVideo: () => void;
  /** Bumped whenever the player closes, so pages can refresh watch progress. */
  watchRevision: number;
}

const VideoPlayerContext = createContext<VideoPlayerContextValue | null>(null);

export function VideoPlayerProvider({ children }: { children: ReactNode }) {
  const audio = useAudioEngine();
  const [session, setSession] = useState<VideoSession | null>(null);
  const [watchRevision, setWatchRevision] = useState(0);
  const nonce = useRef(0);

  const playVideo = useCallback(
    (item: MediaItem, options: PlayVideoOptions = {}) => {
      // Two soundtracks at once is never what anyone wants.
      audio.pause();
      audio.setQueueOpen(false);
      const startSec = options.startSec ?? (options.restart || !canResume(item) ? 0 : item.progress_sec);
      setSession({ item, startSec: Math.max(0, startSec), nonce: ++nonce.current });
    },
    [audio],
  );

  const closeVideo = useCallback(() => {
    setSession(null);
    setWatchRevision((revision) => revision + 1);
  }, []);

  const value = useMemo(
    () => ({ session, playVideo, closeVideo, watchRevision }),
    [session, playVideo, closeVideo, watchRevision],
  );

  return <VideoPlayerContext value={value}>{children}</VideoPlayerContext>;
}

export function useVideoPlayer(): VideoPlayerContextValue {
  const value = useContext(VideoPlayerContext);
  if (!value) throw new Error("useVideoPlayer must be used inside <VideoPlayerProvider>");
  return value;
}
