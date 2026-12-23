//! Ids as Jellyfin clients expect them: UUIDs, written as 32 hexadecimal digits.
//!
//! Bopfin's own ids are small integers that repeat between tables. A UUID holds the kind of
//! item and its id side by side, so nothing has to be stored or looked up to convert one:
//!
//! | bytes  | content                                                                 |
//! |--------|-------------------------------------------------------------------------|
//! | 0..3   | `bop`, which no other server's ids and no "empty" UUID begin with       |
//! | 3      | kind                                                                    |
//! | 4..8   | season number, zero for everything but seasons                          |
//! | 8..16  | id in its table                                                         |
//!
//! Genres have no id in Bopfin. Theirs is a hash of the name in bytes 4..16.
//!
//! Ids are easy to guess, as Bopfin's own are. They identify, and never authorize.

use std::{fmt, str::FromStr};

use serde::{Serialize, Serializer};
use sha2::{Digest, Sha256};

const MAGIC: [u8; 3] = *b"bop";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ItemId {
    /// The parent of all libraries.
    #[default]
    RootFolder,
    User(i64),
    Library(i64),
    Movie(i64),
    Show(i64),
    /// Seasons exist only as numbers of episodes.
    Season {
        show_id: i64,
        season_number: i32,
    },
    Episode(i64),
    Artist(i64),
    Album(i64),
    Track(i64),
    Playlist(i64),
    Genre([u8; 12]),
}

impl ItemId {
    /// The id of a genre, whatever the case of its name.
    pub fn genre(name: &str) -> Self {
        let hash = Sha256::digest(name.trim().to_lowercase());
        Self::Genre(hash[..12].try_into().expect("a SHA-256 hash has 32 bytes"))
    }

    pub fn to_bytes(self) -> [u8; 16] {
        let (kind, extra, id) = match self {
            Self::RootFolder => (0, 0, 0),
            Self::User(id) => (1, 0, id),
            Self::Library(id) => (2, 0, id),
            Self::Movie(id) => (3, 0, id),
            Self::Show(id) => (4, 0, id),
            Self::Season { show_id, season_number } => (5, season_number, show_id),
            Self::Episode(id) => (6, 0, id),
            Self::Artist(id) => (7, 0, id),
            Self::Album(id) => (8, 0, id),
            Self::Track(id) => (9, 0, id),
            Self::Playlist(id) => (10, 0, id),
            Self::Genre(_) => (11, 0, 0),
        };
        let mut bytes = [0; 16];
        bytes[..3].copy_from_slice(&MAGIC);
        bytes[3] = kind;
        if let Self::Genre(hash) = self {
            bytes[4..].copy_from_slice(&hash);
        } else {
            bytes[4..8].copy_from_slice(&extra.to_be_bytes());
            bytes[8..].copy_from_slice(&id.to_be_bytes());
        }
        bytes
    }

    /// The exact inverse of [`Self::to_bytes`]: anything else it could not have made is `None`.
    pub fn from_bytes(bytes: [u8; 16]) -> Option<Self> {
        let [b'b', b'o', b'p', kind, rest @ ..] = bytes else { return None };
        if kind == 11 {
            return Some(Self::Genre(rest));
        }
        let [e0, e1, e2, e3, id @ ..] = rest;
        let (extra, id) = (i32::from_be_bytes([e0, e1, e2, e3]), i64::from_be_bytes(id));
        match (kind, extra) {
            (0, 0) if id == 0 => Some(Self::RootFolder),
            (1, 0) => Some(Self::User(id)),
            (2, 0) => Some(Self::Library(id)),
            (3, 0) => Some(Self::Movie(id)),
            (4, 0) => Some(Self::Show(id)),
            (5, season_number) => Some(Self::Season { show_id: id, season_number }),
            (6, 0) => Some(Self::Episode(id)),
            (7, 0) => Some(Self::Artist(id)),
            (8, 0) => Some(Self::Album(id)),
            (9, 0) => Some(Self::Track(id)),
            (10, 0) => Some(Self::Playlist(id)),
            _ => None,
        }
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex::encode(self.to_bytes()))
    }
}

impl FromStr for ItemId {
    type Err = &'static str;

    /// Accepts UUIDs with and without hyphens, in either case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_hyphenated =
            text.len() == 36 && text.bytes().enumerate().all(|(at, b)| (b == b'-') == matches!(at, 8 | 13 | 18 | 23));
        let digits = if is_hyphenated { text.replace('-', "") } else { text.to_owned() };
        let mut bytes = [0; 16];
        hex::decode_to_slice(digits, &mut bytes).map_err(|_| "not a UUID")?;
        Self::from_bytes(bytes).ok_or("unknown id")
    }
}

impl Serialize for ItemId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn samples() -> Vec<ItemId> {
        let kinds = [
            ItemId::User,
            ItemId::Library,
            ItemId::Movie,
            ItemId::Show,
            ItemId::Episode,
            ItemId::Artist,
            ItemId::Album,
            ItemId::Track,
            ItemId::Playlist,
        ];
        let ids = [0, 1, 2, 255, 256, i64::from(u32::MAX), i64::MAX, -1, i64::MIN];
        let plain = kinds.into_iter().flat_map(|kind| ids.map(kind));
        let seasons = ids.into_iter().flat_map(|show_id| {
            [0, 1, 2024, i32::MAX, -1, i32::MIN].map(|season_number| ItemId::Season { show_id, season_number })
        });
        plain.chain(seasons).chain([ItemId::RootFolder, ItemId::genre("Drama"), ItemId::genre("Sci-Fi")]).collect()
    }

    #[test]
    fn round_trips_without_collisions() {
        let samples = samples();
        let mut seen = HashSet::new();
        for id in &samples {
            let text = id.to_string();
            assert_eq!(text.len(), 32);
            assert!(text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{text}");
            assert_eq!(text.parse(), Ok(*id));
            assert!(seen.insert(text), "{id:?}");
        }
        assert_eq!(seen.len(), samples.len());
    }

    #[test]
    fn ids_never_change() {
        // Clients store ids. These must stay the same in every future version.
        for (id, want) in [
            (ItemId::RootFolder, "626f7000000000000000000000000000"),
            (ItemId::User(1), "626f7001000000000000000000000001"),
            (ItemId::Library(2), "626f7002000000000000000000000002"),
            (ItemId::Movie(255), "626f70030000000000000000000000ff"),
            (ItemId::Season { show_id: 7, season_number: 2 }, "626f7005000000020000000000000007"),
            (ItemId::Playlist(1), "626f700a000000000000000000000001"),
        ] {
            assert_eq!(id.to_string(), want);
        }
    }

    #[test]
    fn accepts_both_spellings_in_any_case() {
        let movie = Ok(ItemId::Movie(0xabc));
        for text in [
            "626f7003000000000000000000000abc",
            "626F7003000000000000000000000ABC",
            "626f7003-0000-0000-0000-000000000abc",
            "626F7003-0000-0000-0000-000000000ABC",
        ] {
            assert_eq!(text.parse(), movie, "{text}");
        }
    }

    #[test]
    fn rejects_everything_else() {
        for bad in [
            "",
            "1",
            "s1",
            "me",
            "00000000000000000000000000000000",
            "ffffffffffffffffffffffffffffffff",
            // Unknown kind, a season number on a movie, and an id for the root.
            "626f70ff000000000000000000000001",
            "626f7003000000010000000000000001",
            "626f7000000000000000000000000001",
            // Hyphens in the wrong places, too long, too short, not hexadecimal.
            "626f70030000-0000-0000-0000-00000abc",
            "626f7003-0000-0000-0000000000000abc-",
            "626f7003000000000000000000000abc0",
            "626f7003000000000000000000000ab",
            "626f7003000000000000000000000abg",
            "{626f7003-0000-0000-0000-000000000abc}",
        ] {
            assert!(bad.parse::<ItemId>().is_err(), "{bad}");
        }
    }

    #[test]
    fn genres_ignore_case() {
        assert_eq!(ItemId::genre("Science Fiction"), ItemId::genre(" science FICTION"));
        assert_ne!(ItemId::genre("Drama"), ItemId::genre("Comedy"));
    }
}
