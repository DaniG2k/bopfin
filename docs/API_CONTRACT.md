# Bopfin Media Server — Shared API Contract (v1)

Base path: `/api/v1`
Auth: HttpOnly `SameSite=Lax` cookie `bopfin_session` OR `Authorization: Bearer <token>`. The former cookie name `sable_session` is still accepted, but never set. Cookie-authenticated `POST`/`PUT`/`PATCH`/`DELETE` requests must come from the same origin (checked via `Sec-Fetch-Site` or `Origin` vs `Host`), otherwise `403` (`csrf_rejected`) is returned.
All responses are JSON (`application/json`) unless serving binary media/artwork/HLS/VTT.
Error format: `{ "error": { "code": "string", "message": "string" } }`.

## 1. System & Auth

### `GET /api/v1/system/status` (Public)
```json
{
  "initialized": true,
  "version": "0.1.0",
  "server_name": "Bopfin",
  "background_preset": "default",
  "background_url": null,
  "hw_accel": "vaapi",
  "ffmpeg_available": true,
  "supporter_tier": null,
  "counts": {
    "movies": 142,
    "shows": 24,
    "episodes": 412,
    "tracks": 18420,
    "albums": 1410,
    "artists": 620,
    "libraries": 3
  }
}
```
- `background_preset`: `"default" | "ridge" | "signal" | "dunes" | "tides" | "afterglow" | "custom"`.
- `background_url`: `"/api/v1/system/backdrop?v=<sha256>"` when `background_preset` is `"custom"` and an image is uploaded, otherwise `null`.
- `supporter_tier`: `"individual" | "server"` while a valid Supporter Key is active, otherwise `null`. Only the tier is public: the supporter's name is in `GET /settings` for administrators.

### `GET /api/v1/system/backdrop` (Public)
Serves the active custom uploaded backdrop image (`image/jpeg`, `image/png`, or `image/webp`) when `background_preset` is `"custom"` (accessible before sign-in so the login page can render it).
- Supports `?v=<sha256>`: returns `Cache-Control: public, max-age=31536000, immutable` when `v` matches the current image hash, or `Cache-Control: no-cache` otherwise, with `ETag` (`304 Not Modified` on `If-None-Match`) and `X-Content-Type-Options: nosniff`.
- Returns `404` when no custom backdrop is uploaded or another preset is active.

### `POST /api/v1/setup` (Public only when `!initialized`, else 409)
Request:
```json
{
  "username": "daniele",
  "password": "strongpassword123",
  "server_name": "Home Cinema",
  "libraries": [
    { "name": "Movies", "kind": "movies", "path": "/media/movies" },
    { "name": "TV Shows", "kind": "tv", "path": "/media/tv" },
    { "name": "Music", "kind": "music", "path": "/media/music" }
  ]
}
```
Response `201`: `{ "user": User, "token": "string" }` + `Set-Cookie: bopfin_session=...; HttpOnly; SameSite=Lax; Path=/`

### `POST /api/v1/auth/login` (Public)
Request: `{ "username": "string", "password": "string" }`
Response `200`: `{ "user": User, "token": "string" }` + `Set-Cookie`

### `POST /api/v1/auth/logout` (Auth)
Response `204` + clears cookie.

### `GET /api/v1/auth/me` (Auth)
Response `200`: `{ "user": User }`

```ts
interface User {
  id: string;
  username: string;
  role: "admin" | "member";
  created_at: string;
}
```

### `GET /api/v1/users` | `POST /api/v1/users` | `DELETE /api/v1/users/:id` (Admin)

## 2. Libraries, Scanning, Settings & Filesystem

### `GET /api/v1/libraries` (Auth)
Response: `{ "libraries": Library[] }`
```ts
interface Library {
  id: string;
  name: string;
  kind: "movies" | "tv" | "music";
  path: string;
  item_count: number;
  last_scan_at: string | null;
}
```

### `POST /api/v1/libraries` (Admin)
Request: `{ "name": "string", "kind": "movies" | "tv" | "music", "path": "string" }`
Response `201`: `{ "library": Library }`

### `DELETE /api/v1/libraries/:id` (Admin) -> `204`

### `POST /api/v1/libraries/scan` (Admin)
Both fields are optional. Supply `library_id` to scan one library, or omit it or pass `null` for all libraries. Set `refresh_metadata` to `true` to retry online lookups for previously checked titles. It defaults to `false` and respects the configured providers.

```json
{ "library_id": null, "refresh_metadata": true }
```

Response `202`: `{ "started": true }`

### `GET /api/v1/libraries/scan/status` (Auth)
```json
{
  "scanning": false,
  "library_id": null,
  "files_scanned": 1200,
  "files_added": 1200,
  "files_updated": 0,
  "files_removed": 0,
  "current_path": null,
  "started_at": "2026-12-20T00:00:00Z",
  "finished_at": "2026-12-20T00:00:04Z",
  "last_error": null
}
```

### `GET /api/v1/settings` | `PATCH /api/v1/settings` (Admin)
```ts
type BackgroundPreset = "default" | "ridge" | "signal" | "dunes" | "tides" | "afterglow" | "custom";

interface Settings {
  server_name: string;
  tmdb_api_key_set: boolean;
  transcode_hw_accel: "auto" | "vaapi" | "qsv" | "nvenc" | "videotoolbox" | "none";
  max_transcode_jobs: number;
  background_preset: BackgroundPreset;
  background_url: string | null;
  has_custom_background: boolean;
  custom_background_url: string | null;
  online_metadata: boolean;
  supporter: SupporterInfo | null;
}

type SupporterTier = "individual" | "server";
interface SupporterInfo {
  tier: SupporterTier;
  name: string | null;
  issued_at: string; // YYYY-MM-DD
}
```
PATCH accepts optional `{ server_name, tmdb_api_key, transcode_hw_accel, max_transcode_jobs, background_preset, online_metadata }`.
- `online_metadata` is the saved setting for keyless lookups (default `true`). `--online-metadata` or `BOPFIN_ONLINE_METADATA` overrides it at runtime. Local sidecars take priority. A configured TMDB key runs before keyless providers, even when this toggle is off. For local-only scans, disable keyless lookups and clear the TMDB key with `"tmdb_api_key": ""`.
- Setting `background_preset: "custom"` requires an uploaded backdrop (`has_custom_background: true`); otherwise returns `400` (`bad_request`).
- Selecting a bundled preset preserves the uploaded custom backdrop so admins can preview it via `custom_background_url` or switch back to `"custom"` without re-uploading.

### `GET /api/v1/settings/backdrop` (Admin)
Serves the stored custom uploaded backdrop image (`image/jpeg`, `image/png`, or `image/webp`) for admin preview even while another `background_preset` is active. Supports `?v=<sha256>` with `ETag`, `Cache-Control` (immutable when `v` matches the current hash, else `no-cache`), and `X-Content-Type-Options: nosniff`. Returns `404` when no custom backdrop is stored.

### `PUT /api/v1/settings/backdrop` (Admin)
Request: raw binary JPEG, PNG, or WebP image body, up to `8 MiB` (`8 * 1024 * 1024` bytes).
Stores the image in the artwork store, switches `background_preset` to `"custom"`, and returns `200`:
```json
{
  "background_preset": "custom",
  "background_url": "/api/v1/system/backdrop?v=<sha256>",
  "has_custom_background": true,
  "custom_background_url": "/api/v1/settings/backdrop?v=<sha256>"
}
```
Returns `400` (`invalid_image`) for unsupported image formats or `413` if the payload exceeds 8 MiB.

### `DELETE /api/v1/settings/backdrop` (Admin) -> `204`
Removes the stored custom backdrop reference. If `background_preset` is currently `"custom"`, resets it to `"default"`; otherwise preserves the active preset.

### `PUT /api/v1/settings/supporter` (Admin)
Request: `{ "key": "BOPFIN-SUP-<payload>.<signature>" }`. Verified offline against the Ed25519 public key built into Bopfin (override for tests only: `--supporter-pubkey` / `BOPFIN_SUPPORTER_PUBKEY`). Supporter Keys never unlock or gate any feature.
Returns `200` `{ "supporter": SupporterInfo }` and stores the key; returns `400` (`invalid_supporter_key`) for a key with a wrong prefix, bad base64, an invalid signature, an unsupported version or a payload over 512 bytes. The key and its receipt id are never returned again.

Key format: `BOPFIN-SUP-<payload_b64url_nopad>.<sig_b64url_nopad>`, where the payload is UTF-8 JSON `{ "v": 1, "t": "individual" | "server", "n"?: string, "i": "YYYY-MM-DD", "id"?: string }` (at most 512 bytes) and the signature is a 64-byte Ed25519 signature (verified strictly) over the ASCII bytes of `"BOPFIN-SUP-" + payload_b64url_nopad`.

### `DELETE /api/v1/settings/supporter` (Admin) -> `204`
Removes the stored Supporter Key.

### `GET /api/v1/filesystem/browse?path=/` (Admin)
Response: `{ "path": "/media", "parent": "/", "entries": [{ "name": "movies", "path": "/media/movies", "is_dir": true }] }`

## 3. Cinema (Movies & TV Shows)

```ts
interface MediaItem {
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

interface ShowSummary {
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

interface MediaStreamInfo {
  index: number;
  kind: "video" | "audio" | "subtitle";
  codec: string;
  language: string | null;
  title: string | null;
  channels: number | null;
  external: boolean;
}
```

### `GET /api/v1/cinema/home` (Auth)
```json
{
  "hero": MediaItem | null,
  "continue_watching": MediaItem[],
  "recently_added": MediaItem[],
  "movies": MediaItem[],
  "shows": ShowSummary[],
  "genres": [{ "name": "Sci-Fi", "items": MediaItem[] }],
  "favorites": MediaItem[]
}
```

### `GET /api/v1/movies?q=&genre=&year=&sort=added|title|year|rating|random&limit=50&offset=0`
Response: `{ "items": MediaItem[], "total": number }`

### `GET /api/v1/shows?q=&genre=&sort=added|title|year&limit=50&offset=0`
Response: `{ "items": ShowSummary[], "total": number }`

### `GET /api/v1/shows/:id`
Response: `{ "show": ShowSummary, "seasons": [{ "season_number": number, "episodes": MediaItem[] }] }`

### `GET /api/v1/media/:id`
Response: `{ "item": MediaItem, "streams": MediaStreamInfo[], "next_episode": MediaItem | null, "similar": MediaItem[] }`

### `PUT /api/v1/media/:id/progress`
Request: `{ "position_sec": number, "duration_sec": number | null, "completed": boolean | null }`
Response `204`

### `POST /api/v1/media/:id/favorite` | `DELETE /api/v1/media/:id/favorite` -> `204`

## 4. Video Streaming, HLS & Subtitles

### `GET /api/v1/stream/video/:id` (Auth)
Supports HTTP `Range` (`206 Partial Content`) with accurate `Content-Type`, `Accept-Ranges: bytes`, `Content-Range`.

### `POST /api/v1/stream/hls/:id/start` (Auth)
Request: `{ "quality": "original" | "1080p" | "720p" | "480p", "audio_track": number | null, "start_sec": number | null }`
Response `200`: `{ "session_id": "string", "playlist_url": "/api/v1/stream/hls/{session_id}/index.m3u8", "mode": "remux" | "transcode", "hw_accel": "string" }`

### `GET /api/v1/stream/hls/:session_id/index.m3u8` (Auth)
### `GET /api/v1/stream/hls/:session_id/:segment` (Auth)
### `DELETE /api/v1/stream/hls/:session_id` (Auth) -> `204`
### `POST /api/v1/stream/airplay` (Auth)
Request: `{ "media_id": "string" }` for the original file or `{ "session_id": "string" }` for one of the user's own HLS sessions
Response `200`: `{ "token": "string", "url": "/api/v1/stream/airplay/{token}/video" | "/api/v1/stream/airplay/{token}/index.m3u8" }`

AirPlay receivers fetch the stream themselves and have no session cookie, so the URL is the credential: whoever has it can watch this one stream. The token is not a session token and is rejected everywhere else. This response and everything behind a link is sent with `Cache-Control: no-store`.

A link stops working
- when it is deleted. Players do so when they close, but a browser may be gone before the request is sent, so this is best effort. The limits below are the fallback.
- when the session that created it signs out or expires, or its user is deleted. Other sessions of the same user keep their links.
- when its HLS session ends, or the server restarts.
- after 2 hours in which nothing was fetched through it, and after 12 hours in any case.
- when it is the oldest one and a new link needs its place. There are at most 16 links per user and 1024 in total.

Deployment notes
- The receiver connects to the server itself. It needs network access to the host the browser uses, and has to trust its certificate.
- Use HTTPS outside of a trusted network. Over plain HTTP anyone on the way can read the URL.
- Bopfin leaves tokens and query strings of these URLs out of its own logs. A reverse proxy usually writes full request paths to its access log: turn that off for `/api/v1/stream/airplay/` or redact the path segment after it.
### `GET /api/v1/stream/airplay/:token/video` | `/index.m3u8` | `/:segment` (Public, the token is the credential)
### `DELETE /api/v1/stream/airplay/:token` (Auth) -> `204`
### `GET /api/v1/stream/subtitles/:id/:track_index.vtt` (Auth) -> `text/vtt; charset=utf-8`

## 5. Music & True Library-Wide Shuffle

```ts
interface Track {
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

interface Album {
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

interface Artist {
  id: string;
  name: string;
  album_count: number;
  track_count: number;
  art_url: string | null;
}
```

### `GET /api/v1/music/stats` (Auth)
```json
{
  "total_tracks": 18420,
  "total_albums": 1410,
  "total_artists": 620,
  "total_duration_sec": 4128400,
  "total_size_bytes": 482000000000,
  "lossless_tracks": 12100,
  "genres": [{ "name": "Electronic", "count": 2410 }]
}
```

### `GET /api/v1/music/tracks?q=&artist_id=&album_id=&genre=&lossless=&favorite=&sort=title|artist|album|added|year|plays&limit=100&offset=0`
Response: `{ "items": Track[], "total": number }`

### `DELETE /api/v1/music/tracks/:id` (Admin) -> `204`

Permanently deletes the audio file from the server and removes the track from all users' playlists, favorites, play history and search results. Empty albums and artists are removed. Existing shuffle sessions skip the track. A missing file still allows cleanup of the indexed track.

- `403 forbidden` for non-admins or a linked target, `404 not_found` for an unknown track.
- `409 library_busy` during a music scan or another deletion. Retry when it finishes.
- `409 not_regular_file` if the path is no longer a regular file.
- `409 read_only_library` or `403 permission_denied` if the folder is read-only or access is denied. Check write permissions and Docker Compose `:ro` mounts. A failed file removal leaves the index unchanged.

### `GET /api/v1/music/albums?q=&artist_id=&genre=&sort=title|artist|year|added&limit=60&offset=0`
Response: `{ "items": Album[], "total": number }`

### `GET /api/v1/music/albums/:id`
Response: `{ "album": Album, "tracks": Track[] }`

### `GET /api/v1/music/artists?q=&limit=60&offset=0`
Response: `{ "items": Artist[], "total": number }`

### `GET /api/v1/music/artists/:id`
Response: `{ "artist": Artist, "albums": Album[], "tracks": Track[] }`

### `POST /api/v1/music/shuffle` (Auth) — TRUE LIBRARY-WIDE RANDOMIZATION
Request:
```json
{
  "mode": "smart",
  "seed": null,
  "library_id": null,
  "genre": null,
  "artist_id": null,
  "album_id": null,
  "playlist_id": null,
  "lossless_only": false,
  "favorites_only": false,
  "start_track_id": null,
  "limit": 100
}
```
Response `200`:
```json
{
  "session_id": "shuf_...",
  "seed": 82349102348,
  "mode": "smart",
  "total_tracks": 18420,
  "offset": 0,
  "next_offset": 100,
  "exhausted": false,
  "tracks": [ ...Track ]
}
```
- `"uniform"`: Fisher-Yates with a seed from the operating system's random number generator, over the entire matching track ID corpus (zero page-local bias, zero duplicates across the full cycle).
- `"smart"`: Artist-spaced Fisher-Yates (distributes tracks from the same artist evenly across the full global deck so consecutive plays from the same artist are avoided while still visiting 100% of matching tracks).
- `next_offset` gives the deck offset for the next page, and `exhausted` is `true` once the returned slice reaches the end of the shuffled deck.

### `GET /api/v1/music/shuffle/:session_id?offset=100&limit=100` (Auth)
Response: `{ "session_id": "string", "seed": number, "mode": "string", "total_tracks": number, "offset": number, "next_offset": number, "exhausted": boolean, "tracks": Track[] }`

### `POST /api/v1/music/shuffle/:session_id/reshuffle` (Auth)
Request: `{ "mode": "uniform" | "smart" | null, "keep_current_track_id": "string | null", "limit": 100 }`
Response: same as `POST /api/v1/music/shuffle` (returns a new immutable `session_id` so concurrent reshuffles never interleave decks).

### `GET /api/v1/stream/audio/:id?transcode=none|opus|aac&bitrate=192` (Auth)
Range-capable direct stream (`none`) or FFmpeg transcoded audio stream.

### `POST /api/v1/music/tracks/:id/scrobble` (Auth) -> `204`
### `POST /api/v1/music/tracks/:id/favorite` | `DELETE /api/v1/music/tracks/:id/favorite` (Auth) -> `204`

### Playlists
- `GET /api/v1/playlists` -> `{ "playlists": Playlist[] }`
- `POST /api/v1/playlists` -> `{ "name": "string", "description": "string | null" }` -> `201 { "playlist": Playlist }`
- `GET /api/v1/playlists/:id` -> `{ "playlist": Playlist, "tracks": Track[] }`
- `PATCH /api/v1/playlists/:id` -> `{ "name": "string", "description": "string | null" }`
- `DELETE /api/v1/playlists/:id` -> `204`
- `POST /api/v1/playlists/:id/items` -> `{ "track_ids": string[] }` -> `204`
- `DELETE /api/v1/playlists/:id/items/:track_id` -> `204`

```ts
interface Playlist {
  id: string;
  name: string;
  description: string | null;
  track_count: number;
  duration_sec: number;
  created_at: string;
  updated_at: string;
}
```

## 6. Unified Search & Artwork

### `GET /api/v1/search?q=...&limit=20` (Auth)
```json
{
  "movies": MediaItem[],
  "shows": ShowSummary[],
  "tracks": Track[],
  "albums": Album[],
  "artists": Artist[]
}
```

### `GET /api/v1/art/:kind/:id` (Auth)
`kind`: `poster` | `backdrop` | `thumb` | `album` | `artist`. Returns `image/jpeg`, `image/png`, or `image/webp` with `ETag` + `Cache-Control`.

## 7. Jellyfin Compatibility

Next to `/api/v1`, the server speaks the part of Jellyfin's API that apps need to browse and play. It is on Jellyfin's own paths, optionally below `/emby`, in any case. It is a second way to the same data: accounts, sessions, progress, plays, favorites and playlists are those of `/api/v1`. The web interface does not use it, and `/api/v1` accepts none of the credentials below.

**Version.** The target is Jellyfin 10.11, and `/System/Info` says `10.11.11`: clients refuse servers that seem too old, and Jellyfin for Android TV 0.20 wants at least 10.11.0. Requests and answers were checked against Jellyfin's OpenAPI description of 10.11.11, its Kotlin SDK 1.8.12, and the source code of these clients: Jellyfin for Android TV 0.20.3, Finamp 1.0.2 and Swiftfin 1.4. Automated tests repeat their requests. **None of it has been tried with the apps on real devices yet.**

**Credentials.** `POST /Users/AuthenticateByName` with `{ "Username", "Pw" }` returns an `AccessToken`, within the same limits as `/api/v1/auth/login`. It is sent as `Authorization: MediaBrowser Token="…"` (or `Emby`), `X-Emby-Authorization`, `X-Emby-Token` or `X-MediaBrowser-Token`. `?api_key=`, `?ApiKey=` and `?token=` work for `GET` and `HEAD` only, and are never logged. Cookies are ignored. `POST /Sessions/Logout` ends the session.

**Users.** A user id in the path or query must be the caller's own, otherwise `403`. Only `GET /Users/:id` lets administrators look at others. `GET /Users/Public` is always `[]`.

**Ids** are 32 hexadecimal digits, accepted with or without hyphens. The server's own `Id` is made up once and kept in the database.

| Paths | Notes |
| :--- | :--- |
| `/System/Info[/Public]`, `/System/Ping`, `/Branding/*`, `/QuickConnect/Enabled`, `/Localization/*`, `/DisplayPreferences/:id` | Preferences are accepted but not stored |
| `/Users`, `/Users/Me`, `/Users/:id`, `/Sessions`, `/Sessions/Capabilities[/Full]` | |
| `/UserViews`, `/Items`, `/Items/:id`, `/Items/Latest`, `/UserItems/Resume`, and the same below `/Users/:id` | `/Items` returns at most 10,000 items at once, like every other list |
| `/Items/:id/Similar`, `/Ancestors`, `/Items/Counts`, `/Items/Filters[2]`, `/Search/Hints`, `/Genres`, `/MusicGenres` | |
| `/Shows/NextUp`, `/Shows/:id/Seasons`, `/Shows/:id/Episodes` | |
| `/Artists`, `/Artists/AlbumArtists`, `/Artists/:name`, `/Playlists/:id/Items` | |
| `/Items/:id/PlaybackInfo` | See below |
| `/Videos/:id/stream[.ext]`, `/Items/:id/Download`, `/Items/:id/File` | The original file, with byte ranges |
| `/Audio/:id/stream[.ext]`, `/Audio/:id/universal` | The original file if it is what the client wants, otherwise a conversion |
| `/Videos/:id/master.m3u8`, `main.m3u8`, `/Videos/:id/hls/:stream/:file`, and the same below `/Audio/:id` | The playlist covers the whole file. FFmpeg starts at whichever segment is asked for |
| `DELETE /Videos/ActiveEncodings` | Ends the caller's streams of a `playSessionId` or else a `deviceId`, even while they are starting |
| `/Videos/:id/:id/Subtitles/:index[/:ticks]/Stream.vtt` or `.srt` | Text subtitles only |
| `/Items/:id/Images/:type[/:index]` | `Primary`, `Backdrop`, `Thumb`. Needs a session or the image's `tag`, otherwise `401`. Images are not resized |
| `/Sessions/Playing[/Progress\|/Stopped]`, `/UserPlayedItems/:id`, `/UserFavoriteItems/:id`, and the latter two below `/Users/:id` | Favorites are films, episodes and tracks |

**Deciding how to play.** `PlaybackInfo` offers the original file if `EnableDirectPlay`, `DirectPlayProfiles`, `CodecProfiles`, `MaxStreamingBitrate` and `MaxAudioChannels` allow it. Otherwise it links to the first of the client's `TranscodingProfiles` that can be served within these limits:

| Type | `Protocol` | `Container` | Codecs |
| :--- | :--- | :--- | :--- |
| Video | `hls` | `ts` | H.264 with AAC or MP3 |
| Video | `hls` | `mp4` | H.264 with AAC or Opus |
| Audio | `hls` | `ts` | AAC, MP3 |
| Audio | `hls` | `mp4` | AAC, Opus, FLAC |
| Audio | `http` | `aac`, `mp3`, `ogg`, `webm`, `mp4`, `flac` | AAC, MP3, Opus or FLAC, as is usual for the container |

A client that sends no `TranscodingProfiles` gets HLS with MPEG-TS for video and AAC for music. If nothing matches, or the bitrate is too low for any picture (about 220 kbps with sound), the answer is `"ErrorCode": "NoCompatibleStream"` without a source. Sound is converted to stereo at most. `BANDWIDTH` in the master playlist is meant as an upper limit for every segment, sound and container included, and is never more than `MaxStreamingBitrate`. Below about 2 Mbps the picture is always encoded in software, because hardware encoders do not keep to such limits. Above that, they may exceed them for a moment in extreme scenes.

**Music.** `Container` of `/Audio/:id/universal` lists what the player can play, optionally with codecs as in `mp4|aac`. `TranscodingContainer`, `AudioCodec`, `AudioBitRate` and `TranscodingProtocol` say what to convert everything else to. Without `Container` but with any of these, the track is always converted; without any of them, the original is sent. A format that cannot be produced is a `415`. HLS falls back to AAC instead, for example when Finamp is set to Vorbis.

**Playback reports.** `Stopped` counts a track as played after 30 seconds or half of it, or if the report has no `PositionTicks` at all. It ends the FFmpeg process behind the stream.

**Albums** have `Played`, `UnplayedItemCount` and `PlayedPercentage` in their `UserData`, for the user who asks.

Not supported: WebSockets and remote control, Quick Connect, managing the server, image subtitles in transcoded video, lyrics, instant mixes, and apps that load their interface from the server's `/web/`.
