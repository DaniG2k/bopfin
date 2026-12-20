import { createContext, useContext, useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { AudioEngine, type AudioProgress, type PlayerState, type QueueEntry } from "../lib/audioEngine";
import { isTypingTarget, useKeydown } from "../lib/hooks";
import { useToast } from "./ToastContext";

const AudioEngineContext = createContext<AudioEngine | null>(null);

/**
 * Mounted once at the app root, above the router, so the `<audio>` element and
 * its queue survive every navigation.
 */
export function AudioPlayerProvider({ children }: { children: ReactNode }) {
  const notify = useToast();
  const [engine] = useState(() => new AudioEngine());

  useEffect(() => {
    engine.notify = notify;
  }, [engine, notify]);

  useEffect(() => {
    engine.mount();
    return () => engine.unmount();
  }, [engine]);

  // Space toggles music when focus isn't on a control (and no overlay has claimed the key).
  useKeydown((event) => {
    if (event.code !== "Space" || event.defaultPrevented || event.repeat) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.target !== document.body || isTypingTarget(event.target)) return;
    if (!engine.current) return;
    event.preventDefault();
    engine.toggle();
  });

  return <AudioEngineContext value={engine}>{children}</AudioEngineContext>;
}

/** The engine itself: stable actions, no re-renders. */
export function useAudioEngine(): AudioEngine {
  const engine = useContext(AudioEngineContext);
  if (!engine) throw new Error("useAudioEngine must be used inside <AudioPlayerProvider>");
  return engine;
}

/** Subscribes to a slice of player state; `select` must return a referentially stable value. */
export function useAudioSelector<T>(select: (state: PlayerState) => T): T {
  const engine = useAudioEngine();
  return useSyncExternalStore(engine.subscribe, () => select(engine.getState()));
}

export interface AudioPlayerSnapshot extends PlayerState {
  current: QueueEntry | null;
}

/** Full player state. Does not include the playhead: see `useAudioProgress`. */
export function useAudioPlayer(): AudioPlayerSnapshot {
  const engine = useAudioEngine();
  const state = useSyncExternalStore(engine.subscribe, engine.getState);
  return { ...state, current: state.queue[state.index] ?? null };
}

/** Playhead / buffer position. Updates several times a second: keep consumers small. */
export function useAudioProgress(): AudioProgress {
  const engine = useAudioEngine();
  return useSyncExternalStore(engine.subscribeProgress, engine.getProgress);
}

/** Id of the track that is loaded right now, and whether it is audibly playing. */
export function useNowPlaying(): { trackId: string | null; playing: boolean } {
  const trackId = useAudioSelector((state) => state.queue[state.index]?.track.id ?? null);
  const playing = useAudioSelector((state) => state.playing);
  return { trackId, playing };
}
