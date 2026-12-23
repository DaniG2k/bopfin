// Types mirror docs/API_CONTRACT.md (v1) field-for-field.

export interface ApiErrorBody {
  error: { code: string; message: string };
}

// ── System & auth ───────────────────────────────────────────────────────────

export type HwAccel = "auto" | "vaapi" | "qsv" | "nvenc" | "videotoolbox" | "none";

export interface SystemCounts {
  movies: number;
  shows: number;
  episodes: number;
  tracks: number;
  albums: number;
  artists: number;
  libraries: number;
}

/** The image behind every page: Bopfin's own pastel wash, a bundled scene, or the admin's upload. */
export type BackgroundPreset = "default" | "ridge" | "signal" | "dunes" | "tides" | "afterglow" | "custom";

/** A voluntary, one-time Supporter Key. It never unlocks or gates anything. */
export type SupporterTier = "individual" | "server";

export interface SupporterInfo {
  tier: SupporterTier;
  name: string | null;
  /** `YYYY-MM-DD`. */
  issued_at: string;
}

export interface SystemStatus {
  initialized: boolean;
  version: string;
  server_name: string;
  hw_accel: string;
  ffmpeg_available: boolean;
  counts: SystemCounts;
  /** Absent on servers that predate backdrops. */
  background_preset?: BackgroundPreset;
  /** Where the uploaded image is served; only set while the preset is `custom`. */
  background_url?: string | null;
  /** Set while a Supporter Key is active. Only the tier is public. Absent on older servers. */
  supporter_tier?: SupporterTier | null;
}

export type UserRole = "admin" | "member";

export interface User {
  id: string;
  username: string;
  role: UserRole;
  created_at: string;
}

export interface AuthResponse {
  user: User;
  token: string;
}

export interface SetupRequest {
  username: string;
  password: string;
  server_name: string;
  libraries: LibraryInput[];
}

export interface CreateUserRequest {
  username: string;
  password: string;
  role: UserRole;
}

// ── Libraries, scanning, settings, filesystem ───────────────────────────────

export type LibraryKind = "movies" | "tv" | "music";

export interface Library {
  id: string;
  name: string;
  kind: LibraryKind;
  path: string;
  item_count: number;
  last_scan_at: string | null;
}

export interface LibraryInput {
  name: string;
  kind: LibraryKind;
  path: string;
}

export interface ScanStatus {
  scanning: boolean;
  library_id: string | null;
  files_scanned: number;
  files_added: number;
  files_updated: number;
  files_removed: number;
  current_path: string | null;
  started_at: string | null;
  finished_at: string | null;
  last_error: string | null;
}

export interface Settings {
  server_name: string;
  tmdb_api_key_set: boolean;
  transcode_hw_accel: HwAccel;
  max_transcode_jobs: number;
  background_preset?: BackgroundPreset;
  background_url?: string | null;
  /** An uploaded image is kept on the server, whichever background is active. Absent on older servers. */
  has_custom_background?: boolean;
  /** Admin-only address of that image, served even while another background is active. */
  custom_background_url?: string | null;
  /** Posters, backdrops and descriptions fetched online without an API key. Absent on older servers. */
  online_metadata?: boolean;
  /** The active Supporter Key, as verified by the server; the key itself is never sent back. Absent on older servers. */
  supporter?: SupporterInfo | null;
}

export interface SettingsPatch {
  server_name?: string;
  tmdb_api_key?: string;
  transcode_hw_accel?: HwAccel;
  max_transcode_jobs?: number;
  /** `custom` is only accepted once an image was uploaded. */
  background_preset?: BackgroundPreset;
  online_metadata?: boolean;
}

/** Extra options for `POST /libraries/scan`. */
export interface ScanOptions {
  /** Look posters, backdrops and episode details up online again, also for items looked up before. */
  refresh_metadata?: boolean;
}

export interface BackdropUpload {
  background_preset: "custom";
  background_url: string;
  has_custom_background?: boolean;
  custom_background_url?: string | null;
}

export interface FsEntry {
  name: string;
  path: string;
  is_dir: boolean;
}

export interface FsBrowseResponse {
  path: string;
  parent: string | null;
  entries: FsEntry[];
}

// ── Cinema ──────────────────────────────────────────────────────────────────

export interface MediaItem {
  id: string;
  library_id: string;
  kind: "movie" | "episode";
  title: string;
  sort_title: string;
  overview: string | null;
  tagline: string | null;
  year: number | null;
  rating: number | null;
  content_rating: string | null;
  genres: string[];
  runtime_sec: number;
  width: number | null;
  height: number | null;
  video_codec: string | null;
  audio_codec: string | null;
  audio_channels: number | null;
  container: string | null;
  hdr: boolean;
  file_size: number;
  poster_url: string | null;
  backdrop_url: string | null;
  thumb_url: string | null;
  show_id: string | null;
  show_title: string | null;
  season_number: number | null;
  episode_number: number | null;
  progress_sec: number;
  completed: boolean;
  favorite: boolean;
  added_at: string;
}

export interface ShowSummary {
  id: string;
  library_id: string;
  title: string;
  year: number | null;
  overview: string | null;
  rating: number | null;
  genres: string[];
  season_count: number;
  episode_count: number;
  poster_url: string | null;
  backdrop_url: string | null;
  added_at: string;
}

export interface MediaStreamInfo {
  index: number;
  kind: "video" | "audio" | "subtitle";
  codec: string;
  language: string | null;
  title: string | null;
  channels: number | null;
  external: boolean;
}

export interface CinemaHome {
  hero: MediaItem | null;
  continue_watching: MediaItem[];
  recently_added: MediaItem[];
  movies: MediaItem[];
  shows: ShowSummary[];
  genres: { name: string; items: MediaItem[] }[];
  favorites: MediaItem[];
}

export interface Paged<T> {
  items: T[];
  total: number;
}

export type MovieSort = "added" | "title" | "year" | "rating" | "random";
export type ShowSort = "added" | "title" | "year";

export interface Season {
  season_number: number;
  episodes: MediaItem[];
}

export interface ShowDetail {
  show: ShowSummary;
  seasons: Season[];
}

export interface MediaDetail {
  item: MediaItem;
  streams: MediaStreamInfo[];
  next_episode: MediaItem | null;
  similar: MediaItem[];
}

export interface ProgressUpdate {
  position_sec: number;
  duration_sec: number | null;
  completed: boolean | null;
}

// ── Video streaming ─────────────────────────────────────────────────────────

export type HlsQuality = "original" | "1080p" | "720p" | "480p";

export interface HlsStartRequest {
  quality: HlsQuality;
  audio_track: number | null;
  start_sec: number | null;
}

export interface HlsSession {
  session_id: string;
  playlist_url: string;
  mode: "remux" | "transcode";
  hw_accel: string;
}

/** What an AirPlay link is made for: an item to play directly, or a running HLS session. */
export type AirplayLinkRequest = { media_id: string } | { session_id: string };

export interface AirplayLink {
  token: string;
  url: string;
}

// ── Music ───────────────────────────────────────────────────────────────────

export interface Track {
  id: string;
  library_id: string;
  title: string;
  artist: string;
  album_artist: string;
  artist_id: string;
  album: string;
  album_id: string;
  genre: string | null;
  year: number | null;
  track_number: number | null;
  disc_number: number | null;
  duration_sec: number;
  bitrate_kbps: number | null;
  sample_rate: number | null;
  channels: number | null;
  codec: string;
  lossless: boolean;
  file_size: number;
  art_url: string | null;
  play_count: number;
  favorite: boolean;
  added_at: string;
}

export interface Album {
  id: string;
  title: string;
  artist: string;
  artist_id: string;
  year: number | null;
  genre: string | null;
  track_count: number;
  duration_sec: number;
  art_url: string | null;
}

export interface Artist {
  id: string;
  name: string;
  album_count: number;
  track_count: number;
  art_url: string | null;
}

export interface MusicStats {
  total_tracks: number;
  total_albums: number;
  total_artists: number;
  total_duration_sec: number;
  total_size_bytes: number;
  lossless_tracks: number;
  genres: { name: string; count: number }[];
}

export type TrackSort = "title" | "artist" | "album" | "added" | "year" | "plays";
export type AlbumSort = "title" | "artist" | "year" | "added";

export interface TrackQuery {
  q?: string;
  artist_id?: string;
  album_id?: string;
  genre?: string;
  lossless?: boolean;
  favorite?: boolean;
  sort?: TrackSort;
  limit?: number;
  offset?: number;
}

export type ShuffleMode = "smart" | "uniform";

export interface ShuffleRequest {
  mode: ShuffleMode;
  seed: number | null;
  library_id: string | null;
  genre: string | null;
  artist_id: string | null;
  album_id: string | null;
  playlist_id: string | null;
  lossless_only: boolean;
  favorites_only: boolean;
  start_track_id: string | null;
  limit: number;
}

export interface ShuffleResponse {
  session_id: string;
  seed: number;
  mode: ShuffleMode;
  total_tracks: number;
  offset: number;
  tracks: Track[];
  /** Deck offset the next slice starts at. Absent on older servers: fall back to `offset + tracks.length`. */
  next_offset?: number;
  /** The deck has no cards left past this slice. */
  exhausted?: boolean;
}

export interface ReshuffleRequest {
  mode: ShuffleMode | null;
  keep_current_track_id: string | null;
  limit: number;
}

export type AudioTranscode = "none" | "opus" | "aac";

export interface Playlist {
  id: string;
  name: string;
  description: string | null;
  track_count: number;
  duration_sec: number;
  created_at: string;
  updated_at: string;
}

export interface PlaylistInput {
  name: string;
  description: string | null;
}

// ── Search ──────────────────────────────────────────────────────────────────

export interface SearchResults {
  movies: MediaItem[];
  shows: ShowSummary[];
  tracks: Track[];
  albums: Album[];
  artists: Artist[];
}
