import { useSyncExternalStore, type AnchorHTMLAttributes, type MouseEvent } from "react";

/**
 * Tiny hash router. Hash routing keeps deep links working no matter how the
 * Bopfin binary (or a reverse proxy sub-path) serves the SPA shell.
 */

export interface Route {
  /** Normalised path, always starting with `/`. */
  path: string;
  segments: string[];
  query: URLSearchParams;
}

function parse(hash: string): Route {
  const raw = hash.replace(/^#/, "") || "/";
  const [pathPart = "/", queryPart = ""] = raw.split("?");
  const path = `/${pathPart.replace(/^\/+|\/+$/g, "")}`;
  return {
    path,
    segments: path.split("/").filter(Boolean).map(decodeURIComponent),
    query: new URLSearchParams(queryPart),
  };
}

let currentHash = window.location.hash;
let current = parse(currentHash);
const scrollMemory = new Map<string, number>();
const listeners = new Set<() => void>();

/** Re-reads the location. `pushed` is true for in-app navigations (scroll to top unless `keepScroll`). */
function sync(pushed: boolean, keepScroll = false): void {
  if (window.location.hash === currentHash) return;
  currentHash = window.location.hash;
  const previousPath = current.path;
  current = parse(currentHash);
  for (const listener of listeners) listener();
  if (previousPath === current.path || keepScroll) return;
  if (pushed) {
    window.scrollTo(0, 0);
  } else {
    // Back/forward: restore where the user was once the page has painted.
    const target = scrollMemory.get(current.path) ?? 0;
    requestAnimationFrame(() => requestAnimationFrame(() => window.scrollTo(0, target)));
  }
}

window.addEventListener("popstate", () => sync(false));
window.addEventListener("hashchange", () => sync(false));

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useRoute(): Route {
  return useSyncExternalStore(subscribe, () => current);
}

export function getRoute(): Route {
  return current;
}

export function href(path: string): string {
  return `#${path.startsWith("/") ? path : `/${path}`}`;
}

export interface NavigateOptions {
  replace?: boolean;
  state?: unknown;
  /** Leave the scroll position alone (tab switches inside one page). */
  keepScroll?: boolean;
}

export function navigate(path: string, options: NavigateOptions = {}): void {
  const target = href(path);
  if (window.location.hash === target) return;
  scrollMemory.set(current.path, window.scrollY);
  const state = options.state ?? null;
  if (options.replace) {
    window.history.replaceState(state, "", target);
  } else {
    window.history.pushState(state, "", target);
  }
  sync(true, options.keepScroll);
}

interface LinkProps extends Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "href"> {
  to: string;
  keepScroll?: boolean;
}

export function Link({ to, onClick, keepScroll, ...rest }: LinkProps) {
  const handleClick = (event: MouseEvent<HTMLAnchorElement>) => {
    onClick?.(event);
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    navigate(to, { keepScroll });
  };
  return <a href={href(to)} onClick={handleClick} {...rest} />;
}

export const routes = {
  home: "/",
  movies: "/movies",
  shows: "/shows",
  music: "/music",
  songs: "/music/songs",
  albums: "/music/albums",
  album: (id: string) => `/music/albums/${encodeURIComponent(id)}`,
  artists: "/music/artists",
  artist: (id: string) => `/music/artists/${encodeURIComponent(id)}`,
  playlists: "/music/playlists",
  playlist: (id: string) => `/music/playlists/${encodeURIComponent(id)}`,
  settings: "/settings",
};

// ── Detail modal (deep-linkable through `?movie=` / `?show=` on any page) ───────

export type DetailKind = "movie" | "show";
const DETAIL_KINDS: DetailKind[] = ["movie", "show"];

interface DetailHistoryState {
  sableDetail: true;
}

function isDetailState(state: unknown): state is DetailHistoryState {
  return typeof state === "object" && state !== null && "sableDetail" in state;
}

export function detailTarget(route: Route): { kind: DetailKind; id: string } | null {
  for (const kind of DETAIL_KINDS) {
    const id = route.query.get(kind);
    if (id) return { kind, id };
  }
  return null;
}

function pathWithDetail(target: { kind: DetailKind; id: string } | null): string {
  const query = new URLSearchParams(current.query);
  for (const kind of DETAIL_KINDS) query.delete(kind);
  if (target) query.set(target.kind, target.id);
  const text = query.toString();
  return text ? `${current.path}?${text}` : current.path;
}

/** Opens the detail modal over the current page. Hopping between titles reuses one history entry. */
export function openDetail(kind: DetailKind, id: string): void {
  const alreadyOpen = detailTarget(current) !== null;
  const state: unknown = alreadyOpen ? window.history.state : ({ sableDetail: true } satisfies DetailHistoryState);
  navigate(pathWithDetail({ kind, id }), { replace: alreadyOpen, state });
}

export function closeDetail(): void {
  if (!detailTarget(current)) return;
  if (isDetailState(window.history.state)) {
    window.history.back();
  } else {
    // Deep-linked straight into a detail: there is no in-app entry to go back to.
    navigate(pathWithDetail(null), { replace: true });
  }
}
