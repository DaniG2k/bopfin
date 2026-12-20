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
  ['--tmdb-api-url', 'TMDB_API_URL', 'TMDB metadata API base URL'],
  ['--tmdb-image-url', 'TMDB_IMAGE_URL', 'TMDB artwork base URL'],
  ['--trusted-proxies', 'TRUSTED_PROXIES', 'Comma-separated proxy IPs or CIDRs trusted for X-Forwarded-For, default 127.0.0.0/8,::1'],
  ['Environment only', 'VAAPI_DEVICE', 'VA-API device, default /dev/dri/renderD128'],
];

export const api: Guide = {
  path: '/api', label: 'API & CLI', icon: icons.code, title: 'REST API v1 <em>&amp; CLI</em>',
  intro: 'Configure the server, sign in and connect your own tools to Bopfin.',
  sections: [
    { id: 'cli', title: 'Command line',
      body: `<p>Run <code>bopfin serve</code> to start the server. Flags take precedence over their matching environment variables. A full bind address overrides the separate host and port.</p>
        ${command('bopfin serve --host 127.0.0.1 --port 8096 --data-dir ./bopfin-data')}
        <details><summary>CLI flags and BOPFIN_* environment variables</summary>
        ${flags.map(([flag, env, description]) => `<div class="flag"><code>${flag}</code><code>BOPFIN_${env}</code><p>${description}</p></div>`).join('')}
        </details>`,
    },
    { id: 'auth', title: 'Authentication',
      body: `<p>Requests use the <code>/api/v1</code> base path. Check server status without signing in.</p>${command(status)}
        <p>Send JSON with <code>username</code> and <code>password</code> to <code>POST /api/v1/auth/login</code>. Login and setup both return a user and token and set the <code>HttpOnly</code>, <code>SameSite=Lax</code> cookie <code>bopfin_session</code>.</p>
        <p>Browsers send the cookie on same-origin requests. For scripts, store the token privately as <code>BOPFIN_TOKEN</code> and pass it in the Authorization header.</p>
        ${command(String.raw`curl -fsS http://127.0.0.1:8096/api/v1/auth/me \
  -H "Authorization: Bearer $BOPFIN_TOKEN"`)}
        <p>Routes below require authentication unless marked public. Replace placeholders like <code>:id</code> with real IDs. Responses use JSON except for media, artwork, playlists for HLS and subtitles. Errors include <code>error.code</code> and <code>error.message</code>. See the ${external(repo+'/blob/main/docs/API_CONTRACT.md','full API contract')} for payloads.</p>`,
    },
    endpoints('system', 'System & accounts', [
      ['GET', '/system/status', 'Public · Version, setup state, counts, hardware detection, background_preset and background_url'],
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
      ['POST', '/libraries/scan', 'Admin · Scan one library or pass a null library_id for all'],
      ['GET', '/libraries/scan/status', 'Read scan counts, progress and last error'],
      ['GET PATCH', '/settings', 'Admin · Read or update server, transcoding and backdrop settings (background_preset: default | ridge | signal | dunes | tides | afterglow | custom, background_url, has_custom_background, custom_background_url)'],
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
      ['POST', '/stream/hls/:id/start', 'Set quality, audio_track and start_sec. Returns session_id and playlist_url.'],
      ['GET', '/stream/hls/:session_id/index.m3u8', 'HLS playlist'],
      ['GET', '/stream/hls/:session_id/:segment', 'HLS media segment'],
      ['DELETE', '/stream/hls/:session_id', 'Stop the stream'],
      ['GET', '/stream/subtitles/:id/:track_index.vtt', 'WebVTT subtitles'],
      ['GET', '/stream/audio/:id?transcode=none', 'Direct audio or set transcode to opus or aac and bitrate in kbps'],
    ]),
    endpoints('music', 'Music & shuffle', [
      ['GET', '/music/stats', 'Totals, lossless count and genres'],
      ['GET', '/music/tracks', 'Browse tracks by artist_id, album_id, genre, lossless or favorite'],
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
