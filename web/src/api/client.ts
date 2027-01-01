import type {
  AirplayLink,
  AirplayLinkRequest,
  Album,
  AlbumSort,
  Artist,
  AuthResponse,
  BackdropUpload,
  CinemaHome,
  CreateUserRequest,
  FsBrowseResponse,
  HlsSession,
  HlsStartRequest,
  Library,
  LibraryInput,
  MediaDetail,
  MediaItem,
  MovieSort,
  MusicStats,
  Paged,
  Playlist,
  PlaylistInput,
  ProgressUpdate,
  ReshuffleRequest,
  ScanOptions,
  ScanStatus,
  SearchResults,
  Settings,
  SettingsPatch,
  SetupRequest,
  ShowDetail,
  ShowSort,
  ShowSummary,
  ShuffleRequest,
  ShuffleResponse,
  SupporterInfo,
  SystemStatus,
  Track,
  TrackQuery,
  User,
} from "./types";
import { parseHlsPlaylist, type PlaylistCheck } from "../lib/nativeHls";

export const API_BASE = "/api/v1";

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

type QueryValue = string | number | boolean | null | undefined;
type Query = Record<string, QueryValue>;

interface RequestOptions {
  query?: Query;
  body?: unknown;
  signal?: AbortSignal;
  /** Lets the request outlive the page (progress sync / HLS cleanup on unload). */
  keepalive?: boolean;
  /** Skip the global "session expired" handler (used while probing auth). */
  quiet?: boolean;
}

const unauthorizedListeners = new Set<() => void>();

/** Subscribe to 401s from authenticated endpoints (session expired / revoked). */
export function onUnauthorized(listener: () => void): () => void {
  unauthorizedListeners.add(listener);
  return () => unauthorizedListeners.delete(listener);
}

function buildQuery(query?: Query): string {
  if (!query) return "";
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value === null || value === undefined || value === "" || value === false) continue;
    params.set(key, String(value));
  }
  const text = params.toString();
  return text ? `?${text}` : "";
}

function networkError(): ApiError {
  return new ApiError(0, "network_error", "Can't reach the Bopfin server.");
}

/** Builds the error for a failed response and tells the session listeners about 401s. */
function responseError(status: number, statusText: string, data: unknown, quiet = false): ApiError {
  let code = `http_${status}`;
  let message = statusText || `Request failed (${status})`;
  if (typeof data === "object" && data !== null && "error" in data) {
    const err = (data as { error?: { code?: unknown; message?: unknown } }).error;
    if (typeof err?.code === "string") code = err.code;
    if (typeof err?.message === "string") message = err.message;
  }
  if (status === 401 && !quiet) {
    for (const listener of unauthorizedListeners) listener();
  }
  return new ApiError(status, code, message);
}

async function request<T>(method: string, path: string, options: RequestOptions = {}): Promise<T> {
  const hasBody = options.body !== undefined;
  let response: Response;
  try {
    response = await fetch(`${API_BASE}${path}${buildQuery(options.query)}`, {
      method,
      credentials: "same-origin",
      headers: hasBody
        ? { "Content-Type": "application/json", Accept: "application/json" }
        : { Accept: "application/json" },
      body: hasBody ? JSON.stringify(options.body) : undefined,
      signal: options.signal,
      keepalive: options.keepalive,
    });
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === "AbortError") throw cause;
    throw networkError();
  }

  if (!response.ok) {
    // A non-JSON error body keeps the HTTP status text.
    const data: unknown = await response.json().catch(() => null);
    throw responseError(response.status, response.statusText, data, options.quiet);
  }

  if (response.status === 204) return undefined as T;
  const text = await response.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

/** Sends a file as the raw request body. `fetch` can't report upload progress, so this one goes through XHR. */
function sendFile<T>(method: string, path: string, file: File, onProgress?: (fraction: number) => void): Promise<T> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open(method, `${API_BASE}${path}`);
    xhr.withCredentials = true;
    xhr.responseType = "json";
    xhr.setRequestHeader("Content-Type", file.type || "application/octet-stream");
    xhr.setRequestHeader("Accept", "application/json");
    xhr.upload.onprogress = (event) => {
      if (event.lengthComputable && event.total > 0) onProgress?.(event.loaded / event.total);
    };
    xhr.onerror = () => reject(networkError());
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300) resolve(xhr.response as T);
      else reject(responseError(xhr.status, xhr.statusText, xhr.response));
    };
    xhr.send(file);
  });
}

const get = <T>(path: string, options?: RequestOptions) => request<T>("GET", path, options);
const post = <T>(path: string, body?: unknown, options?: RequestOptions) =>
  request<T>("POST", path, { ...options, body: body ?? {} });
const del = <T = void>(path: string, options?: RequestOptions) => request<T>("DELETE", path, options);

const id = encodeURIComponent;

export interface MovieQuery {
  q?: string;
  genre?: string;
  year?: number | null;
  sort?: MovieSort;
  limit?: number;
  offset?: number;
}

export interface ShowQuery {
  q?: string;
  genre?: string;
  sort?: ShowSort;
  limit?: number;
  offset?: number;
}

export interface AlbumQuery {
  q?: string;
  artist_id?: string;
  genre?: string;
  sort?: AlbumSort;
  limit?: number;
  offset?: number;
}

/** Loads the playlist of an HLS session, from its own URL or through an AirPlay link. */
export async function fetchHlsPlaylist(url: string): Promise<PlaylistCheck> {
  let response: Response;
  try {
    response = await fetch(url, { credentials: "same-origin", cache: "no-store" });
  } catch {
    return { status: "unavailable" };
  }
  if (!response.ok) {
    const data: unknown = await response.json().catch(() => null);
    const code =
      typeof data === "object" && data !== null && "error" in data
        ? (data as { error?: { code?: unknown } }).error?.code
        : undefined;
    if (response.status === 502 || code === "transcode_failed") {
      return { status: "transcode_failed" };
    }
    return { status: "unavailable" };
  }
  const confirmedComplete = response.headers.get("x-bopfin-hls-complete") === "true";
  return { status: "ok", playlist: parseHlsPlaylist(await response.text()), confirmedComplete };
}

/** Keeps the server from ending an HLS session as unused, without downloading its playlist. */
export async function keepHlsAlive(playlistUrl: string): Promise<void> {
  await fetch(playlistUrl, { method: "HEAD", credentials: "same-origin", cache: "no-store" });
}

export const api = {
  // System & auth
  status: (signal?: AbortSignal) => get<SystemStatus>("/system/status", { signal, quiet: true }),
  setup: (body: SetupRequest) => post<AuthResponse>("/setup", body, { quiet: true }),
  login: (username: string, password: string) =>
    post<AuthResponse>("/auth/login", { username, password }, { quiet: true }),
  logout: () => post<void>("/auth/logout", undefined, { quiet: true }),
  me: () => get<{ user: User }>("/auth/me", { quiet: true }),

  // The contract lists the user routes without shapes; we accept `{ users }` or a bare array.
  users: async (): Promise<User[]> => {
    const data = await get<{ users: User[] } | User[]>("/users");
    return Array.isArray(data) ? data : data.users;
  },
  createUser: async (body: CreateUserRequest): Promise<User | null> => {
    const data = await post<{ user?: User } | User | undefined>("/users", body);
    if (!data) return null;
    return "user" in data && data.user ? data.user : "id" in data ? data : null;
  },
  deleteUser: (userId: string) => del(`/users/${id(userId)}`),

  // Libraries, scanning, settings, filesystem
  libraries: () => get<{ libraries: Library[] }>("/libraries").then((r) => r.libraries),
  createLibrary: (body: LibraryInput) =>
    post<{ library: Library }>("/libraries", body).then((r) => r.library),
  deleteLibrary: (libraryId: string) => del(`/libraries/${id(libraryId)}`),
  startScan: (libraryId: string | null, options: ScanOptions = {}) =>
    post<{ started: boolean }>("/libraries/scan", { library_id: libraryId, ...options }),
  scanStatus: (signal?: AbortSignal) => get<ScanStatus>("/libraries/scan/status", { signal }),
  settings: (signal?: AbortSignal) => get<Settings>("/settings", { signal }),
  updateSettings: (patch: SettingsPatch) => request<Settings | undefined>("PATCH", "/settings", { body: patch }),
  uploadBackdrop: (file: File, onProgress?: (fraction: number) => void) =>
    sendFile<BackdropUpload>("PUT", "/settings/backdrop", file, onProgress),
  deleteBackdrop: () => del("/settings/backdrop"),
  activateSupporterKey: (key: string) => request<{ supporter: SupporterInfo }>("PUT", "/settings/supporter", { body: { key } }),
  removeSupporterKey: () => del("/settings/supporter"),
  browse: (path: string, options?: { quiet?: boolean }) =>
    get<FsBrowseResponse>("/filesystem/browse", { query: { path }, quiet: options?.quiet }),

  // Cinema
  cinemaHome: (signal?: AbortSignal) => get<CinemaHome>("/cinema/home", { signal }),
  movies: (query: MovieQuery, signal?: AbortSignal) =>
    get<Paged<MediaItem>>("/movies", { query: { ...query }, signal }),
  shows: (query: ShowQuery, signal?: AbortSignal) =>
    get<Paged<ShowSummary>>("/shows", { query: { ...query }, signal }),
  show: (showId: string, signal?: AbortSignal) => get<ShowDetail>(`/shows/${id(showId)}`, { signal }),
  media: (mediaId: string, signal?: AbortSignal) => get<MediaDetail>(`/media/${id(mediaId)}`, { signal }),
  setProgress: (mediaId: string, body: ProgressUpdate, keepalive = false) =>
    request<void>("PUT", `/media/${id(mediaId)}/progress`, { body, keepalive }),
  setMediaFavorite: (mediaId: string, favorite: boolean) =>
    favorite ? post<void>(`/media/${id(mediaId)}/favorite`) : del(`/media/${id(mediaId)}/favorite`),

  // Video streaming
  hlsStart: (mediaId: string, body: HlsStartRequest, signal?: AbortSignal) =>
    post<HlsSession>(`/stream/hls/${id(mediaId)}/start`, body, { signal }),
  hlsStop: (sessionId: string, keepalive = false) =>
    del(`/stream/hls/${id(sessionId)}`, { keepalive, quiet: true }),
  /** Takes no signal: a link the server has made can only be revoked by somebody who knows its token. */
  airplayCreate: (body: AirplayLinkRequest) => post<AirplayLink>("/stream/airplay", body),
  airplayRemove: (token: string) => del(`/stream/airplay/${id(token)}`, { keepalive: true, quiet: true }),

  // Music
  musicStats: (signal?: AbortSignal) => get<MusicStats>("/music/stats", { signal }),
  tracks: (query: TrackQuery, signal?: AbortSignal) =>
    get<Paged<Track>>("/music/tracks", { query: { ...query }, signal }),
  albums: (query: AlbumQuery, signal?: AbortSignal) =>
    get<Paged<Album>>("/music/albums", { query: { ...query }, signal }),
  album: (albumId: string, signal?: AbortSignal) =>
    get<{ album: Album; tracks: Track[] }>(`/music/albums/${id(albumId)}`, { signal }),
  artists: (query: { q?: string; limit?: number; offset?: number }, signal?: AbortSignal) =>
    get<Paged<Artist>>("/music/artists", { query, signal }),
  artist: (artistId: string, signal?: AbortSignal) =>
    get<{ artist: Artist; albums: Album[]; tracks: Track[] }>(`/music/artists/${id(artistId)}`, { signal }),
  shuffle: (body: ShuffleRequest) => post<ShuffleResponse>("/music/shuffle", body),
  shuffleSlice: (sessionId: string, offset: number, limit: number) =>
    get<ShuffleResponse>(`/music/shuffle/${id(sessionId)}`, { query: { offset, limit } }),
  reshuffle: (sessionId: string, body: ReshuffleRequest) =>
    post<ShuffleResponse>(`/music/shuffle/${id(sessionId)}/reshuffle`, body),
  deleteTrack: (trackId: string) => del(`/music/tracks/${id(trackId)}`),
  scrobble: (trackId: string) => post<void>(`/music/tracks/${id(trackId)}/scrobble`),
  setTrackFavorite: (trackId: string, favorite: boolean) =>
    favorite
      ? post<void>(`/music/tracks/${id(trackId)}/favorite`)
      : del(`/music/tracks/${id(trackId)}/favorite`),

  // Playlists
  playlists: (signal?: AbortSignal) =>
    get<{ playlists: Playlist[] }>("/playlists", { signal }).then((r) => r.playlists),
  createPlaylist: (body: PlaylistInput) =>
    post<{ playlist: Playlist }>("/playlists", body).then((r) => r.playlist),
  playlist: (playlistId: string, signal?: AbortSignal) =>
    get<{ playlist: Playlist; tracks: Track[] }>(`/playlists/${id(playlistId)}`, { signal }),
  updatePlaylist: (playlistId: string, body: PlaylistInput) =>
    request<{ playlist?: Playlist } | undefined>("PATCH", `/playlists/${id(playlistId)}`, { body }),
  deletePlaylist: (playlistId: string) => del(`/playlists/${id(playlistId)}`),
  addPlaylistItems: (playlistId: string, trackIds: string[]) =>
    post<void>(`/playlists/${id(playlistId)}/items`, { track_ids: trackIds }),
  removePlaylistItem: (playlistId: string, trackId: string) =>
    del(`/playlists/${id(playlistId)}/items/${id(trackId)}`),

  // Search
  search: (q: string, limit: number, signal?: AbortSignal) =>
    get<SearchResults>("/search", { query: { q, limit }, signal }),
};

// ── Binary stream URLs (cookie-authenticated, used directly by media elements) ──

export type AudioQuality = "original" | "opus-192" | "opus-128" | "aac-192";

export const AUDIO_QUALITIES: { id: AudioQuality; label: string; hint: string }[] = [
  { id: "original", label: "Original / Lossless", hint: "Bit-perfect direct stream" },
  { id: "opus-192", label: "Opus 192k", hint: "Transparent, low data" },
  { id: "opus-128", label: "Opus 128k", hint: "Great on mobile data" },
  { id: "aac-192", label: "AAC 192k", hint: "Maximum compatibility" },
];

export function videoStreamUrl(mediaId: string): string {
  return `${API_BASE}/stream/video/${id(mediaId)}`;
}

export function audioStreamUrl(trackId: string, quality: AudioQuality): string {
  const base = `${API_BASE}/stream/audio/${id(trackId)}`;
  switch (quality) {
    case "original":
      return `${base}?transcode=none`;
    case "opus-192":
      return `${base}?transcode=opus&bitrate=192`;
    case "opus-128":
      return `${base}?transcode=opus&bitrate=128`;
    case "aac-192":
      return `${base}?transcode=aac&bitrate=192`;
  }
}

export function subtitleUrl(mediaId: string, trackIndex: number): string {
  return `${API_BASE}/stream/subtitles/${id(mediaId)}/${trackIndex}.vtt`;
}

export function errorMessage(error: unknown, fallback = "Something went wrong."): string {
  if (error instanceof ApiError) return error.message;
  if (error instanceof Error && error.message) return error.message;
  return fallback;
}

export function isAbort(error: unknown): boolean {
  return error instanceof DOMException && error.name === "AbortError";
}
