import { useEffect, useSyncExternalStore } from "react";
import { api } from "../api/client";
import type { Playlist } from "../api/types";

/** Shared playlist list: the "Add to playlist" menu and the Playlists tab read the same cache. */

let cache: Playlist[] | null = null;
let inflight: Promise<void> | null = null;
/** Bumped when the signed-in user changes; a response requested under an older value is dropped. */
let authGen = 0;
const listeners = new Set<() => void>();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function emit(): void {
  for (const listener of listeners) listener();
}

export function refreshPlaylists(): Promise<void> {
  if (inflight) return inflight;
  const gen = authGen;
  const request: Promise<void> = api
    .playlists()
    .then((playlists) => {
      if (gen !== authGen) return;
      cache = playlists;
      emit();
    })
    .finally(() => {
      if (inflight === request) inflight = null;
    });
  inflight = request;
  return request;
}

/** `null` until the first load resolves. */
export function usePlaylists(): Playlist[] | null {
  const playlists = useSyncExternalStore(subscribe, () => cache);
  useEffect(() => {
    if (cache === null) void refreshPlaylists().catch(() => undefined);
  }, []);
  return playlists;
}

/** Forgets the list. Called on logout, login and session expiry: playlists are per user. */
export function resetPlaylists(): void {
  authGen += 1;
  inflight = null;
  if (cache === null) return;
  cache = null;
  emit();
}
