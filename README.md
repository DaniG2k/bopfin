<div align="center">
  <img src="site/public/bopfin-shark.png" alt="Bopfin Logo" width="96" height="96" />
  <h1>Bopfin</h1>
  <p><strong>Bopfin — Your movies & music, light as air.</strong></p>
  <p>Self-hosted movies, TV and music in one 18.8 MB Rust binary.</p>

  <p>
    <a href="https://github.com/DaniG2k/bopfin/actions/workflows/ci.yml"><img src="https://github.com/DaniG2k/bopfin/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/DaniG2k/bopfin/releases"><img src="https://img.shields.io/github/v/release/DaniG2k/bopfin?color=e11d48&label=release" alt="Release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-e11d48.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/rust-1.90%2B-orange.svg" alt="Rust 1.90+" />
    <img src="https://img.shields.io/badge/port-8096-18181b.svg" alt="Default port 8096" />
  </p>
</div>

---

**Bopfin** is a free, MIT-licensed media server. Point it at your folders to browse movies and TV shows, pick up where you left off or shuffle your whole music library. The Rust binary includes the web app and fonts. SQLite keeps your library, accounts and playlists on your server.

[Quick Start](https://docs.bopfin.com/) · [Interactive showcase](https://bopfin.com/showcase) · [API and CLI](https://docs.bopfin.com/api)

## Measured performance

We scanned the same 10,000 tagged MP3 files in isolated Docker containers on an AMD Ryzen 5 PRO 6650H (12 threads, Ubuntu Linux). Remote metadata was disabled on all three servers. These results describe that test setup. A typical Bopfin install enables online artwork and metadata by default.

| Measurement | Bopfin 0.1.0 | Emby 4.10.3.0 | Jellyfin (latest at test time) |
| :--- | ---: | ---: | ---: |
| Scan 10,000 tracks | **0.85 s** | 123.6 s | 260.0 s |
| Fresh idle RAM | **5.8 MiB** | 110.8 MiB | 158.9 MiB |
| Idle RAM after scan | **34.3 MiB** | 225.3 MiB | 329.8 MiB |
| Shuffle 10,000 tracks (Smart Shuffle in Bopfin) | **6.5 ms** | 49.4 ms | 155.8 ms |
| Cold start | **212 ms** | 1,187 ms | 3,068 ms |
| Server install | **18.8 MB** | 184.8 MB | 239.3 MB |
| Docker image | **832 MB** | 1.35 GB | 2.49 GB |

The Bopfin image includes FFmpeg and VA-API support. For a native install, add FFmpeg and ffprobe for transcoding, stream inspection, embedded subtitle extraction and thumbnails.

## Key features

- **Music and playlists.** Smart Shuffle spreads songs by the same artist across the queue to reduce repeats. Pure Random uses Fisher–Yates. Both include every matching track once per cycle, even beyond the visible page. Filter by library, genre, artist, album, playlist, lossless audio or favorites.
- **Cinema.** Resume a movie, continue to the next episode, save favorites and watch with embedded or sidecar subtitles. Compatible files stream directly with HTTP byte ranges. Bopfin can remux compatible video or use FFmpeg for HLS with VA-API, Intel QSV, NVIDIA NVENC, Apple VideoToolbox or software encoding.
- **Automatic artwork and metadata.** Local `.nfo` files and sidecar artwork take priority. Without an API key, TVMaze supplies show posters, backdrops, synopses, episode titles and stills. Movie lookups use IMDb, Wikipedia and AniList. An optional TMDB key takes priority among online providers.
- **Server backgrounds.** In **Settings → Appearance**, admins can pick `ridge`, `signal`, `dunes`, `tides` or `afterglow`, or upload a JPEG, PNG or WebP up to 8 MiB. The active background also appears on the sign-in screen.
- **Local storage.** Bopfin reads tags with `lofty` and uses SQLite with WAL and FTS5 search. You can reuse Jellyfin or Emby media folders and sidecars. Accounts, history and playlists stay in the original database. See the [migration guide](https://docs.bopfin.com/migration).
- **Optional [Supporter Keys](https://bopfin.com/support).** A one-time contribution adds an Individual or Server Supporter badge in **Settings → Support**. The server verifies the Ed25519 signature offline. Every feature is free with or without a key.

In **Settings → Server → Metadata**, switch **Automatic posters & metadata** off to disable keyless lookups. For local-only scans, also leave the TMDB key unset. `--online-metadata` or `BOPFIN_ONLINE_METADATA` overrides the saved toggle. To retry lookups for existing titles, choose **Settings → Libraries → Refresh posters & metadata**.

---

## Quick install

### Linux and macOS

The installer checks release archives against `SHA256SUMS` before extraction and installs `/usr/local/bin/bopfin` by default. On Linux with systemd it starts a service on **all interfaces**. Complete setup on a trusted network or [configure the loopback override](https://docs.bopfin.com/tailscale#loopback) before installation.

```sh
curl -fsSL https://bopfin.com/install.sh | sh
```

If a prebuilt archive is unavailable, the installer can build from source with Rust and Bun. From a checkout, run `./install.sh --help` for options including `--ssh user@host` for remote installation and `--port` for the systemd service.

On macOS or without systemd, start Bopfin from the directory where you want to keep its data.

```sh
bopfin serve --bind 127.0.0.1:8096
```

Open [localhost:8096](http://localhost:8096) on the server. The first person to finish setup becomes the administrator. Add your media folders, then start the scan.

### Docker Compose

The included [Compose file](docker-compose.yml) publishes `127.0.0.1:8096`, mounts your media read-only at `/media` and keeps the database and artwork in a named volume. On Linux with a GPU, set `BOPFIN_RENDER_GID` to the render device’s group ID. On systems without `/dev/dri`, remove `devices` and `group_add` before starting or use the [portable Compose example](https://docs.bopfin.com/#docker).

```sh
git clone https://github.com/DaniG2k/bopfin.git
cd bopfin
BOPFIN_MEDIA_DIR=/path/to/media docker compose up -d --build
```

Open [localhost:8096](http://localhost:8096) and use paths inside the container, such as `/media/movies`.

### Build from source

With Git, Rust 1.90+ and Bun installed, run the installer from a checkout. These options skip the systemd service and install under your home directory.

```sh
git clone https://github.com/DaniG2k/bopfin.git
cd bopfin
./install.sh --from-source --prefix "$HOME/.local" --no-systemd
"$HOME/.local/bin/bopfin" serve --bind 127.0.0.1:8096
```

See [Quick Start](https://docs.bopfin.com/) for Windows and [hardware transcoding](https://docs.bopfin.com/hardware-transcoding) for GPU drivers, FFmpeg and render device permissions.

### Check hardware acceleration on Ubuntu

For Intel or AMD systems, install FFmpeg and the appropriate VA-API driver, then check the render device.

```sh
sudo apt update
sudo apt install -y ffmpeg vainfo
# Choose the driver for your GPU
sudo apt install -y mesa-va-drivers                  # AMD
sudo apt install -y intel-media-va-driver-non-free   # Intel
vainfo --display drm --device /dev/dri/renderD128
```

The Linux installer adds the service user to the `render` and `video` groups when they exist. After installing drivers, restart the service and check detection.

```sh
sudo systemctl restart bopfin
systemctl status bopfin
curl -fsS http://127.0.0.1:8096/api/v1/system/status
journalctl -u bopfin -f
```

Check `ffmpeg_available` and `hw_accel`. Automatic detection tests an H.264 encode and may briefly report `none` during startup. Direct Play bypasses the encoder.

## Network access

- The native server defaults to `0.0.0.0:8096`. Keep it on loopback for local access or use a reverse proxy with HTTPS. The [Tailscale guide](https://docs.bopfin.com/tailscale) covers private remote access.
- `--trusted-proxies` or `BOPFIN_TRUSTED_PROXIES` lists the proxy IPs and CIDRs trusted to supply `X-Forwarded-For` for sign-in throttling. The default is `127.0.0.0/8,::1`. In Docker, add only the proxy address or network as seen by the container.
- AirPlay receivers fetch video straight from the server, so an Apple TV needs network access to the address you opened Bopfin at. Their temporary URLs work without signing in: serve them over HTTPS and keep `/api/v1/stream/airplay/` out of your reverse proxy’s access logs. See [reverse proxies](https://docs.bopfin.com/api#proxy).
- Bopfin uses Argon2id for passwords and rejects cross-origin cookie-authenticated changes using `Sec-Fetch-Site` or, when absent, `Origin` against `Host`. HTTP/1 clients have 10 seconds to send request headers.

---

## Architecture

```mermaid
flowchart LR
    Client["Browser or API client"] -->|HTTP :8096| Bopfin

    subgraph Bopfin["Rust binary (18.8 MB)"]
        WebUI["Embedded Web UI<br/>(React + Vite)"]
        API["Axum REST API v1<br/>Argon2id • HttpOnly Sessions"]
        Shuffle["Global Shuffle Engine<br/>Uniform & Smart Artist-Spaced"]
        Scanner["Parallel Media Scanner<br/>lofty • .nfo • .srt"]
        DB[("SQLite WAL + FTS5<br/>Zero External DBs")]
        Stream["Direct Play (HTTP 206)<br/>& HLS Pipeline"]

        API --> DB
        API --> Shuffle --> DB
        Scanner --> DB
        API --> Stream
    end

    Stream -->|Transcoding| FFmpeg["FFmpeg<br/>VAAPI / QSV / NVENC / VideoToolbox"]
    Scanner -->|Read-Only| Media[("/media/movies<br/>/media/tv<br/>/media/music")]
    Stream -->|Read-Only| Media
```

---

## REST API v1 Highlights

The API uses `/api/v1`. Status, the active custom background, setup and login are public. So are temporary AirPlay links, which carry their own credential in the URL. Other routes require an `HttpOnly`, `SameSite=Lax` session cookie (`bopfin_session`) or `Authorization: Bearer <token>`. See the [API contract](docs/API_CONTRACT.md) and [route reference](https://docs.bopfin.com/api).

Native Jellyfin apps can connect to the same address with a Bopfin account, through a [compatible subset](docs/API_CONTRACT.md#7-jellyfin-compatibility) of Jellyfin's 10.11 API, including HLS for video and for music. It was checked against the source code of Jellyfin for Android TV 0.20.3, Finamp 1.0.2 and Swiftfin 1.4, but not yet with the apps on real devices.

| Method | Path under `/api/v1` | Purpose |
| :--- | :--- | :--- |
| GET | `/system/status` | Version, counts, hardware, background and `supporter_tier` |
| POST | `/setup`, `/auth/login` | Create the first admin or start a session |
| POST | `/libraries/scan` | Scan all libraries or one `library_id`. Send `{"refresh_metadata": true}` to retry metadata lookups |
| GET, PATCH | `/settings` | Read or update server settings including `online_metadata`. GET also reports `supporter` |
| GET, PUT, DELETE | `/settings/backdrop` | Preview, upload or remove a custom background as admin |
| GET | `/system/backdrop` | Serve the active custom background |
| PUT, DELETE | `/settings/supporter` | Activate a key with `{"key":"BOPFIN-SUP-…"}` or remove it as admin |
| GET | `/cinema/home`, `/stream/video/:id` | Browse cinema rows or stream a video directly |
| POST | `/stream/hls/:id/start` | Start an HLS session |
| POST | `/music/shuffle` | Create a `smart` or `uniform` shuffle |
| GET | `/music/shuffle/:session_id` | Continue the queue with `offset` and `limit` |
| GET | `/stream/audio/:id` | Play the original or request Opus or AAC |
| GET | `/search?q=…`, `/art/:kind/:id` | Search the library or retrieve cached artwork |

---

## Development Setup

The repository pins toolchain versions via [`mise.toml`](mise.toml) (Rust `1.100.0`, Bun `1.4.5`, Node `26.14.0`).

```sh
# 1. Install pinned toolchains (optional if rustc + bun are already installed)
mise install

# 2. Build the embedded web frontend
(cd web && bun install && bun run build)

# 3. Run the Rust media server
cargo run -p bopfin-server --bin bopfin -- serve --bind 127.0.0.1:8096

# 4. Start each site in its own terminal from the repository root
(cd site && bun install && bun run dev)
(cd docs-site && bun install && bun run dev)
```

### Repository Layout

```text
.
├── server/              # Rust media server (Axum, rusqlite, lofty, FFmpeg HLS)
├── web/                 # Embedded React + TypeScript + Tailwind web UI
├── site/                # Marketing site, installers and Supporter Key function
├── docs-site/           # Guides and API reference
├── docs/API_CONTRACT.md # Shared REST API v1 specification
├── install.sh           # POSIX sh installer with mandatory SHA256SUMS check
├── Dockerfile           # Multi-stage Bun + Rust + debian-slim VAAPI image
├── docker-compose.yml   # Loopback port mapping and Linux /dev/dri passthrough
└── .github/workflows/   # CI, cross-platform Releases, and Cloudflare Pages deploy
```

---

## Contributing & Security

- Contributions are welcome! Read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request.
- Found a security vulnerability? Please follow [`SECURITY.md`](SECURITY.md) for responsible private disclosure.
- Release history is tracked in [`CHANGELOG.md`](CHANGELOG.md).

## License

Bopfin is released under the [MIT License](LICENSE). Copyright © 2026 Daniele and Bopfin Contributors.
