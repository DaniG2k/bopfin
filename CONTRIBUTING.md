# Contributing to Bopfin

Thank you for your interest in contributing to **Bopfin**! We welcome bug reports, documentation improvements, performance work, and feature pull requests.

## Prerequisites

Bopfin uses [`mise.toml`](mise.toml) to pin consistent toolchain versions across contributors:

- **Rust** (`1.90+`, pinned `1.100.0`) with `rustfmt` and `clippy`
- **Bun** (`1.4+`) for `web/` and `site/`
- **FFmpeg** (optional, required for HLS transcoding & subtitle extraction tests)

If you use `mise`, run `mise install` in the repository root.

## Repository Structure

| Path | Description |
| :--- | :--- |
| `server/` | Rust backend (`axum`, `rusqlite`, `lofty`, scanner, shuffle engine, streaming) |
| `web/` | Embedded web application compiled to `web/dist/` and bundled into the `bopfin` binary |
| `site/` | Static Cloudflare Pages landing & documentation website (`site/dist/`) |
| `docs/API_CONTRACT.md` | Authoritative REST API v1 contract shared between `server/` and `web/` |
| `install.sh` | POSIX `sh` installer script with SHA-256 verification and `systemd` provisioning |
| `Dockerfile` / `docker-compose.yml` | Multi-stage container build and Compose setup |

## Local Development Workflow

1. **Fork and clone** the repository, then create a feature branch:
   ```sh
   git checkout -b feat/short-description
   ```

2. **Respect the API Contract**:
   Any endpoint, payload, or status code change must update [`docs/API_CONTRACT.md`](docs/API_CONTRACT.md) alongside both `server/` and `web/`.

3. **Run all local checks before opening a PR**:
   ```sh
   # Web UI typecheck, tests & production build (must succeed before building server)
   (cd web && bun install && bun run typecheck && bun run test && bun run build)

   # Rust formatting, lints, and tests
   (cd server && cargo fmt --all -- --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test --all-targets)

   # Marketing site build (when editing site/)
   (cd site && bun install && bun run build)

   # Installer syntax validation (when editing install.sh)
   sh -n install.sh
   ```

## Engineering Guidelines

- **Performance & Memory**: Keep Bopfin lean. Avoid spawning external subprocesses in hot paths (audio metadata belongs in pure-Rust `lofty`; search belongs in SQLite FTS5).
- **Security**: Never bypass library path canonicalization/sandboxing, always use parameterized SQL queries, and never weaken authentication or cookie flags.
- **POSIX Portability**: `install.sh` must remain strictly POSIX `sh` compatible (`#!/usr/bin/env sh`, `set -eu`) — no bashisms.
- **Small, Focused PRs**: Keep pull requests scoped to one logical change with clear commit messages and tests covering new behavior or bug fixes.

## Pull Request Checklist

- [ ] Code builds cleanly and passes all checks in `.github/workflows/ci.yml`
- [ ] New or changed API endpoints are documented in `docs/API_CONTRACT.md`
- [ ] Tests cover new logic or reproduce fixed bugs
- [ ] User-facing changes are noted under `[Unreleased]` in `CHANGELOG.md`

## Code of Conduct

Be respectful, constructive, and welcoming. Harassment, discrimination, or abusive behavior will not be tolerated in issues, pull requests, or discussions.
