import { command, external, repo, status, type Guide, type Section } from './content';
import { icons } from './icons';

function endpoints(id: string, title: string, rows: string[][]): Section {
  const body = rows.map(([verbs, path, description]) => `<div class="endpoint">
    <span>${verbs.split(' ').map(verb => `<b class="${verb}">${verb}</b>`).join('')}</span>
    <code>/api/v1${path}</code><p>${description}</p></div>`).join('');
  return { id, title, body };
}

const flags = [
  ['--host', 'HOST', 'Listen address, default 0.0.0.0'],
  ['--port', 'PORT', 'HTTP port, default 8096'],
  ['--bind', 'BIND', 'IP:port override for both host and port'],
  ['--data-dir', 'DATA_DIR', 'Database, artwork and transcodes, default ./bopfin-data on new installs'],
  ['--web-dir', 'WEB_DIR', 'Directory to serve in place of the embedded UI'],
  ['--ffmpeg', 'FFMPEG', 'Encoder executable, default ffmpeg'],
  ['--ffprobe', 'FFPROBE', 'Media inspection executable, default ffprobe'],
  ['--transcode-idle-secs', 'TRANSCODE_IDLE_SECS', 'Stop idle video jobs after this many seconds, default 120'],
  ['--online-metadata', 'ONLINE_METADATA', 'Override the saved setting for keyless lookups (true or false). Enabled by default. A configured TMDB key is independent.'],
  ['--tmdb-api-url', 'TMDB_API_URL', 'TMDB metadata API base URL'],
  ['--tmdb-image-url', 'TMDB_IMAGE_URL', 'TMDB artwork base URL'],
  ['--tvmaze-api-url', 'TVMAZE_API_URL', 'TVMaze API base URL'],
  ['--imdb-suggest-url', 'IMDB_SUGGEST_URL', 'IMDb suggestion service URL'],
  ['--wikipedia-api-url', 'WIKIPEDIA_API_URL', 'Wikipedia API base URL'],
  ['--anilist-api-url', 'ANILIST_API_URL', 'AniList API URL'],
  ['--supporter-pubkey', 'SUPPORTER_PUBKEY', 'Test override for the built-in Ed25519 verification key (64 hexadecimal digits)'],
  ['--trusted-proxies', 'TRUSTED_PROXIES', 'Comma-separated proxy IPs or CIDRs trusted for X-Forwarded-For, default 127.0.0.0/8,::1'],
  ['Environment only', 'VAAPI_DEVICE', 'VA-API device, default /dev/dri/renderD128'],
];

export const api: Guide = {
  path: '/api', label: 'API & CLI', icon: icons.code, title: 'REST API v1 <em>&amp; CLI</em>',
  intro: 'Configure the server, sign in and connect your own tools to Bopfin.',
  sections: [
    { id: 'cli', title: 'Command line',
      body: `<p>Run <code>bopfin serve</code> or just <code>bopfin</code> to start the server. Use <code>--help</code> for common options and <code>--version</code> for the installed version. Flags take precedence over their matching environment variables. A full bind address overrides the separate host and port.</p>
        ${command('bopfin serve --host 127.0.0.1 --port 8096 --data-dir ./bopfin-data')}
        <details><summary>CLI flags and BOPFIN_* environment variables</summary>
        ${flags.map(([flag, env, description]) => `<div class="flag"><code>${flag}</code><code>BOPFIN_${env}</code><p>${description}</p></div>`).join('')}
        </details>`,
    },
    { id: 'auth', title: 'Authentication',
      body: `<p>Requests use the <code>/api/v1</code> base path. Check server status without signing in.</p>${command(status)}
        <p>Send JSON with <code>username</code> and <code>password</code> to <code>POST /api/v1/auth/login</code>. Login and setup both return a user and token and set the <code>HttpOnly</code>, <code>SameSite=Lax</code> cookie <code>bopfin_session</code>.</p>
        <p>Browsers send the cookie on same-origin requests. For scripts, store the token privately in a shell variable such as <code>SESSION_TOKEN</code> and pass it in the Authorization header.</p>
        ${command(String.raw`curl -fsS http://127.0.0.1:8096/api/v1/auth/me \
  -H "Authorization: Bearer $SESSION_TOKEN"`)}
        <p>Routes below require authentication unless marked public. Replace placeholders like <code>:id</code> with real IDs. Most responses use JSON. A 204 has no body. Media, artwork, HLS playlists and subtitles use their own formats. Errors include <code>error.code</code> and <code>error.message</code>. See the ${external(repo+'/blob/main/docs/API_CONTRACT.md','full API contract')} for payloads.</p>`,
    },
    { id: 'proxy', title: 'Reverse proxies and browser requests',
      body: `<p>The native server listens on all interfaces by default. The repository’s Compose file publishes only <code>127.0.0.1:8096</code>. Keep setup private and preserve the original <code>Host</code> header when proxying.</p>
        <p>Sign-in throttling uses <code>X-Forwarded-For</code> only from a trusted proxy. Set <code>--trusted-proxies</code> or <code>BOPFIN_TRUSTED_PROXIES</code> to the proxy IPs or CIDRs as seen by Bopfin. The default trusts loopback only. In Docker, a host proxy may appear at a bridge address. An empty list trusts no proxies.</p>
        <p>For cookie-authenticated changes, Bopfin checks <code>Sec-Fetch-Site</code>. If absent, it compares the authority in <code>Origin</code>, when supplied, with <code>Host</code>. A rejected request returns <code>403 csrf_rejected</code>. HTTP/1 request headers have a 10-second read timeout.</p>
        <p>AirPlay receivers fetch video from the server themselves through temporary URLs under <code>/api/v1/stream/airplay/</code>. The receiving device needs network access to the address you opened Bopfin at and must trust its certificate. Anyone who has such a URL can watch that one stream until it expires. Use HTTPS, and turn off access logging for this path in your proxy or redact the token in it. Bopfin keeps the tokens out of its own logs.</p>`,
    },
    endpoints('system', 'System & accounts', [
      ['GET', '/system/status', 'Public · Version, setup state, counts, hardware, background_preset, background_url and supporter_tier (individual, server or null). Supporter names stay private to admins.'],
      ['GET', '/system/backdrop', 'Public · Active custom uploaded backdrop image (JPEG, PNG or WebP) when background_preset is custom, with ?v= cache busting and ETag'],
      ['POST', '/setup', 'Public once · Create the first admin and libraries. Returns 409 after setup.'],
      ['POST', '/auth/login', 'Public · Create a session'],
      ['GET', '/auth/me', 'Read the current user'],
      ['POST', '/auth/logout', 'End the session and clear the cookie'],
      ['GET POST', '/users', 'Admin · List or create users'],
      ['DELETE', '/users/:id', 'Admin · Remove a user'],
    ]),
    endpoints('libraries', 'Libraries & settings', [
      ['GET POST', '/libraries', 'List libraries or create one as admin'],
      ['DELETE', '/libraries/:id', 'Admin · Remove a library'],
      ['POST', '/libraries/scan', 'Admin · Set library_id for one library. Omit it or send null for all. Send <code>{"refresh_metadata": true}</code> to retry online lookups, including previously checked titles. Returns 202.'],
      ['GET', '/libraries/scan/status', 'Read scan counts, progress and last error'],
      ['GET', '/settings', 'Admin · Read online_metadata, tmdb_api_key_set, background_preset, background_url, has_custom_background and custom_background_url. The supporter field is null or an object with tier, name and issued_at. The TMDB and Supporter Keys stay on the server.'],
      ['PATCH', '/settings', 'Admin · Update server_name, online_metadata, tmdb_api_key, transcode_hw_accel, max_transcode_jobs or background_preset (default, ridge, signal, dunes, tides, afterglow or custom). See <a href="/settings">Server settings</a>.'],
      ['PUT', '/settings/supporter', 'Admin · Send <code>{"key": "BOPFIN-SUP-…"}</code> for offline Ed25519 verification. Returns the supporter object under <code>supporter</code> or 400 invalid_supporter_key.'],
      ['DELETE', '/settings/supporter', 'Admin · Remove the stored key and badge. Returns 204. All features remain available.'],
      ['GET', '/settings/backdrop', 'Admin · Preview the stored custom backdrop image even while another preset is active'],
      ['PUT', '/settings/backdrop', 'Admin · Upload a raw JPEG, PNG or WebP backdrop up to 8 MiB and switch background_preset to custom'],
      ['DELETE', '/settings/backdrop', 'Admin · Remove the custom backdrop (resets background_preset to default only when custom is active)'],
      ['GET', '/filesystem/browse?path=/', 'Admin · Browse server directories'],
    ]),
    endpoints('cinema', 'Cinema', [
      ['GET', '/cinema/home', 'Home rows, favorites and Continue Watching'],
      ['GET', '/movies', 'Filter and paginate movies with q, genre, year, sort, limit and offset'],
      ['GET', '/shows', 'Browse and filter shows'],
      ['GET', '/shows/:id', 'Show details, seasons and episodes'],
      ['GET', '/media/:id', 'Metadata, streams, next episode and similar titles'],
      ['PUT', '/media/:id/progress', 'Save position_sec, duration_sec and completed'],
      ['POST DELETE', '/media/:id/favorite', 'Add or remove a favorite'],
    ]),
    endpoints('streams', 'Streaming & subtitles', [
      ['GET', '/stream/video/:id', 'Direct Play with byte ranges and HTTP 206'],
      ['POST', '/stream/hls/:id/start', 'Set quality, audio_track and start_sec. Returns session_id, playlist_url, mode and hw_accel.'],
      ['GET', '/stream/hls/:session_id/index.m3u8', 'HLS playlist'],
      ['GET', '/stream/hls/:session_id/:segment', 'HLS media segment'],
      ['DELETE', '/stream/hls/:session_id', 'Stop the stream'],
      ['POST', '/stream/airplay', 'Create a temporary link to one stream for AirPlay receivers, from a media_id or HLS session_id. Returns token and url. The url is a credential. It expires after 2 hours without use, after 12 hours in any case and when you sign out. The oldest link is dropped beyond 16 per user or 1024 in total.'],
      ['GET', '/stream/airplay/:token/:file', 'Public · The original video, HLS playlist or segment behind a link. The token in the path is the credential.'],
      ['DELETE', '/stream/airplay/:token', 'Revoke a link'],
      ['GET', '/stream/subtitles/:id/:track_index.vtt', 'WebVTT subtitles'],
      ['GET', '/stream/audio/:id?transcode=none', 'Direct audio or set transcode to opus or aac and bitrate in kbps'],
    ]),
    endpoints('music', 'Music & shuffle', [
      ['GET', '/music/stats', 'Totals, lossless count and genres'],
      ['GET', '/music/tracks', 'Browse tracks by artist_id, album_id, genre, lossless or favorite'],
      ['DELETE', '/music/tracks/:id', 'Admin · Permanently delete the audio file and remove it from the library and all playlists. Returns 204 even if the file was already missing. Requires a writable music folder.'],
      ['GET', '/music/albums', 'Browse albums'],
      ['GET', '/music/albums/:id', 'Album and tracks'],
      ['GET', '/music/artists', 'Browse artists'],
      ['GET', '/music/artists/:id', 'Artist, albums and tracks'],
      ['POST', '/music/tracks/:id/scrobble', 'Record a play'],
      ['POST DELETE', '/music/tracks/:id/favorite', 'Add or remove a favorite'],
      ['POST', '/music/shuffle', 'Start a smart or uniform shuffle with optional filters. Returns session_id, offset, next_offset, exhausted and tracks.'],
      ['GET', '/music/shuffle/:session_id', 'Read a page with offset and limit. Returns next_offset and exhausted for pagination.'],
      ['POST', '/music/shuffle/:session_id/reshuffle', 'Create a new immutable session_id with optional mode and keep_current_track_id (returns offset, next_offset, exhausted and tracks)'],
    ]),
    endpoints('playlists', 'Playlists', [
      ['GET POST', '/playlists', 'List or create playlists'],
      ['GET PATCH DELETE', '/playlists/:id', 'Read tracks, edit details or delete the playlist'],
      ['POST', '/playlists/:id/items', 'Append an array of track_ids'],
      ['DELETE', '/playlists/:id/items/:track_id', 'Remove a track'],
    ]),
    endpoints('search', 'Search & artwork', [
      ['GET', '/search?q=moon&amp;limit=20', 'Search movies, shows, tracks, albums and artists'],
      ['GET', '/art/:kind/:id', 'Cached image for poster, backdrop, thumb, album or artist'],
    ]),
  ],
};
