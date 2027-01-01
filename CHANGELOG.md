# Changelog

All notable changes to **Bopfin Media Server** are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and Bopfin uses
[Semantic Versioning](https://semver.org/). See the
[versioning and compatibility policy](docs/policy.md) for upgrade guarantees.

## [Unreleased]

## [0.3.2] - 2027-01-01

### Added
- Admin-only permanent song deletion (`DELETE /api/v1/music/tracks/{id}`) with a confirmation modal from track menus, the queue drawer, and the desktop/mobile audio player bar. Unlinks the audio file from disk before updating SQLite, rejects symlinks and path traversal, preserves database records if the music library is mounted read-only, cleans up empty albums/artists/playlists/artwork, closes active Jellyfin streams, and advances the active playback queue cleanly.

## [0.3.1] - 2026-12-27

### Added
- Configurable Music pagination across Tracks, Albums, and Artists: defaults to 200 items per page with options for 500 or All (with a large-library performance notice), plus First / Previous / Next / Last page controls.

### Changed
- Toned down shuffle-centric copy on the Music and Home page headers so browsing albums, artists, and playlists sits front and center alongside shuffle.

## [0.3.0] - 2026-12-23

### Added
- Jellyfin API compatibility, for native Jellyfin apps such as Swiftfin, Jellyfin for Android TV and Finamp: signing in, browsing, search, direct play, HLS transcoding of video and music, subtitles, artwork, progress and favorites. It follows Jellyfin 10.11, works on the server's normal address and shares accounts, history and playlists with the web interface. Tested against the protocol and the source code of Jellyfin for Android TV 0.20.3, Finamp 1.0.2 and Swiftfin 1.4, not yet with the apps on real devices. See the [API contract](docs/API_CONTRACT.md#7-jellyfin-compatibility) and [Jellyfin Apps guide](https://docs.bopfin.com/clients).
- Rebuilt the interactive Movies & TV and Music live previews on `bopfin.com` to match Bopfin's real web interface with bespoke public-domain film artwork, modernist album sleeves, and the persistent audio player bar.

### Security
- Jellyfin credentials (`X-Emby-Token`, `?api_key=` and others) are only accepted by the compatibility API, in URLs only for `GET` and `HEAD`. They are removed from request logs.

## [0.2.0] - 2026-12-23

### Added
- AirPlay in the Cinema player on Safari (iPhone, iPad and Mac). WebKit browsers that support AirPlay now play HLS natively, because `hls.js` streams cannot be sent to an Apple TV. All other browsers keep using `hls.js`. Receivers get a temporary, credential-bearing link to one stream (`/api/v1/stream/airplay`) instead of the session cookie. It expires after 2 hours without use and after 12 hours in any case.
- Dedicated documentation site at `https://docs.bopfin.com` covering Quick Start, Tailscale private access, AirPlay & Apple TV, GPU hardware transcoding, Jellyfin/Emby migration, library-wide music shuffle, server settings, and REST API v1.
- Customizable server backgrounds in Settings → Appearance: five bundled pastel presets (`ridge`, `signal`, `dunes`, `tides`, `afterglow`) plus admin-only custom JPEG/PNG/WebP uploads (up to 8 MiB, streamed with ETag and sandbox CSP).
- Configurable `--trusted-proxies` / `BOPFIN_TRUSTED_PROXIES` CIDR allowlist for `X-Forwarded-For` behind Docker and reverse proxies.
- Zero-config online movie & TV artwork and metadata enrichment (TVMaze, IMDb, Wikipedia, AniList with optional TMDB priority), smarter FFmpeg `thumbnail=n=48` `-q:v 2` fallback frames, `online_metadata` Settings switch, and one-click **Refresh posters & metadata**.
- Offline Ed25519 **Bopfin Supporter Keys** (`PUT`/`DELETE /api/v1/settings/supporter`, `bopfin-keygen` CLI, and quiet Settings → Support UI with zero feature gating).
- New 3D-derived swimming Great White shark SVG logo synced across `bopfin.com`, `docs.bopfin.com`, and the embedded web UI.
- Real measured 3-way benchmarks (Bopfin vs Emby 4.10 vs Jellyfin on AMD Ryzen 5 PRO 6650H) and workspace-synced version badges on `bopfin.com` and `docs.bopfin.com`.

### Security
- Added `Sec-Fetch-Site` / `Origin` CSRF checks on cookie-authenticated mutations.
- Added 10-second HTTP header read timeout and 1,024 concurrent connection cap (`hyper-util`).
- Streamed backdrop responses instead of buffering uploads in memory; transactional artwork garbage collection and immediate cleanup of replaced/deleted backdrops.
- Fixed $O(N^2)$ NFO deduplication in `sable-metadata` and switched Argon2 throttling to owned permits.

## [0.1.0] - 2026-12-20

### Added
- **Rust Media Server (`server/` & `crates/`)**:
  - Single-binary Rust server listening on port `8096` with embedded web UI and zero external database dependencies (SQLite WAL + FTS5).
  - Ported Jellyfin naming, metadata, encoding, and core-extension compatibility test suites in Rust.
  - First-run onboarding (`POST /api/v1/setup`), Argon2id authentication, `HttpOnly` `SameSite=Lax` `bopfin_session` cookies, Bearer tokens, and admin/member RBAC.
  - Pure-Rust `lofty` audio scanner and drop-in Jellyfin/Kodi `.nfo`, `poster.jpg`, `fanart.jpg`, and sidecar `.srt` support.
  - **True Library-Wide Music Shuffle** (`POST /api/v1/music/shuffle`) supporting both `uniform` Fisher-Yates and `smart` artist-spaced global decks with paginated continuation and immutable reshuffle sessions.
  - HTTP `206 Partial Content` Direct Play, HLS hardware transcoding (`vaapi`, `qsv`, `nvenc`, `videotoolbox`), WebVTT subtitle extraction, and on-the-fly Opus/AAC audio streaming.
  - Unified SQLite FTS5 search (`GET /api/v1/search`) across movies, TV shows, tracks, albums, and artists.
- **Embedded Web UI (`web/`)**:
  - Airy light-pastel and dark dual-theme interface matching `bopfin.com` (`Fredoka`, `Nunito`, `JetBrains Mono`, gliding navigation pills, theater-black Cinema player, virtualized track tables, and persistent global audio bar).
- **Marketing & Installer Site (`site/`)**:
  - Cloudflare Pages site at `https://bopfin.com` with interactive Cinema & 25,000-track Music Shuffle demos, animated Jellyfin & Emby benchmark comparisons, and platform Quick Start guides.
- **Installer, Docker & CI/CD**:
  - POSIX `sh` [`install.sh`](install.sh) (`https://bopfin.com/install.sh`) with mandatory `SHA256SUMS` verification, `--from-source` fallback, `--ssh` remote deploy helper, and hardened `systemd` unit.
  - Multi-stage [`Dockerfile`](Dockerfile) and [`docker-compose.yml`](docker-compose.yml) with `/dev/dri` hardware transcoding passthrough.
  - GitHub Actions workflows for CI (`.github/workflows/ci.yml`), multi-architecture Releases with `SHA256SUMS` (`.github/workflows/release.yml`), and Cloudflare Pages deployments (`.github/workflows/site.yml`).

[Unreleased]: https://github.com/DaniG2k/bopfin/compare/v0.3.2...HEAD
[0.3.2]: https://github.com/DaniG2k/bopfin/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/DaniG2k/bopfin/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/DaniG2k/bopfin/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/DaniG2k/bopfin/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/DaniG2k/bopfin/releases/tag/v0.1.0
