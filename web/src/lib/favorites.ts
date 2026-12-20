import { useCallback, useSyncExternalStore } from "react";
import { api } from "../api/client";

/**
 * Favorites are toggled from many surfaces at once (rows, cards, the player bar,
 * the detail modal). This store keeps every copy of a track/title in agreement
 * without each list having to patch its own data.
 */

export type FavoriteKind = "track" | "media";

const overrides = new Map<string, boolean>();
const listeners = new Set<() => void>();
/** Bumped when the signed-in user changes; a toggle still in flight from before must not write back. */
let authGen = 0;

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function emit(): void {
  for (const listener of listeners) listener();
}

function setOverride(key: string, value: boolean): void {
  overrides.set(key, value);
  emit();
}

/** Forgets every optimistic flag. Called on logout, login and session expiry: favorites are per user. */
export function resetFavoritesCache(): void {
  authGen += 1;
  if (overrides.size === 0) return;
  overrides.clear();
  emit();
}

/** Returns the live favorite flag and a toggle that resolves to `false` when the server rejected it. */
export function useFavorite(kind: FavoriteKind, id: string, initial: boolean): [boolean, () => Promise<boolean>] {
  const key = `${kind}:${id}`;
  const override = useSyncExternalStore(subscribe, () => overrides.get(key));
  const favorite = override ?? initial;

  const toggle = useCallback(async () => {
    const next = !(overrides.get(key) ?? initial);
    const gen = authGen;
    setOverride(key, next);
    try {
      await (kind === "track" ? api.setTrackFavorite(id, next) : api.setMediaFavorite(id, next));
      return true;
    } catch {
      if (gen === authGen) setOverride(key, !next);
      return false;
    }
  }, [key, kind, id, initial]);

  return [favorite, toggle];
}
