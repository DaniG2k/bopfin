//! Data produced by the NFO parsers.
//!
//! Every parser returns one struct per document kind. The fields all kinds share live in
//! [`NfoCommon`], which each kind dereferences to, so `movie.genres` and
//! `series.genres` read the same way.

use crate::ids::ProviderIds;
use chrono::{NaiveDate, NaiveDateTime, Weekday};
use serde::{Deserialize, Serialize};
use std::ops::{Deref, DerefMut};

/// What a person did on the title.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PersonKind {
    Actor,
    GuestStar,
    Director,
    Writer,
    Producer,
    Composer,
    Lyricist,
    Conductor,
    Other(String),
}

impl PersonKind {
    pub(crate) fn from_label(label: &str) -> Self {
        match label
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '_', '-'], "")
            .as_str()
        {
            "" | "actor" | "actress" => Self::Actor,
            "gueststar" | "guest" => Self::GuestStar,
            "director" => Self::Director,
            "writer" | "screenplay" | "credits" => Self::Writer,
            "producer" => Self::Producer,
            "composer" => Self::Composer,
            "lyricist" => Self::Lyricist,
            "conductor" => Self::Conductor,
            _ => Self::Other(label.trim().to_owned()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub kind: PersonKind,
    /// The character played (actors only).
    pub role: Option<String>,
    /// Billing order (`<order>` or `<sortorder>`).
    pub sort_order: Option<i32>,
    /// Portrait: a URL or a local path, exactly as written.
    pub image: Option<String>,
}

/// What a piece of artwork depicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ImageKind {
    /// Poster / cover / folder image.
    Primary,
    /// Fan art (`fanart`).
    Backdrop,
    /// Landscape thumbnail (`landscape`).
    Thumb,
    Banner,
    /// Transparent title logo (`clearlogo`).
    Logo,
    /// Transparent character art (`clearart`).
    Art,
    /// Disc label art (`discart`).
    Disc,
}

/// A local file path named by an NFO (`<thumb>/path/to/poster.jpg</thumb>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalImage {
    pub kind: ImageKind,
    pub path: String,
}

/// An image referenced by URL from inside an NFO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteImage {
    pub kind: ImageKind,
    pub url: String,
    /// The low-resolution `preview=` URL, when given.
    pub preview: Option<String>,
}

/// One entry of a `<ratings>` block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NfoRating {
    pub source: String,
    pub value: f32,
    pub max: f32,
    pub votes: Option<u64>,
    pub is_default: bool,
}

/// Watch state stored in the NFO.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserData {
    pub play_count: Option<u32>,
    pub played: Option<bool>,
    pub last_played: Option<NaiveDateTime>,
}

/// 3D layout declared by `<format3d>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Video3DFormat {
    HalfSideBySide,
    FullSideBySide,
    HalfTopAndBottom,
    FullTopAndBottom,
    Mvc,
}

/// What `<fileinfo><streamdetails>` says about the media file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamInfo {
    pub aspect_ratio: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_seconds: Option<u64>,
    pub video_3d: Option<Video3DFormat>,
    pub has_subtitles: bool,
}

/// Fields shared by every kind of NFO.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NfoCommon {
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub sort_title: Option<String>,
    pub tagline: Option<String>,
    /// `<plot>` (movies/TV), `<review>` (albums) or `<biography>` (artists).
    pub overview: Option<String>,
    /// The short `<outline>` summary.
    pub outline: Option<String>,
    /// Runtime in seconds. `<fileinfo>` duration wins over `<runtime>` (minutes).
    pub runtime_seconds: Option<u64>,
    /// `<mpaa>` as written.
    pub official_rating: Option<String>,
    pub custom_rating: Option<String>,
    /// 0..=10, finite.
    pub community_rating: Option<f32>,
    /// 0..=100, finite.
    pub critic_rating: Option<f32>,
    pub ratings: Vec<NfoRating>,
    pub production_year: Option<i32>,
    pub premiere_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub date_added: Option<NaiveDateTime>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub studios: Vec<String>,
    pub countries: Vec<String>,
    pub provider_ids: ProviderIds,
    pub people: Vec<Person>,
    /// At most one image per [`ImageKind`] (the first valid one in document order).
    pub remote_images: Vec<RemoteImage>,
    /// Absolute file paths named by `<thumb>`/`<art>` elements; the caller decides whether
    /// they exist. Windows- and Unix-style paths are both kept as written.
    pub local_images: Vec<LocalImage>,
    pub remote_trailers: Vec<String>,
    /// `<lockdata>true</lockdata>`.
    pub locked: bool,
    pub language: Option<String>,
    pub country_code: Option<String>,
    pub user_data: Option<UserData>,
    pub stream: StreamInfo,
}

impl NfoCommon {
    pub fn people_of(&self, kind: &PersonKind) -> impl Iterator<Item = &Person> {
        self.people.iter().filter(move |p| &p.kind == kind)
    }

    pub fn remote_image(&self, kind: ImageKind) -> Option<&RemoteImage> {
        self.remote_images.iter().find(|i| i.kind == kind)
    }
}

macro_rules! deref_common {
    ($($ty:ident),+ $(,)?) => {$(
        impl Deref for $ty {
            type Target = NfoCommon;
            fn deref(&self) -> &NfoCommon { &self.common }
        }
        impl DerefMut for $ty {
            fn deref_mut(&mut self) -> &mut NfoCommon { &mut self.common }
        }
    )+};
}

/// `<movie>` and `<musicvideo>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MovieNfo {
    pub common: NfoCommon,
    /// The collection (`<set>`) the movie belongs to. Its TMDB id, if any, is in
    /// `provider_ids` under `TmdbCollection`.
    pub collection_name: Option<String>,
    /// Music videos: performing artists.
    pub artists: Vec<String>,
    /// Music videos: the album.
    pub album: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeriesStatus {
    Continuing,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedSeason {
    pub number: u32,
    pub name: String,
}

/// `<tvshow>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeriesNfo {
    pub common: NfoCommon,
    pub status: Option<SeriesStatus>,
    /// `<airs_time>` as written (e.g. `9 PM`).
    pub air_time: Option<String>,
    pub air_days: Vec<Weekday>,
    pub named_seasons: Vec<NamedSeason>,
}

/// `<season>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeasonNfo {
    pub common: NfoCommon,
    pub season_number: Option<u32>,
}

/// `<episodedetails>`; several blocks in one file are merged into one value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EpisodeNfo {
    pub common: NfoCommon,
    pub series_name: Option<String>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    /// Last episode of a multi-episode file.
    pub episode_number_end: Option<u32>,
    pub airs_before_season: Option<u32>,
    pub airs_after_season: Option<u32>,
    pub airs_before_episode: Option<u32>,
}

/// One entry of an artist's discography.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscographyEntry {
    pub title: String,
    pub year: Option<i32>,
}

/// `<album>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AlbumNfo {
    pub common: NfoCommon,
    /// `<artistdesc>`: the display string for the album artist(s).
    pub artist_description: Option<String>,
    /// Names from `<albumArtistCredits>`.
    pub album_artists: Vec<String>,
    pub label: Option<String>,
    pub release_type: Option<String>,
    pub compilation: bool,
}

/// `<artist>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtistNfo {
    pub common: NfoCommon,
    pub disambiguation: Option<String>,
    pub born: Option<String>,
    pub formed: Option<String>,
    pub died: Option<String>,
    pub disbanded: Option<String>,
    pub discography: Vec<DiscographyEntry>,
}

deref_common!(
    MovieNfo, SeriesNfo, SeasonNfo, EpisodeNfo, AlbumNfo, ArtistNfo
);
