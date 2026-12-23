import { icons } from './icons';

const ESCAPES: Record<string, string> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
};

export const esc = (value: string): string => value.replace(/[&<>"']/g, (c) => ESCAPES[c]);

export const repo = 'https://github.com/DaniG2k/bopfin';
export const status = 'curl -fsS http://127.0.0.1:8096/api/v1/system/status';

export function command(text: string) {
  return `<div class="cmd">${icons.terminal}<code tabindex="0">${esc(text)}</code>
    <button aria-label="Copy command" title="Copy command">${icons.copy}<span role="status">Copy</span></button></div>`;
}

export function external(href: string, label: string) {
  return `<a href="${href}" target="_blank" rel="noopener noreferrer">${label} ${icons.external}</a>`;
}

export interface Section {
  id: string;
  title: string;
  body: string;
}

export interface Guide {
  path: string;
  label: string;
  icon: string;
  title: string;
  intro: string;
  sections: Section[];
  steps?: boolean;
}

const install = 'curl -fsSL https://bopfin.com/install.sh | sh';
const serve = 'bopfin serve --bind 127.0.0.1:8096';
const local = external('http://localhost:8096', 'localhost:8096');

const compose = (port: number) => `services:
  bopfin:
    build: ${repo}.git
    ports: ["127.0.0.1:${port}:8096"]
    volumes:
      - bopfin_data:/data
      - /path/to/media:/media:ro
volumes:
  bopfin_data: {}`;

export const platforms = [
  {
    id: 'macos', title: 'macOS', icon: icons.apple,
    body: `<p>Open <strong>Terminal</strong> and run the installer.</p>
      ${command(install)}
      <p>Start the server and keep this window open.</p>
      ${command(serve)}`,
  },
  {
    id: 'linux', title: 'Ubuntu / Linux', icon: icons.terminal,
    body: `<p>On Linux with systemd the installer starts Bopfin on all interfaces. Use a trusted network. For local-only access, apply the <a href="/tailscale#loopback">systemd override</a> before installation.</p>
      ${command(install)}
      <p>Check the running service.</p>${command('systemctl status bopfin.service')}
      <p>Without systemd, start the server yourself.</p>${command(serve)}`,
  },
  {
    id: 'windows', title: 'Windows', icon: icons.windows,
    body: `<p>Install Git, Bun, Rust 1.90+ and Visual Studio C++ Build Tools. Open a new <strong>PowerShell</strong> window to build Bopfin from source.</p>
      ${command(String.raw`Invoke-WebRequest https://bopfin.com/install.ps1 -OutFile .\install.ps1
.\install.ps1`)}
      <p>Start the server from a folder where you can keep its data.</p>
      ${command('bopfin.exe serve --bind 127.0.0.1:8096')}`,
  },
  {
    id: 'docker', title: 'Docker Compose', icon: icons.docker,
    body: `<p>In an empty directory, save this as <code>compose.yaml</code>. Replace <code>/path/to/media</code> with your media folder. The named volume keeps your settings between restarts.</p>
      ${command(compose(8096))}
      <p>Build and start Bopfin. Linux users can also <a href="/hardware-transcoding#docker-gpu">pass through a GPU</a>.</p>
      ${command('docker compose up -d --build')}`,
  },
];

export const start: Guide = {
  path: '/', label: 'Quick Start', icon: icons.bolt, title: 'Quick <em>Start</em>',
  intro: 'Turn your computer into a private streaming server for movies, TV shows and music.',
  steps: true,
  sections: [
    { id: 'install', title: 'Install Bopfin',
      body: `<div class="switch os" role="group" aria-label="Installation method">
        <span class="glide-pill" aria-hidden="true"></span>
        ${platforms.map(p => `<button data-os="${p.id}" aria-controls="${p.id}" aria-pressed="false">${p.icon}${p.title}</button>`).join('')}
      </div>${platforms.map(p => `<div id="${p.id}" class="platform" hidden>${p.body}</div>`).join('')}`,
    },
    { id: 'setup', title: 'Set up your server',
      body: `<p>Open ${local} on the server to launch the first-run wizard. Whoever completes setup first becomes the administrator.</p>
       <ol><li>Give the server a name you’ll recognize on the sign-in screen.</li>
       <li>Create your admin username and a unique password.</li>
       <li>Enter the folders for <strong>Movies</strong>, <strong>TV Shows</strong> and <strong>Music</strong>. In Docker, use paths inside the container, such as <code>/media/movies</code>. Leave unused folders blank.</li></ol>`,
    },
    { id: 'scan', title: 'Scan and press play',
      body: `<p>With at least one folder selected, choose <strong>Finish &amp; scan</strong>. Open a movie in Cinema or start a <a href="/music-shuffle">library-wide shuffle</a> in Music. You can add more folders later in Settings.</p>
        <p>Bopfin looks up missing movie and TV artwork automatically. For a local-only library, finish setup without folders and <a href="/settings#metadata">turn off online lookups</a> before adding them.</p>
        <p>To check the movie and track counts, run this in a second terminal.</p>${command(status)}
        <a class="feature" href="/tailscale">${icons.shield}<span><strong>Private access with Tailscale</strong>Stream away from home without opening a router port.</span>${icons.arrowRight}</a>`,
    },
  ],
};

export const settings: Guide = {
  path: '/settings', label: 'Server Settings', icon: icons.star,
  title: 'Server <em>settings</em>',
  intro: 'Sign in as an administrator to manage artwork, choose a background or activate a Supporter Key.',
  sections: [
    { id: 'metadata', title: 'Find posters and episode details',
      body: `<p>Online lookups are on by default. The scanner keeps local <code>.nfo</code> details and sidecar images first. When you supply a TMDB API key under <strong>Settings → Server → Metadata</strong>, Bopfin tries TMDB before the keyless providers.</p>
        <ul><li><strong>TV shows.</strong> TVMaze supplies posters, backdrops, synopses, episode titles and stills.</li>
        <li><strong>Movies.</strong> Bopfin uses IMDb, Wikipedia and AniList to fill gaps in artwork and descriptions.</li></ul>
        <h3>Keep lookups local</h3>
        <p>Switch off <strong>Automatic posters &amp; metadata</strong> and leave the TMDB key unset. The toggle controls keyless providers only. To clear a saved TMDB key and turn off keyless lookups, send this body to <a href="/api#libraries">PATCH /api/v1/settings</a>.</p>
        ${command('{"online_metadata": false, "tmdb_api_key": ""}')}
        <p>The <a href="/api#cli">startup options</a> <code>--online-metadata</code> and <code>BOPFIN_ONLINE_METADATA</code> override the saved toggle. Set either to <code>true</code> or <code>false</code>.</p>
        <h3>Retry missing artwork</h3>
        <p>Choose <strong>Settings → Libraries → Refresh posters &amp; metadata</strong> to check existing titles again. The API equivalent is <code>POST /api/v1/libraries/scan</code> with <code>{"refresh_metadata": true}</code>. Include a <code>library_id</code> to limit the scan to one library.</p>`,
    },
    { id: 'backgrounds', title: 'Choose a server background',
      body: `<p>Open <strong>Settings → Appearance</strong>. Keep Default Pastel or choose one of the five bundled scenes. Their API values are <code>ridge</code>, <code>signal</code>, <code>dunes</code>, <code>tides</code> and <code>afterglow</code>.</p>
        <p>Upload a JPEG, PNG or WebP up to 8 MiB to use your own image. The active custom image is public on the sign-in screen. Switching presets keeps your upload for later. Deleting the active upload restores Default Pastel.</p>`,
    },
    { id: 'support', title: 'Activate a Supporter Key',
      body: `<p>A ${external('https://bopfin.com/support', 'Supporter Key')} is an optional one-time contribution. Both tiers add a thank-you badge in Settings. Every feature works without a key.</p>
        <ol><li>After Stripe confirms payment, copy the complete key from the return page. Keep a private backup.</li>
        <li>Open <strong>Settings → Support</strong> on your server, paste the key and choose <strong>Activate key</strong>.</li></ol>
        <p>Bopfin verifies the Ed25519 signature offline. Members see the tier. Admins can also see the issue date and the name if supplied. Removing the key clears the badge. You can reactivate it from your backup.</p>`,
    },
  ],
};

export const tailscale: Guide = {
  path: '/tailscale', label: 'Tailscale', icon: icons.shield,
  title: 'Private access with <em>Tailscale</em>',
  intro: 'Reach Bopfin at https://bopfin.<tailnet>.ts.net over private HTTPS without opening inbound firewall ports.',
  steps: true,
  sections: [
    { id: 'loopback', title: 'Keep Bopfin on localhost',
      body: `<p>Choose the option that matches your installation. Finish the <a href="/#setup">first-run wizard</a> locally before sharing access.</p>
        <h3>Terminal</h3><p>Stop any running copy, then launch Bopfin from the same data directory.</p>${command(serve)}
        <h3>Docker Compose</h3><p>Replace the entire <code>ports</code> list under <code>services.bopfin</code> with this mapping. Keep the container listening on <code>0.0.0.0</code> internally.</p>
        ${command('ports: ["127.0.0.1:8096:8096"]')}${command('docker compose up -d')}
        <h3>Linux systemd service</h3><p>Override the installer’s bind address. You can create this drop-in before installing.</p>
        ${command(`sudo mkdir -p /etc/systemd/system/bopfin.service.d
printf '%s\\n' '[Service]' 'Environment=BOPFIN_BIND=127.0.0.1:8096' | sudo tee /etc/systemd/system/bopfin.service.d/loopback.conf`)}
        <p>If already installed, reload and restart the service.</p>${command('sudo systemctl daemon-reload\nsudo systemctl restart bopfin')}
        <p>Check for a JSON response on the host.</p>${command(status)}`,
    },
    { id: 'service', title: 'Define the service',
      body: `<p>Connect both devices to the same tailnet. For a named ${external('https://tailscale.com/docs/features/tailscale-services', 'Tailscale Service')}, the host needs a tag-based identity. If you use a personal machine, skip to the <a href="#machine">machine URL</a>.</p>
        <p>In ${external('https://login.tailscale.com/admin/services','Tailscale Admin → Services')}, choose <strong>Advertise → Define a Service</strong>. Enter <code>bopfin</code> for the name and <code>tcp:443</code> for the endpoint. Select <strong>Add service</strong>.</p>`,
    },
    { id: 'serve', title: 'Start the HTTPS proxy',
      body: `<p>Run Serve on the Bopfin host. Tailscale handles the HTTPS certificate and forwards requests to your local HTTP server.</p>
        ${command('tailscale serve --bg --service=svc:bopfin --https=443 http://127.0.0.1:8096')}`,
    },
    { id: 'approve', title: 'Approve the host',
      body: `<p>In <strong>Services → svc:bopfin → Hosts</strong>, approve the pending host. From another authorized device on the tailnet, open the URL printed by Serve. Replace <code>&lt;tailnet&gt;</code> in <code>https://bopfin.&lt;tailnet&gt;.ts.net</code> with your DNS suffix.</p>`,
    },
    { id: 'machine', title: 'Alternative · Machine URL',
      body: `<p>After step 1, you can skip the named service and use the host’s own DNS name. Run this single command and open the printed <code>https://&lt;machine&gt;.&lt;tailnet&gt;.ts.net</code> address.</p>
        ${command('tailscale serve --bg http://127.0.0.1:8096')}`,
    },
    { id: 'troubleshooting', title: 'Troubleshooting',
      body: `${command('tailscale serve status --json')}
        <ul><li><strong>Name won’t resolve?</strong> Check MagicDNS in the admin DNS settings and confirm the client uses Tailscale DNS.</li>
        <li><strong>Certificate error?</strong> Enable ${external('https://tailscale.com/docs/how-to/set-up-https-certificates','HTTPS certificates')} and use the full DNS name. Certificate names appear in public transparency logs.</li>
        <li><strong>Can’t connect?</strong> Confirm the host is approved, your tailnet policy allows TCP 443 and Bopfin still answers on loopback. See ${external('https://tailscale.com/docs/features/tailscale-serve','Tailscale Serve')} for access controls.</li></ul>`,
    },
  ],
};

export const clients: Guide = {
  path: '/clients', label: 'Jellyfin Apps', icon: icons.tv,
  title: 'Connect <em>Jellyfin apps</em>',
  intro: 'Use native Apple TV, Android TV, mobile and music apps with your Bopfin server through the built-in Jellyfin 10.11 compatibility layer.',
  sections: [
    { id: 'supported', title: 'Supported apps',
      body: `<p>Point any compatible Jellyfin client directly at your Bopfin server URL (for example <code>http://192.168.1.50:8096</code> on home Wi-Fi, or <code>https://bopfin.&lt;tailnet&gt;.ts.net</code> over Tailscale) and sign in with your normal Bopfin username and password.</p>
        <ul><li><strong>Apple TV, iPhone &amp; iPad:</strong> Swiftfin and Infuse (native UI and playback).</li>
        <li><strong>Android TV &amp; Google TV:</strong> Jellyfin for Android TV (targets the Jellyfin 10.11 API surface).</li>
        <li><strong>Music on iOS &amp; Android:</strong> Finamp (original-quality files plus AAC, Opus and FLAC HLS transcoding).</li></ul>
        <p><strong>Not supported:</strong> clients that load their interface from a Jellyfin server’s <code>/web/</code> directory (such as the WebView-based Jellyfin Mobile app and Jellyfin Media Player). For browsers, use Bopfin’s built-in web app or <a href="/airplay">Safari AirPlay</a>.</p>`,
    },
    { id: 'features', title: 'What syncs and plays',
      body: `<ul><li><strong>Browsing &amp; discovery:</strong> Libraries, Movies, TV Shows, Seasons, Episodes, Continue Watching (Resume), Next Up, Latest, Artists, Albums, Tracks, Playlists, Genres and unified Search.</li>
        <li><strong>Playback:</strong> Direct Play with HTTP byte ranges, device-profile negotiation, on-demand HLS video transcoding (MPEG-TS and fMP4 down to low mobile bitrates), audio HLS and progressive transcoding, plus WebVTT/SRT subtitles.</li>
        <li><strong>Two-way state sync:</strong> Resume positions, watched status, play counts and favorites stay in sync between Jellyfin apps and Bopfin’s web interface.</li></ul>
        <p>Compatibility is verified against the Jellyfin 10.11.11 OpenAPI contract, client SDKs and automated tests. If you hit an app-specific quirk on a physical device, please open an issue on ${external(repo, 'GitHub')}.</p>`,
    },
    { id: 'security', title: 'Security & reverse proxies',
      body: `<p>The compatibility layer shares Bopfin’s Argon2id password verification, login rate limiting and per-user isolation. <code>/Users/Public</code> is always empty, image URLs require either authentication or a secret-derived tag, and query-string <code>api_key</code> tokens are accepted only on read-only <code>GET</code>/<code>HEAD</code> requests.</p>
        <p>Bopfin redacts <code>api_key</code> and <code>token</code> query values in its own logs. If you place a reverse proxy in front of Bopfin, use HTTPS and strip query strings from proxy access logs.</p>`,
    },
  ],
};

export const airplay: Guide = {
  path: '/airplay', label: 'AirPlay & Apple TV', icon: icons.airplay,
  title: 'AirPlay <em>&amp; Apple TV</em>',
  intro: 'Cast movies and shows from Safari on iPhone, iPad or Mac straight to Apple TV or an AirPlay receiver.',
  sections: [
    { id: 'cast', title: 'Cast from Safari',
      body: `<p>Open Bopfin in <strong>Safari</strong> on iPhone, iPad or Mac and start any movie or episode. Whenever an AirPlay receiver is available on your network, the <strong>AirPlay</strong> button appears in the Cinema player controls next to Full Screen.</p>
        <p>Tap or click it to choose your Apple TV or AirPlay-compatible TV. Bopfin switches AirPlay-capable WebKit browsers to native HLS automatically so both Direct Play and server-transcoded streams can hand off cleanly to the receiver. Prefer a native Apple TV app instead? Connect Swiftfin or Infuse via <a href="/clients">Jellyfin Apps</a>.</p>
        <p>Other browsers (Chrome, Firefox and Edge) continue using <code>hls.js</code>.</p>`,
    },
    { id: 'network', title: 'Network & Tailscale requirements',
      body: `<p>An Apple TV fetches the video stream directly from your Bopfin server rather than through Safari. Because of that, the TV must be able to reach the exact address you opened Bopfin at and trust its TLS certificate:</p>
        <ul><li><strong>On home Wi-Fi:</strong> open Bopfin using your server’s LAN address (for example <code>http://192.168.1.50:8096</code> or a local hostname), not <code>localhost</code> or <code>127.0.0.1</code>.</li>
        <li><strong>Over Tailscale:</strong> install the Tailscale app on Apple TV (tvOS 17+) and sign into the same tailnet, or open your LAN address while at home.</li></ul>`,
    },
    { id: 'security', title: 'Temporary receiver links & subtitles',
      body: `<p>Receivers do not share Safari’s session cookie. Instead, Bopfin creates a scoped temporary link under <a href="/api#streams"><code>/api/v1/stream/airplay/</code></a> for the single video or HLS session you are watching. Your session token never appears in a URL.</p>
        <ul><li>Each link expires after <strong>2 hours</strong> without use, after <strong>12 hours</strong> at most, when you close the player, or immediately when you sign out.</li>
        <li>Anyone with an active receiver URL can play that one stream until it expires. Use HTTPS and avoid logging <code>/api/v1/stream/airplay/</code> tokens in reverse-proxy access logs (Bopfin redacts them in its own logs).</li>
        <li><strong>Subtitles:</strong> Bopfin’s styled subtitle overlay stays on your Safari screen during AirPlay because WebKit does not forward DOM overlays to the receiver.</li></ul>`,
    },
  ],
};

export const hardware: Guide = {
  path: '/hardware-transcoding', label: 'Hardware Transcoding', icon: icons.chip,
  title: 'Hardware <em>transcoding</em>',
  intro: 'Let your GPU handle video conversion when a browser can’t play the original file.',
  sections: [
    { id: 'drivers', title: 'Choose a hardware encoder',
      body: `<p>In <strong>Settings → Server → Transcoding</strong>, start with <strong>Auto</strong>. Bopfin tests a real H.264 encode with each available backend until one works. Restart the server after installing drivers.</p>
        <h3>AMD Radeon · VA-API</h3><p>On Ubuntu, including GMKtec mini PCs with a Ryzen processor and Radeon 680M graphics, install Mesa’s VA-API drivers.</p>
        ${command('sudo apt update\nsudo apt install -y ffmpeg mesa-va-drivers vainfo')}
        <h3>Intel Quick Sync · QSV</h3><p>For Intel N100 and N150 systems, install the Intel media driver and an FFmpeg build with <code>h264_qsv</code>. VA-API is another option on Linux.</p>
        ${command('sudo apt update\nsudo apt install -y ffmpeg intel-media-va-driver-non-free vainfo')}
        <h3>NVIDIA · NVENC</h3><p>Install the NVIDIA driver and FFmpeg with <code>h264_nvenc</code>. In Docker, use the NVIDIA Container Toolkit and expose the GPU and video driver capabilities to the container.</p>
        ${command('nvidia-smi\nffmpeg -hide_banner -encoders | grep h264_nvenc')}
        <h3>Apple · VideoToolbox</h3><p>Run Bopfin natively on macOS with an FFmpeg build that includes VideoToolbox. With Homebrew, install and check the encoder here.</p>
        ${command('brew install ffmpeg\nffmpeg -hide_banner -encoders | grep h264_videotoolbox')}`,
    },
    { id: 'vaapi', title: 'Check the Linux render device',
      body: `<p>Look for H.264 encoding entries such as <code>VAEntrypointEncSlice</code> in the output. Run the check as the account that runs Bopfin.</p>
        ${command('ls -l /dev/dri\nvainfo --display drm --device /dev/dri/renderD128')}
        <p>If access fails, check membership in the device’s <code>render</code> or <code>video</code> group. To select another GPU for VA-API, set <code>BOPFIN_VAAPI_DEVICE</code> in the server environment before startup.</p>
        ${command('export BOPFIN_VAAPI_DEVICE=/dev/dri/renderD129')}`,
    },
    { id: 'docker-gpu', title: 'Pass the GPU through Docker',
      body: `<p>For Intel or AMD on Linux, merge these keys into the <code>bopfin</code> service in <a href="/#docker">compose.yaml</a>. Docker needs the numeric host group ID (GID) that owns the render device. Group names and numbers can differ inside the container.</p>
        ${command('devices:\n  - /dev/dri:/dev/dri\ngroup_add: ["${BOPFIN_RENDER_GID}"]\nenvironment:\n  BOPFIN_VAAPI_DEVICE: "${BOPFIN_VAAPI_DEVICE}"')}
        <p>Save the device and its GID in an empty project’s <code>.env</code> file. If these keys already exist, update them instead of appending.</p>
        ${command(`device=/dev/dri/renderD128
echo "BOPFIN_VAAPI_DEVICE=$device" >> .env
echo "BOPFIN_RENDER_GID=$(stat -c %g "$device")" >> .env
docker compose up -d
docker compose exec bopfin vainfo --display drm --device "$device"`)}`,
    },
    { id: 'verify', title: 'Verify playback',
      body: `${command(status)}
        <p>Check that <code>ffmpeg_available</code> is true and <code>hw_accel</code> shows your encoder. During startup, <code>none</code> can mean detection is still running. If it persists with FFmpeg available, Bopfin uses software encoding. Check the FFmpeg path, drivers and permissions if you expected a GPU.</p>
        <p>Try an <code>.avi</code>, <code>.ogm</code> or HEVC <code>.mkv</code>. The player automatically switches to HLS for incompatible formats. Bopfin can remux compatible streams without re-encoding video. Supported files use Direct Play, so an idle GPU can be normal.</p>`,
    },
  ],
};

export const migration: Guide = {
  path: '/migration', label: 'Migration', icon: icons.compare, title: 'Migrate from <em>Jellyfin &amp; Emby</em>',
  intro: 'Test Bopfin alongside your current server using the same media folders and a separate database.',
  steps: true,
  sections: [
    { id: 'trial', title: 'Run a side-by-side test',
      body: `<p>Keep your current server on port <code>8096</code>. In a new folder, save this as <code>compose.yaml</code> and replace <code>/path/to/media</code> with your existing media root. The read-only mount protects your files.</p>
        ${command(compose(8097))}
        ${command('docker compose up -d --build')}
        <p>Visit ${external('http://localhost:8097','localhost:8097')}. Create a new admin account and add your libraries using container paths such as <code>/media/tv</code>. Keep your old server’s configuration and database separate.</p>`,
    },
    { id: 'sidecars', title: 'Check what the scanner found',
      body: `<ul><li><strong>Metadata</strong> · Bopfin automatically reads local <code>.nfo</code> files alongside movies, shows and episodes.</li>
        <li><strong>Artwork</strong> · Keep <code>poster.jpg</code> and <code>fanart.jpg</code> in the title folder and <code>folder.jpg</code> in album folders.</li>
        <li><strong>Subtitles</strong> · Keep sidecar <code>.srt</code>, <code>.vtt</code> and <code>.ass</code> files beside each video with matching names, such as <code>Arrival.mkv</code> and <code>Arrival.en.srt</code>.</li></ul>
        <p>If an item is missing, check permissions and exclusions. A <code>.nomedia</code> file hides the entire folder tree. An empty <code>.ignore</code> also hides the folder’s contents. Otherwise, Bopfin reads case-insensitive gitignore-style patterns, with nested rules taking precedence.</p>`,
    },
    { id: 'switch', title: 'Switch back to port 8096',
      body: `<p>Compare counts, test subtitles and play a few albums. The scan uses your media files. Accounts, playlists and watch history from the old database stay with the original server.</p>
        <p>Back up the old server and stop it. In the same Compose project, replace <code>127.0.0.1:8097:8096</code> with <code>127.0.0.1:8096:8096</code> and keep the volume unchanged.</p>
        ${command('docker compose up -d')}
        <p>Check ${local} before removing Jellyfin or Emby. To roll back, stop Bopfin and restart your previous server.</p>`,
    },
  ],
};

export const music: Guide = {
  path: '/music-shuffle', label: 'Shuffle & Playlists', icon: icons.music,
  title: 'Music shuffle <em>&amp; playlists</em>',
  intro: 'Shuffle every matching track, focus on a genre or build a playlist by hand.',
  sections: [
    { id: 'shuffle', title: 'Shuffle your entire library',
      body: `<p>Open <strong>Music</strong>, clear any filters, pick a mode and choose <strong>Shuffle Entire Library</strong>. Bopfin builds one queue from every matching track ID, including tracks beyond the page you can see.</p>
        <h3>Smart Shuffle · <code>smart</code></h3><p>Artist-spaced shuffle spreads songs by the same artist across the queue. This reduces consecutive repeats, though they can still happen if one artist dominates your collection.</p>
        <h3>Pure Random · <code>uniform</code></h3><p>Fisher–Yates shuffles the complete set. Bopfin picks a random seed unless an API client supplies one. Each track appears once per cycle. Two songs by the same artist can land together.</p>`,
    },
    { id: 'playlists', title: 'Make a playlist',
      body: `<p>Go to <strong>Music → Playlists → New playlist</strong>, enter a name and select <strong>Create playlist</strong>. Open a track’s menu and choose your list under <strong>Add to playlist</strong>. Return to Playlists to play or shuffle just those tracks.</p>`,
    },
    { id: 'quality', title: 'Choose your streaming quality',
      body: `<p>In the player’s <strong>Audio quality</strong> menu, choose Original for lossless FLAC or ALAC Direct Play on compatible devices. For slower connections, FFmpeg converts the stream on the fly to Opus at 128 or 192 kbps or AAC at 192 kbps. Your source files stay untouched.</p>
        <p>On supported browsers, Media Session shows artwork and track information on your lock screen. Use your keyboard or headphones to pause, resume or skip tracks.</p>`,
    },
    { id: 'sessions', title: 'Continue a shuffle over the API',
      body: `<p>Set the shell variable <code>SESSION_TOKEN</code> to your <a href="/api#auth">session token</a>. This example requests the first 100 lossless tracks from a smart shuffle.</p>
        ${command(String.raw`curl -fsS http://127.0.0.1:8096/api/v1/music/shuffle \
  -H "Authorization: Bearer $SESSION_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"mode":"smart","lossless_only":true,"limit":100}'`)}
        <p>Use the returned <code>session_id</code> and <code>next_offset</code> with <code>GET /api/v1/music/shuffle/:session_id?offset=100&amp;limit=100</code>. Stop when <code>exhausted</code> is true. Starting another shuffle creates a new queue.</p>`,
    },
  ],
};
