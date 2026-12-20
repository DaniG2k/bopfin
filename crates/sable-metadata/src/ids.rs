//! Provider ids (`imdb`, `tmdb`, `tvdb`, `musicbrainz`, ...): the typed map, validation,
//! and extraction from file names, folder names and URL text.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// A metadata provider whose ids we understand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    Imdb,
    Tmdb,
    TmdbCollection,
    Tvdb,
    AniDb,
    TvMaze,
    MusicBrainzAlbum,
    MusicBrainzAlbumArtist,
    MusicBrainzArtist,
    MusicBrainzReleaseGroup,
    MusicBrainzTrack,
}

impl ProviderKind {
    /// Canonical name, stable across versions.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Imdb => "Imdb",
            Self::Tmdb => "Tmdb",
            Self::TmdbCollection => "TmdbCollection",
            Self::Tvdb => "Tvdb",
            Self::AniDb => "AniDb",
            Self::TvMaze => "TvMaze",
            Self::MusicBrainzAlbum => "MusicBrainzAlbum",
            Self::MusicBrainzAlbumArtist => "MusicBrainzAlbumArtist",
            Self::MusicBrainzArtist => "MusicBrainzArtist",
            Self::MusicBrainzReleaseGroup => "MusicBrainzReleaseGroup",
            Self::MusicBrainzTrack => "MusicBrainzTrack",
        }
    }

    /// Resolve the many spellings found in the wild (`<uniqueid type="...">`, file name
    /// tags, tag names). Case-insensitive; a trailing `id` is ignored.
    pub fn from_alias(alias: &str) -> Option<Self> {
        let lower = alias.trim().to_ascii_lowercase();
        let key = lower.strip_suffix("id").unwrap_or(&lower);
        let key = key.trim_end_matches(['_', '-']);
        Some(match key {
            "imdb" => Self::Imdb,
            "tmdb" | "themoviedb" => Self::Tmdb,
            "tmdbcol" | "tmdbcollection" | "tmdbcolid" | "tmdbset" => Self::TmdbCollection,
            "tvdb" | "thetvdb" => Self::Tvdb,
            "anidb" => Self::AniDb,
            "tvmaze" => Self::TvMaze,
            "musicbrainzalbum" | "musicbrainzrelease" => Self::MusicBrainzAlbum,
            "musicbrainzalbumartist" => Self::MusicBrainzAlbumArtist,
            "musicbrainzartist" => Self::MusicBrainzArtist,
            "musicbrainzreleasegroup" | "musicbrainzgroup" => Self::MusicBrainzReleaseGroup,
            "musicbrainztrack" | "musicbrainzrecording" => Self::MusicBrainzTrack,
            _ => return None,
        })
    }

    /// Validate and normalise an id for this provider. `None` means the id is garbage.
    pub fn normalize(self, raw: &str) -> Option<String> {
        let raw = raw.trim();
        match self {
            Self::Imdb => {
                let lower = raw.to_ascii_lowercase();
                let digits = lower.strip_prefix("tt")?;
                (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(lower)
            }
            Self::Tmdb | Self::TmdbCollection | Self::Tvdb | Self::AniDb | Self::TvMaze => {
                (!raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit())).then(|| raw.to_owned())
            }
            Self::MusicBrainzAlbum
            | Self::MusicBrainzAlbumArtist
            | Self::MusicBrainzArtist
            | Self::MusicBrainzReleaseGroup
            | Self::MusicBrainzTrack => is_uuid(raw).then(|| raw.to_ascii_lowercase()),
        }
    }
}

fn is_uuid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    const LENS: [usize; 5] = [8, 4, 4, 4, 12];
    groups.len() == 5
        && groups
            .iter()
            .zip(LENS)
            .all(|(g, len)| g.len() == len && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Typed map of provider ids. Setting validates and normalises; invalid ids are dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderIds(BTreeMap<ProviderKind, String>);

impl ProviderIds {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert (overwriting) a validated id. Returns whether it was accepted.
    pub fn set(&mut self, kind: ProviderKind, raw: &str) -> bool {
        match kind.normalize(raw) {
            Some(id) => {
                self.0.insert(kind, id);
                true
            }
            None => false,
        }
    }

    /// Insert only if this provider has no id yet. Returns whether it was inserted.
    pub fn set_if_absent(&mut self, kind: ProviderKind, raw: &str) -> bool {
        !self.0.contains_key(&kind) && self.set(kind, raw)
    }

    pub fn get(&self, kind: ProviderKind) -> Option<&str> {
        self.0.get(&kind).map(String::as_str)
    }

    pub fn contains(&self, kind: ProviderKind) -> bool {
        self.0.contains_key(&kind)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (ProviderKind, &str)> {
        self.0.iter().map(|(k, v)| (*k, v.as_str()))
    }

    /// Fill in providers missing here from `other`.
    pub fn merge_missing(&mut self, other: &Self) {
        for (kind, id) in &other.0 {
            self.0.entry(*kind).or_insert_with(|| id.clone());
        }
    }
}

macro_rules! pattern {
    ($expr:literal) => {{
        static RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($expr).expect("invalid provider-id pattern"));
        &*RE
    }};
}

/// Extract ids from a *single* file or folder name, e.g.
/// `Movie (2020) [imdbid-tt1234567] [tmdbid=603]` or `{tvdb-81189}`.
///
/// Accepted shapes: a bracket pair (`[]`, `{}`, `()`) containing `<provider>[id]`, a
/// separator (`-`, `=` or `:`) and the id. A bare `[tt1234567]` is read as IMDb.
pub fn extract_ids_from_name(name: &str) -> ProviderIds {
    let mut ids = ProviderIds::new();
    let tagged = pattern!(r"(?i)[\[\{\(]\s*([a-z]+?)(?:id)?\s*[-=:]\s*([0-9a-z-]+)\s*[\]\}\)]");
    for caps in tagged.captures_iter(name) {
        if let Some(kind) = ProviderKind::from_alias(&caps[1]) {
            ids.set_if_absent(kind, &caps[2]);
        }
    }
    let bare = pattern!(r"(?i)[\[\{\(]\s*(tt[0-9]+)\s*[\]\}\)]");
    for caps in bare.captures_iter(name) {
        ids.set_if_absent(ProviderKind::Imdb, &caps[1]);
    }
    ids
}

/// Extract ids from every component of a path. The leaf-most component wins per
/// provider, so `Show [tvdbid-1]/Season 1/Show S01E01 [tvdbid-2].mkv` yields `2`.
pub fn extract_ids_from_path(path: &str) -> ProviderIds {
    let mut ids = ProviderIds::new();
    for component in path.rsplit(['/', '\\']).filter(|c| !c.is_empty()) {
        ids.merge_missing(&extract_ids_from_name(component));
    }
    ids
}

/// Extract ids from free text that contains provider URLs (the "URL file" NFO format
/// Radarr/Sonarr write, or URLs trailing an XML NFO).
pub fn extract_ids_from_urls(text: &str) -> ProviderIds {
    let mut ids = ProviderIds::new();
    let urls = pattern!(
        r"(?i)(?:imdb\.com/(?:[a-z]{2}/)?title/(?P<imdb>tt[0-9]+)|themoviedb\.org/(?P<tmdbkind>movie|tv|collection)/(?P<tmdb>[0-9]+)|thetvdb\.com/[^\s]*?[?&]id=(?P<tvdb>[0-9]+)|thetvdb\.com/dereferrer/(?:series|episode|season)/(?P<tvdb2>[0-9]+)|musicbrainz\.org/(?P<mbkind>artist|release-group|release|recording|track)/(?P<mb>[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}))"
    );
    for caps in urls.captures_iter(text) {
        if let Some(m) = caps.name("imdb") {
            ids.set_if_absent(ProviderKind::Imdb, m.as_str());
        } else if let Some(m) = caps.name("tmdb") {
            let kind = if caps["tmdbkind"].eq_ignore_ascii_case("collection") {
                ProviderKind::TmdbCollection
            } else {
                ProviderKind::Tmdb
            };
            ids.set_if_absent(kind, m.as_str());
        } else if let Some(m) = caps.name("tvdb").or_else(|| caps.name("tvdb2")) {
            ids.set_if_absent(ProviderKind::Tvdb, m.as_str());
        } else if let Some(m) = caps.name("mb") {
            let kind = match caps["mbkind"].to_ascii_lowercase().as_str() {
                "artist" => ProviderKind::MusicBrainzArtist,
                "release-group" => ProviderKind::MusicBrainzReleaseGroup,
                "release" => ProviderKind::MusicBrainzAlbum,
                _ => ProviderKind::MusicBrainzTrack,
            };
            ids.set_if_absent(kind, m.as_str());
        }
    }
    ids
}

/// Canonical external web URLs for ids (the reverse of [`extract_ids_from_urls`]).
pub mod urls {
    use super::ProviderKind;

    pub const IMDB: &str = "https://www.imdb.com/";
    pub const TMDB: &str = "https://www.themoviedb.org/";
    pub const MUSICBRAINZ: &str = "https://musicbrainz.org/";

    fn valid(kind: ProviderKind, id: &str) -> Option<String> {
        kind.normalize(id)
    }

    /// `https://www.imdb.com/title/tt...`
    pub fn imdb_title(id: &str) -> Option<String> {
        Some(format!("{IMDB}title/{}", valid(ProviderKind::Imdb, id)?))
    }

    /// The episode list of one season of a series.
    pub fn imdb_season(series_id: &str, season: Option<u32>) -> Option<String> {
        Some(format!(
            "{IMDB}title/{}/episodes/?season={}",
            valid(ProviderKind::Imdb, series_id)?,
            season?
        ))
    }

    pub fn tmdb_movie(id: &str) -> Option<String> {
        Some(format!("{TMDB}movie/{}", valid(ProviderKind::Tmdb, id)?))
    }

    pub fn tmdb_collection(id: &str) -> Option<String> {
        Some(format!(
            "{TMDB}collection/{}",
            valid(ProviderKind::TmdbCollection, id)?
        ))
    }

    pub fn tmdb_series(id: &str) -> Option<String> {
        Some(format!("{TMDB}tv/{}", valid(ProviderKind::Tmdb, id)?))
    }

    pub fn tmdb_season(series_id: &str, season: Option<u32>) -> Option<String> {
        Some(format!("{}/season/{}", tmdb_series(series_id)?, season?))
    }

    pub fn tmdb_episode(
        series_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Option<String> {
        Some(format!(
            "{}/episode/{}",
            tmdb_season(series_id, season)?,
            episode?
        ))
    }

    /// MusicBrainz page for an album/artist/release-group/track id.
    /// Other provider kinds have no MusicBrainz page.
    pub fn musicbrainz(kind: ProviderKind, id: &str) -> Option<String> {
        let entity = match kind {
            ProviderKind::MusicBrainzAlbum => "release",
            ProviderKind::MusicBrainzAlbumArtist | ProviderKind::MusicBrainzArtist => "artist",
            ProviderKind::MusicBrainzReleaseGroup => "release-group",
            ProviderKind::MusicBrainzTrack => "track",
            _ => return None,
        };
        Some(format!("{MUSICBRAINZ}{entity}/{}", valid(kind, id)?))
    }
}
