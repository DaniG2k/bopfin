//! Safe parsers for Kodi/XBMC `.nfo` files.
//!
//! Each kind has a pair of functions: `parse_*_nfo(bytes)` and `parse_*_nfo_file(path)`.
//! Parsing never touches the network or any file but the one named, never expands
//! entities beyond the five predefined ones, and bounds input size, depth and element
//! count.
//!
//! Besides XML, the "URL file" flavour written by Radarr/Sonarr (a bare
//! `https://www.imdb.com/title/tt...` line) is understood and yields provider ids, as are
//! URLs trailing an XML document.

mod common;
mod music;
mod video;

use crate::error::NfoError;
use crate::ids::{ProviderIds, extract_ids_from_urls};
use crate::model::{AlbumNfo, ArtistNfo, EpisodeNfo, MovieNfo, NfoCommon, SeasonNfo, SeriesNfo};
use crate::xml::{self, Document, MAX_INPUT_BYTES, Node};
use std::fs::File;
use std::io::Read;
use std::path::Path;

fn load(input: &[u8]) -> Result<Document, NfoError> {
    let text = xml::decode(input)?;
    if text.trim().is_empty() {
        return Err(NfoError::EmptyInput);
    }
    xml::parse(&text)
}

fn read_file(path: &Path) -> Result<Vec<u8>, NfoError> {
    if path.as_os_str().is_empty() {
        return Err(NfoError::EmptyPath);
    }
    let io_err = |source| NfoError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io_err)?
        .take(MAX_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_err)?;
    Ok(bytes)
}

/// Roots with one of the expected names, plus ids found in stray URL text.
fn select<'a>(
    doc: &'a Document,
    expected: &'static [&'static str],
) -> Result<(Vec<&'a Node>, ProviderIds), NfoError> {
    let url_ids = extract_ids_from_urls(&doc.stray_text);
    let roots: Vec<&Node> = doc
        .roots
        .iter()
        .filter(|r| expected.contains(&r.name.as_str()))
        .collect();
    if roots.is_empty() && url_ids.is_empty() {
        return Err(NfoError::UnexpectedRoot {
            expected,
            found: doc
                .roots
                .first()
                .map_or_else(|| "<none>".to_owned(), |r| r.name.clone()),
        });
    }
    Ok((roots, url_ids))
}

/// Parse one document kind: the first matching root, or a URL-only file.
fn parse_one<T: Default + std::ops::DerefMut<Target = NfoCommon>>(
    input: &[u8],
    expected: &'static [&'static str],
    build: fn(&Node) -> T,
) -> Result<T, NfoError> {
    let doc = load(input)?;
    let (roots, url_ids) = select(&doc, expected)?;
    let mut item = roots.first().map_or_else(T::default, |root| build(root));
    item.provider_ids.merge_missing(&url_ids);
    Ok(item)
}

macro_rules! nfo_api {
    ($(#[$doc:meta])* $name:ident, $file:ident, $ty:ty, [$($root:literal),+], $build:path) => {
        $(#[$doc])*
        pub fn $name(input: impl AsRef<[u8]>) -> Result<$ty, NfoError> {
            parse_one(input.as_ref(), &[$($root),+], $build)
        }

        #[doc = concat!("Read a file and run [`", stringify!($name), "`] on it.")]
        pub fn $file(path: impl AsRef<Path>) -> Result<$ty, NfoError> {
            $name(read_file(path.as_ref())?)
        }
    };
}

nfo_api!(
    /// Parse a `<movie>` (or `<musicvideo>`) NFO.
    parse_movie_nfo,
    parse_movie_nfo_file,
    MovieNfo,
    ["movie", "musicvideo"],
    video::movie
);
nfo_api!(
    /// Parse a `<tvshow>` NFO.
    parse_series_nfo,
    parse_series_nfo_file,
    SeriesNfo,
    ["tvshow"],
    video::series
);
nfo_api!(
    /// Parse a `<season>` NFO.
    parse_season_nfo,
    parse_season_nfo_file,
    SeasonNfo,
    ["season"],
    video::season
);
nfo_api!(
    /// Parse an `<album>` NFO.
    parse_album_nfo,
    parse_album_nfo_file,
    AlbumNfo,
    ["album"],
    music::album
);
nfo_api!(
    /// Parse an `<artist>` NFO.
    parse_artist_nfo,
    parse_artist_nfo_file,
    ArtistNfo,
    ["artist"],
    music::artist
);

/// Parse every `<episodedetails>` block of an episode NFO without merging them.
pub fn parse_episode_nfo_blocks(input: impl AsRef<[u8]>) -> Result<Vec<EpisodeNfo>, NfoError> {
    let doc = load(input.as_ref())?;
    let (roots, url_ids) = select(&doc, &["episodedetails"])?;
    let mut blocks: Vec<EpisodeNfo> = roots.into_iter().map(video::episode).collect();
    if blocks.is_empty() {
        blocks.push(EpisodeNfo::default());
    }
    for block in &mut blocks {
        block.provider_ids.merge_missing(&url_ids);
    }
    Ok(blocks)
}

/// Parse an `<episodedetails>` NFO. A multi-episode file (several blocks) is merged
/// into one episode spanning the range; see [`parse_episode_nfo_blocks`] for the parts.
pub fn parse_episode_nfo(input: impl AsRef<[u8]>) -> Result<EpisodeNfo, NfoError> {
    parse_episode_nfo_blocks(input).map(video::merge_episodes)
}

/// Read a file and run [`parse_episode_nfo`] on it.
pub fn parse_episode_nfo_file(path: impl AsRef<Path>) -> Result<EpisodeNfo, NfoError> {
    parse_episode_nfo(read_file(path.as_ref())?)
}
