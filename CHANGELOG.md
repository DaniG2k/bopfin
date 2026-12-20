# Changelog

All notable changes to **Bopfin Media Server** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-20

### Added
- **Rust Media Server (`server/`)**:
  - Single-binary Axum server listening on port `8096` with embedded web UI and zero external database dependencies (SQLite WAL + FTS5).
  - First-run onboarding (`POST /api/v1/setup`), Argon2id authentication, `HttpOnly` `SameSite=Lax` `bopfin_session` cookies, Bearer tokens, and admin/member RBAC.
  - Pure-Rust `lofty` audio scanner and drop-in Jellyfin/Kodi `.nfo`, `poster.jpg`, `fanart.jpg`, and sidecar `.srt` support.
  - **True Library-Wide Music Shuffle** (`POST /api/v1/music/shuffle`) supporting both `uniform` Fisher-Yates and `smart` artist-spaced global decks with paginated continuation.
  - HTTP `206 Partial Content` Direct Play, HLS hardware transcoding (`vaapi`, `qsv`, `nvenc`, `videotoolbox`), WebVTT subtitle extraction, and on-the-fly Opus/AAC audio streaming.
  - Unified SQLite FTS5 search (`GET /api/v1/search`) across movies, TV shows, tracks, albums, and artists.
- **Embedded Web UI (`web/`)**:
  - Dark obsidian + crimson Netflix-grade Cinema interface with Continue Watching, poster walls, and episode queueing.
  - Persistent audiophile music player with library-wide smart shuffle controls and playlist management.
- **Static Marketing & Installer Site (`site/`)**:
  - Cloudflare Pages static site built with Bun, Vite, TypeScript, and Tailwind CSS v4 (`site/wrangler.toml`, strict `_headers`, `_redirects`, SVG favicon & OG card).
  - Interactive Cinema / 25,000-track Live Shuffle Demo / 4K Hardware Transcoding showcase, Jellyfin comparison table, Bento feature grid, and Ubuntu/Mini-PC quickstart.
- **Installer, Docker & CI/CD**:
  - POSIX `sh` [`install.sh`](install.sh) with mandatory `SHA256SUMS` verification, `--from-source` fallback, `--ssh` remote deploy helper, and hardened `systemd` unit (`render`/`video` groups for VAAPI/QSV).
  - Multi-stage [`Dockerfile`](Dockerfile) and [`docker-compose.yml`](docker-compose.yml) with `/dev/dri` passthrough and healthchecks.
  - GitHub Actions workflows for CI (`.github/workflows/ci.yml`), multi-architecture Releases with `SHA256SUMS` (`.github/workflows/release.yml`), and Cloudflare Pages / GitHub Pages site deployment (`.github/workflows/site.yml`).

[Unreleased]: https://github.com/DaniG2k/bopfin/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/DaniG2k/bopfin/releases/tag/v0.1.0
