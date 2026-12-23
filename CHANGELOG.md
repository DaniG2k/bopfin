# Changelog

All notable changes to **Bopfin Media Server** are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and Bopfin uses
[Semantic Versioning](https://semver.org/). See the
[versioning and compatibility policy](docs/policy.md) for upgrade guarantees.

## [Unreleased]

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

[Unreleased]: https://github.com/DaniG2k/bopfin/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/DaniG2k/bopfin/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/DaniG2k/bopfin/releases/tag/v0.1.0
