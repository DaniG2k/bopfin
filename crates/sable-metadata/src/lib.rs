//! Local media metadata: Kodi/XBMC `.nfo` parsing, NFO and artwork discovery, `.ignore`
//! / `.nomedia` filtering and provider-id extraction.
//!
//! Everything here reads local files only. Parsers are hardened against hostile input
//! (no entity expansion, bounded size and depth).
#![forbid(unsafe_code)]

pub mod artwork;
pub mod error;
pub mod ids;
pub mod ignore;
pub mod location;
pub mod model;
pub mod nfo;
mod xml;

pub use error::NfoError;
pub use ids::{ProviderIds, ProviderKind};
pub use nfo::{
    parse_album_nfo, parse_album_nfo_file, parse_artist_nfo, parse_artist_nfo_file,
    parse_episode_nfo, parse_episode_nfo_blocks, parse_episode_nfo_file, parse_movie_nfo,
    parse_movie_nfo_file, parse_season_nfo, parse_season_nfo_file, parse_series_nfo,
    parse_series_nfo_file,
};
