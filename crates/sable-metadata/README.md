# sable-metadata

Local-media metadata for Sable: Kodi/XBMC `.nfo` parsing, NFO and artwork discovery,
`.ignore` / `.nomedia` library filtering and provider-id extraction. MIT licensed,
written from the behaviour of the public test suites of comparable servers, not from their code.

| Area | Entry points |
| --- | --- |
| NFO parsers | `parse_movie_nfo`, `parse_series_nfo`, `parse_season_nfo`, `parse_episode_nfo` (multi-episode merged), `parse_album_nfo`, `parse_artist_nfo`, each with a `_file` variant |
| NFO location | `location::{find_movie_nfo, find_episode_nfo, find_series_nfo, find_season_nfo, find_album_nfo, find_artist_nfo}` and the pure `*_nfo_paths` |
| Artwork | `artwork::{classify_image_name, classify_season_image, discover_artwork}` (`poster`, `folder`, `cover`, `fanart`, `backdrop`, `thumb`, `banner`, `clearlogo`, ...) |
| Ignore rules | `ignore::{DotIgnore, IgnoreRules, check_ignore_rules}` |
| Provider ids | `ids::{extract_ids_from_name, extract_ids_from_path, extract_ids_from_urls, urls}` |

## Safety

NFO files are untrusted input. The XML layer never resolves entities (any `<!ENTITY` is
rejected, so XXE and entity-expansion attacks are impossible), never touches the network
or other files, and bounds input size (16 MiB), nesting depth (48) and element count (250k).

## `.ignore` semantics

* `.nomedia` hides a directory and everything below it (cannot be overridden).
* `.ignore` is gitignore-style, case-insensitive. An empty/whitespace-only file, or one
  whose patterns are all unusable, hides everything below it; a comment-only file hides nothing.
* `dir/` matches directories only, `!pattern` re-includes, the last matching rule wins.
* Nested `.ignore` files override outer ones (applied outermost to innermost).
* The upward walk stops at the outermost configured library root.

## Tests

`cargo test` runs the ported suites in `tests/` (fixtures in `tests/fixtures/` are original
documents with the same shapes as real Kodi/Radarr/Sonarr output).
