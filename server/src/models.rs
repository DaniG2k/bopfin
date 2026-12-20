//! JSON shapes of the public API (see `docs/API_CONTRACT.md`).

use std::{fmt, str::FromStr};

use rusqlite::{
    ToSql,
    types::{FromSql, FromSqlResult, ToSqlOutput, ValueRef},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// Ids are integers in SQLite and opaque strings on the wire.
macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident, $prefix:literal) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub i64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "{}"), self.0)
            }
        }

        impl FromStr for $name {
            type Err = &'static str;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                s.strip_prefix($prefix)
                    .filter(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|digits| digits.parse().ok())
                    .map(Self)
                    .ok_or("invalid id")
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                String::deserialize(d)?.parse().map_err(D::Error::custom)
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                self.0.to_sql()
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                i64::column_result(value).map(Self)
            }
        }
    };
}

id_type!(Id, "");
id_type!(
    /// Shows live in their own table, so their ids carry a prefix to stay distinct from
    /// media ids in `/art/:kind/:id`.
    ShowId,
    "s"
);

#[derive(Clone, Debug, Serialize)]
pub struct User {
    pub id: Id,
    pub username: String,
    pub role: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct Library {
    pub id: Id,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub item_count: i64,
    pub last_scan_at: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Movies,
    Tv,
    Music,
}

impl LibraryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movies => "movies",
            Self::Tv => "tv",
            Self::Music => "music",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Movies, Self::Tv, Self::Music].into_iter().find(|k| k.as_str() == s)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MediaItem {
    pub id: Id,
    pub library_id: Id,
    pub kind: String,
    pub title: String,
    pub sort_title: String,
    pub overview: Option<String>,
    pub tagline: Option<String>,
    pub year: Option<i64>,
    pub rating: Option<f64>,
    pub content_rating: Option<String>,
    pub genres: Vec<String>,
    pub runtime_sec: f64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<i64>,
    pub container: Option<String>,
    pub hdr: bool,
    pub file_size: i64,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub thumb_url: Option<String>,
    pub show_id: Option<ShowId>,
    pub show_title: Option<String>,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub progress_sec: f64,
    pub completed: bool,
    pub favorite: bool,
    pub added_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ShowSummary {
    pub id: ShowId,
    pub library_id: Id,
    pub title: String,
    pub year: Option<i64>,
    pub overview: Option<String>,
    pub rating: Option<f64>,
    pub genres: Vec<String>,
    pub season_count: i64,
    pub episode_count: i64,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub added_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MediaStreamInfo {
    pub index: i64,
    pub kind: String,
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub channels: Option<i64>,
    pub external: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Track {
    pub id: Id,
    pub library_id: Id,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub artist_id: Id,
    pub album: String,
    pub album_id: Id,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    pub duration_sec: f64,
    pub bitrate_kbps: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub codec: String,
    pub lossless: bool,
    pub file_size: i64,
    pub art_url: Option<String>,
    pub play_count: i64,
    pub favorite: bool,
    pub added_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Album {
    pub id: Id,
    pub title: String,
    pub artist: String,
    pub artist_id: Id,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub track_count: i64,
    pub duration_sec: f64,
    pub art_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Artist {
    pub id: Id,
    pub name: String,
    pub album_count: i64,
    pub track_count: i64,
    pub art_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Playlist {
    pub id: Id,
    pub name: String,
    pub description: Option<String>,
    pub track_count: i64,
    pub duration_sec: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_strings_on_the_wire() {
        assert_eq!(serde_json::to_string(&ShowId(7)).unwrap(), "\"s7\"");
        assert_eq!("s7".parse(), Ok(ShowId(7)));
        assert_eq!("42".parse(), Ok(Id(42)));
        for bad in ["", "s", "-1", "+1", "7", "sx", "s99999999999999999999"] {
            assert!(bad.parse::<ShowId>().is_err(), "{bad}");
        }
        assert!("s7".parse::<Id>().is_err());
    }
}
