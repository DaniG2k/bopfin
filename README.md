<div align="center">
  <img src="site/public/bopfin-shark.png" alt="Bopfin Logo" width="96" height="96" />
  <h1>Bopfin</h1>
  <p><strong>Bopfin — Your movies & music, light as air.</strong></p>
  <p>Netflix-grade cinema. True library-wide music shuffle. One 15MB MIT-licensed Rust binary.</p>

  <p>
    <a href="https://github.com/DaniG2k/bopfin/actions/workflows/ci.yml"><img src="https://github.com/DaniG2k/bopfin/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/DaniG2k/bopfin/releases"><img src="https://img.shields.io/github/v/release/DaniG2k/bopfin?color=e11d48&label=release" alt="Release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-e11d48.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/rust-1.90%2B-orange.svg" alt="Rust 1.90+" />
    <img src="https://img.shields.io/badge/port-8096-18181b.svg" alt="Drop-in Port 8096" />
  </p>
</div>

---

**Bopfin** is an ultra-fast, self-hosted media server written in Rust for movies, TV shows, and large audiophile music collections. It ships as a **single ~15 MB binary** with an embedded dark-cinema web UI, uses **~20 MB of idle RAM**, requires zero external databases, and serves on port `8096` as a drop-in replacement for Jellyfin.

## Why Bopfin?

| Capability | Bopfin (Rust) | Jellyfin (.NET) |
| :--- | :--- | :--- |
| **Architecture** | Single ~15 MB Rust binary with embedded web UI | .NET runtime + hundreds of assemblies |
| **Idle Memory** | **~20 MB RAM** | 500 MB – 2 GB RAM |
| **Music Shuffle** | **True 100% library-wide** Uniform & Smart Artist-Spaced deck | Page-only shuffle biased to first loaded page |
| **Web Experience** | Built-in Netflix-grade Cinema + persistent audiophile player | Dated multi-theme UI requiring CSS hacks |
| **Audio Scanning** | Pure-Rust `lofty` tagger (thousands of tracks/sec) | External `ffprobe` spawned per track |
| **Database & Search** | Embedded SQLite WAL + FTS5 instant search | EF Core SQLite with slow `LIKE` queries |
| **Migration** | Drop-in on port `8096`; reads `.nfo`, `poster.jpg`, `fanart.jpg`, `.srt` | Requires plugins & full metadata re-scrape |
| **License** | **MIT** | GPLv2 |

## Key Features

- **True Library-Wide Music Shuffle (`POST /api/v1/music/shuffle`)**:
  - `uniform`: Cryptographically seeded Fisher-Yates across 100% of matching tracks with zero duplicates across the full cycle.
  - `smart`: Artist-spaced Fisher-Yates that distributes tracks from the same artist evenly across the entire global deck so you never hear back-to-back artist repeats.
  - Filter by library, genre, artist, album, playlist, `lossless_only`, or `favorites_only`, with paginated continuation (`GET /api/v1/music/shuffle/:session_id`).
- **Netflix-Grade Cinema & Instant Continue Watching**:
  - Hero backdrops, resume progress bars, next-episode queueing, favorites, embedded & sidecar `.srt` → WebVTT subtitles, and byte-range Direct Play (`206 Partial Content`).
- **Hardware Transcoding & Zero-Copy Remuxing**:
  - Auto-detects **Intel QSV / VAAPI** (ideal for GMKtec N100/N150 & Ryzen mini-PCs), **NVIDIA NVENC**, and **Apple VideoToolbox**, falling back cleanly to Direct Play or lossless remuxing whenever the client supports the stream.
- **Drop-In Jellyfin Migration**:
  - Point Bopfin at your existing `/media/movies`, `/media/tv`, and `/media/music` folders. Bopfin reads existing `.nfo`, `poster.jpg`, `fanart.jpg`, and sidecar `.srt` files read-only without renaming or altering a single media file.
- **Zero External Dependencies**:
  - Embedded SQLite (WAL mode + FTS5 full-text search) and pure-Rust `lofty` audio tagging. No Postgres, no Redis, no JVM or .NET runtime.
- **Security-First by Default**:
  - Argon2id password hashing, `HttpOnly` `SameSite=Lax` `bopfin_session` cookies + Bearer tokens, canonicalized library path sandboxing, and a hardened `systemd` unit (`ProtectSystem=strict`, `NoNewPrivileges=yes`).

---

## Quick Install

### Option 1: Official Verified Installer (Ubuntu / Linux / macOS)

The official installer detects your OS/architecture, **verifies the release tarball against `SHA256SUMS`** (never blind execution), installs `/usr/local/bin/bopfin`, and provisions a hardened `bopfin.service` systemd unit on Linux with `render` & `video` groups for hardware transcoding:

```sh
curl -fsSL https://raw.githubusercontent.com/DaniG2k/bopfin/main/install.sh | sh
```

Useful installer options:

```sh
# Build from source (requires Rust & Bun)
./install.sh --from-source

# Custom prefix or port without systemd
./install.sh --prefix "$HOME/.local" --port 8096 --no-systemd

# Deploy remotely over SSH to a home server / GMKtec mini-PC
./install.sh --ssh ubuntu@192.168.1.50
```

### Option 2: Docker Compose

```sh
curl -fsSLO https://raw.githubusercontent.com/DaniG2k/bopfin/main/docker-compose.yml
BOPFIN_MEDIA_DIR=/path/to/media docker compose up -d
```

The included [`docker-compose.yml`](docker-compose.yml) automatically mounts `/dev/dri:/dev/dri` for Intel/AMD VAAPI hardware transcoding, mounts `/media` read-only, persists SQLite data in a named volume, and exposes port `8096`.

### Option 3: Build from Source

```sh
git clone https://github.com/DaniG2k/bopfin.git
cd bopfin
./install.sh --from-source
```

Then open **`http://localhost:8096`** in your browser to complete the 30-second first-run setup (`POST /api/v1/setup`).

---

## Ubuntu & Mini-PC Hardware Acceleration Guide (GMKtec N100 / N150 / Ryzen)

Bopfin shines on silent, low-power mini-PCs running Ubuntu 24.04 LTS:

1. **Install Bopfin & hardened systemd unit:**
   ```sh
   curl -fsSL https://raw.githubusercontent.com/DaniG2k/bopfin/main/install.sh | sh
   ```

2. **Install FFmpeg and Intel/AMD VA-API drivers:**
   ```sh
   sudo apt update
   sudo apt install -y ffmpeg intel-media-va-driver-non-free mesa-va-drivers vainfo
   vainfo
   ```
   Verify `/dev/dri/renderD128` lists H.264 / HEVC / AV1 entrypoints. The installer automatically adds the `bopfin` service user to the `render` and `video` groups.

3. **Check service health & detected accelerator:**
   ```sh
   sudo systemctl status bopfin
   curl -s http://localhost:8096/api/v1/system/status
   ```
   Look for `"hw_accel": "vaapi"` and `"ffmpeg_available": true`.

4. **Private HTTPS access anywhere with Tailscale (no router port forwarding):**
   ```sh
   sudo tailscale serve --bg 8096
   ```

5. **Inspect live logs:**
   ```sh
   journalctl -u bopfin -f
   ```

---

## Architecture

```mermaid
flowchart LR
    Client["Browser / TV / Mobile Client"] -->|HTTP/HTTPS :8096| Bopfin

    subgraph Bopfin["Single Static Rust Binary (~15 MB)"]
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

    Stream -->|Hardware Accel| FFmpeg["FFmpeg<br/>VAAPI / QSV / NVENC / VideoToolbox"]
    Scanner -->|Read-Only| Media[("/media/movies<br/>/media/tv<br/>/media/music")]
    Stream -->|Read-Only| Media
```

---

## REST API v1 Highlights

All endpoints are served under `/api/v1` with `HttpOnly` `SameSite=Lax` cookie (`bopfin_session`) or `Authorization: Bearer <token>`. See the full specification in [`docs/API_CONTRACT.md`](docs/API_CONTRACT.md).

| Area | Endpoint | Purpose |
| :--- | :--- | :--- |
| **System** | `GET /api/v1/system/status` | Server version, counts, `hw_accel`, and `ffmpeg_available` |
| **Setup & Auth** | `POST /api/v1/setup` · `POST /api/v1/auth/login` | First-run onboarding & Argon2id session authentication |
| **Libraries** | `GET /api/v1/libraries` · `POST /api/v1/libraries/scan` | Manage & scan Movies, TV, and Music libraries |
| **Cinema** | `GET /api/v1/cinema/home` · `PUT /api/v1/media/:id/progress` | Hero showcase, Continue Watching, movies, shows & progress |
| **Video Stream** | `GET /api/v1/stream/video/:id` · `POST /api/v1/stream/hls/:id/start` | HTTP 206 Direct Play, hardware HLS transcoding & WebVTT subtitles |
| **Music Shuffle** | `POST /api/v1/music/shuffle` · `GET /api/v1/music/shuffle/:session_id` | True 100% library-wide `uniform` & `smart` artist-spaced shuffle |
| **Audio Stream** | `GET /api/v1/stream/audio/:id?transcode=none\|opus\|aac` | Bit-exact FLAC/ALAC direct stream or on-the-fly Opus/AAC |
| **Search & Art** | `GET /api/v1/search?q=...` · `GET /api/v1/art/:kind/:id` | Sub-millisecond SQLite FTS5 search & ETag-cached artwork |

---

## Development Setup

The repository pins toolchain versions via [`mise.toml`](mise.toml) (Rust `1.100.0`, Bun `1.4.5`, Node `26.14.0`).

```sh
# 1. Install pinned toolchains (optional if rustc + bun are already installed)
mise install

# 2. Build the embedded web frontend
cd web && bun install && bun run build && cd ..

# 3. Run the Rust media server
cd server && cargo run

# 4. Run the marketing & installer site locally (Cloudflare Pages)
cd site && bun install && bun run dev
```

### Repository Layout

```text
.
├── server/              # Rust media server (Axum, rusqlite, lofty, FFmpeg HLS)
├── web/                 # Embedded React + TypeScript + Tailwind web UI
├── site/                # Static Cloudflare Pages marketing & docs website
├── docs/API_CONTRACT.md # Shared REST API v1 specification
├── install.sh           # POSIX sh installer with mandatory SHA256SUMS check
├── Dockerfile           # Multi-stage Bun + Rust + debian-slim VAAPI image
├── docker-compose.yml   # Ready-to-run Compose with /dev/dri passthrough
└── .github/workflows/   # CI, cross-platform Releases, and Cloudflare Pages deploy
```

---

## Contributing & Security

- Contributions are welcome! Read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request.
- Found a security vulnerability? Please follow [`SECURITY.md`](SECURITY.md) for responsible private disclosure.
- Release history is tracked in [`CHANGELOG.md`](CHANGELOG.md).

## License

Bopfin is released under the [MIT License](LICENSE). Copyright © 2026 Daniele and Bopfin Contributors.
