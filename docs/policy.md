# Versioning and compatibility

## Versioning and stability

Bopfin follows [Semantic Versioning](https://semver.org/) using Git tags of the form
`vMAJOR.MINOR.PATCH` (and `vMAJOR.MINOR.PATCH-rc.N` for release candidates). The workspace
version in [`Cargo.toml`](../Cargo.toml) is the single source of truth for `bopfin --version`,
`/api/v1/system/status`, release artifacts, and Docker builds.

During `0.x`, minor releases (`0.1.0` → `0.2.0`) may introduce breaking changes while APIs,
defaults, and storage details settle. Patch releases (`0.1.1`) contain backward-compatible
bug and security fixes. Check the [changelog](../CHANGELOG.md) before upgrading.

Starting with `1.0.0`, Bopfin commits to strict Semantic Versioning for its external
interfaces: breaking changes require a major release, minor releases add backward-compatible
features, and patch releases contain backward-compatible fixes.

The policy covers these interfaces:

- **Configuration:** CLI flags (`bopfin serve ...`) and `BOPFIN_*` environment variables.
  Legacy `SABLE_*` aliases from before the rename remain supported through `0.x` and may be
  removed at `1.0.0`.
- **HTTP API (`/api/v1/*`) and Auth:** Endpoint paths, JSON payload fields, error codes,
  `bopfin_session` cookie semantics, and `Authorization: Bearer` tokens documented in
  [`docs/API_CONTRACT.md`](API_CONTRACT.md). Additive response fields and optional request
  fields are non-breaking.
- **Media Library Compatibility:** Kodi/Jellyfin `.nfo` parsing, sidecar artwork discovery
  (`poster.jpg`, `fanart.jpg`, episode thumbs), sidecar subtitles (`.srt`, `.vtt`, `.ass`),
  `.ignore` rules, and Jellyfin-compatible filename parsing.
- **SQLite Storage Schema:** Evolves through additive, automatic migrations on startup.
  Downgrades across schema versions are not supported; back up `bopfin.db` before major
  upgrades.
- **Installer & Release Artifacts:** `https://bopfin.com/install.sh` flags and release
  archive naming (`bopfin-vX.Y.Z-<target>.tar.gz` + `SHA256SUMS`).

The internal Rust crates (`bopfin-server`, `sable-naming`, `sable-metadata`,
`sable-encoding`, `sable-core-ext`) use `publish = false`. Their Rust library APIs remain
**unstable** across releases.

## Release cadence & tagging

1. Collect notable changes under `## [Unreleased]` in [`CHANGELOG.md`](../CHANGELOG.md)
   using [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) sections (`Added`,
   `Changed`, `Fixed`, `Security`, `Deprecated`, `Removed`).
2. Update `[workspace.package].version` in [`Cargo.toml`](../Cargo.toml) (and run
   `cargo check --workspace` so `Cargo.lock` stays in sync).
3. Move `## [Unreleased]` items into a dated `## [X.Y.Z] - YYYY-MM-DD` section and update
   the comparison links at the bottom of `CHANGELOG.md`.
4. Create an annotated tag matching `Cargo.toml` (`git tag -a vX.Y.Z -m "Bopfin vX.Y.Z"`)
   and push it to trigger `.github/workflows/release.yml`, which verifies that the tag
   matches `Cargo.toml`, builds multi-architecture binaries, and publishes `SHA256SUMS`.
