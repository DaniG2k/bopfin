//! Local artwork discovery: `poster.jpg`, `fanart.jpg`, `Movie-thumb.png`, ...
//!
//! Naming follows the Kodi/Jellyfin conventions. [`classify_image_name`] is pure;
//! [`discover_artwork`] lists a directory with it.

use crate::model::ImageKind;
use std::io;
use std::path::{Path, PathBuf};

/// Extensions treated as images (case-insensitive).
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "tbn", "avif", "gif"];

/// Name stems that denote each kind, best first. Backdrops may carry a number
/// (`fanart2`, `backdrop-3`).
const STEMS: &[(ImageKind, &[&str])] = &[
    (
        ImageKind::Primary,
        &["poster", "folder", "cover", "default"],
    ),
    (ImageKind::Backdrop, &["fanart", "backdrop", "background"]),
    (ImageKind::Thumb, &["thumb", "landscape"]),
    (ImageKind::Banner, &["banner"]),
    (ImageKind::Logo, &["clearlogo", "logo"]),
    (ImageKind::Art, &["clearart"]),
    (ImageKind::Disc, &["discart", "disc", "cdart"]),
];

/// Sub-folder holding extra backdrops (Kodi).
pub const EXTRA_FANART_DIR: &str = "extrafanart";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    pub kind: ImageKind,
    /// The number of `fanart2` / `backdrop-3` style names.
    pub index: Option<u32>,
    /// `true` when the name is tied to the media file (`Movie-poster.jpg`, `Movie.jpg`).
    pub media_specific: bool,
}

/// A discovered artwork file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalArtwork {
    pub kind: ImageKind,
    pub path: PathBuf,
    pub index: Option<u32>,
    pub media_specific: bool,
}

pub fn is_image_file(file_name: &str) -> bool {
    file_name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && IMAGE_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e))
    })
}

fn strip_extension(file_name: &str) -> &str {
    file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem)
}

/// Split `fanart2`, `backdrop-3`, `background_1` into (`fanart`, Some(2)).
fn split_index(stem: &str) -> (&str, Option<u32>) {
    let digits_start = stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits_start == stem.len() {
        return (stem, None);
    }
    let index = stem[digits_start..].parse().ok();
    (
        stem[..digits_start].trim_end_matches(['-', '_', ' ']),
        index,
    )
}

fn kind_of(stem: &str, allow_index: bool) -> Option<(ImageKind, Option<u32>)> {
    let lower = stem.to_ascii_lowercase();
    let (base, index) = if allow_index {
        split_index(&lower)
    } else {
        (lower.as_str(), None)
    };
    STEMS
        .iter()
        .find(|(kind, names)| {
            names.contains(&base) && (index.is_none() || *kind == ImageKind::Backdrop)
        })
        .map(|(kind, _)| (*kind, index))
}

/// Classify an image file name. `media_stem` is the media file's name without extension
/// (`Movie (2020)` for `Movie (2020).mkv`); it enables the per-file names:
/// `Movie (2020)-poster.jpg`, `Movie (2020)-fanart.jpg` and plain `Movie (2020).jpg`
/// (a poster). Returns `None` for non-images and unrelated names.
pub fn classify_image_name(file_name: &str, media_stem: Option<&str>) -> Option<Classified> {
    if !is_image_file(file_name) {
        return None;
    }
    let stem = strip_extension(file_name);

    if let Some(media) = media_stem.filter(|m| !m.is_empty()) {
        if stem.eq_ignore_ascii_case(media) {
            return Some(Classified {
                kind: ImageKind::Primary,
                index: None,
                media_specific: true,
            });
        }
        let prefix_len = media.len();
        if stem.len() > prefix_len + 1
            && stem.is_char_boundary(prefix_len)
            && stem[..prefix_len].eq_ignore_ascii_case(media)
            && matches!(stem.as_bytes()[prefix_len], b'-' | b'.' | b'_')
            && let Some((kind, index)) = kind_of(&stem[prefix_len + 1..], true)
        {
            return Some(Classified {
                kind,
                index,
                media_specific: true,
            });
        }
    }

    kind_of(stem, true).map(|(kind, index)| Classified {
        kind,
        index,
        media_specific: false,
    })
}

/// Season artwork target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonRef {
    Number(u32),
    Specials,
    All,
}

/// Classify series-folder season images: `season01-poster.jpg`, `season-specials-banner.png`,
/// `season-all-poster.jpg`, and the bare `season01.jpg` (a poster).
pub fn classify_season_image(file_name: &str) -> Option<(SeasonRef, ImageKind)> {
    if !is_image_file(file_name) {
        return None;
    }
    let lower = strip_extension(file_name).to_ascii_lowercase();
    let rest = lower.strip_prefix("season")?;
    let (target, suffix) = match rest.split_once('-') {
        Some((target, suffix)) if !target.is_empty() => (target, Some(suffix)),
        Some((_, _)) => {
            // `season-specials-poster` / `season-all-poster`
            let inner = rest.trim_start_matches('-');
            let (target, suffix) = inner
                .split_once('-')
                .map_or((inner, None), |(t, s)| (t, Some(s)));
            (target, suffix)
        }
        None => (rest, None),
    };
    let season = match target {
        "specials" => SeasonRef::Specials,
        "all" => SeasonRef::All,
        n => SeasonRef::Number(n.parse().ok()?),
    };
    let kind = match suffix {
        None => ImageKind::Primary,
        Some(s) => kind_of(s, false)?.0,
    };
    Some((season, kind))
}

/// Pick the best artwork of a kind: media-specific names first, then name priority, then
/// number.
pub fn best_artwork(found: &[LocalArtwork], kind: ImageKind) -> Option<&LocalArtwork> {
    found.iter().find(|a| a.kind == kind)
}

/// Artwork of one kind in preference order (e.g. all backdrops, `fanart` before `fanart2`).
pub fn artwork_of(found: &[LocalArtwork], kind: ImageKind) -> impl Iterator<Item = &LocalArtwork> {
    found.iter().filter(move |a| a.kind == kind)
}

fn priority(art: &LocalArtwork) -> (ImageKind, bool, usize, u32, String) {
    let stem = strip_extension(
        art.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default(),
    )
    .to_ascii_lowercase();
    let rank = STEMS
        .iter()
        .find(|(k, _)| *k == art.kind)
        .and_then(|(_, names)| names.iter().position(|n| stem.contains(n)))
        .unwrap_or(usize::MAX);
    (
        art.kind,
        !art.media_specific,
        rank,
        art.index.unwrap_or(0),
        stem,
    )
}

/// List the artwork in `dir`. `media_stem` enables per-media-file names. A Kodi
/// `extrafanart/` sub-folder contributes additional backdrops. A missing directory yields
/// an empty list; other I/O errors are returned.
pub fn discover_artwork(dir: &Path, media_stem: Option<&str>) -> io::Result<Vec<LocalArtwork>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };

    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path.is_dir() {
            if name.eq_ignore_ascii_case(EXTRA_FANART_DIR) {
                found.extend(extra_fanart(&path));
            }
        } else if let Some(c) = classify_image_name(&name, media_stem) {
            found.push(LocalArtwork {
                kind: c.kind,
                path,
                index: c.index,
                media_specific: c.media_specific,
            });
        }
    }
    found.sort_by_cached_key(priority);
    Ok(found)
}

fn extra_fanart(dir: &Path) -> Vec<LocalArtwork> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter(|e| e.path().is_file() && is_image_file(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    names.sort();
    names
        .into_iter()
        .enumerate()
        .map(|(i, path)| LocalArtwork {
            kind: ImageKind::Backdrop,
            path,
            index: Some(1000 + u32::try_from(i).unwrap_or(0)),
            media_specific: false,
        })
        .collect()
}
