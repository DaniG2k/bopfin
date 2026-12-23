//! Finds items: one query over all the tables that Jellyfin's `/Items` treats as one.
//!
//! Every kind of item contributes a `SELECT` with its id and the sort keys that were asked
//! for. Filters, order and paging then work across kinds, and only the ids on the requested
//! page are loaded in full (see [`super::items::load`]).

use rusqlite::Connection;

use super::{id::ItemId, query::Params};
use crate::{
    db,
    error::ApiResult,
    models::Page,
    queries::{FAVORITE_TRACK, Filter},
};

/// More than any client shows at once. The total is always right, so the rest can be paged.
pub const MAX_ITEMS: usize = 10_000;

/// Which part of a list to return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paging {
    pub start: usize,
    /// Never more than [`MAX_ITEMS`].
    pub limit: usize,
}

impl Default for Paging {
    fn default() -> Self {
        Self { start: 0, limit: MAX_ITEMS }
    }
}

impl Paging {
    /// What a request asks for, or `default` items if it does not limit their number.
    pub fn parse(params: &Params, default: usize) -> ApiResult<Self> {
        let (start, limit) = (params.number("startindex")?, params.number("limit")?);
        Ok(Self { start: start.unwrap_or(0), limit: limit.unwrap_or(default).min(MAX_ITEMS) })
    }

    pub fn slice<T>(self, list: impl IntoIterator<Item = T>) -> Vec<T> {
        list.into_iter().skip(self.start).take(self.limit).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Movie,
    Series,
    Season,
    Episode,
    Artist,
    Album,
    Track,
    Playlist,
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Movie,
        Self::Series,
        Self::Season,
        Self::Episode,
        Self::Artist,
        Self::Album,
        Self::Track,
        Self::Playlist,
    ];

    /// The name of the kind in `Type` and `IncludeItemTypes`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "Movie",
            Self::Series => "Series",
            Self::Season => "Season",
            Self::Episode => "Episode",
            Self::Artist => "MusicArtist",
            Self::Album => "MusicAlbum",
            Self::Track => "Audio",
            Self::Playlist => "Playlist",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str().eq_ignore_ascii_case(name))
    }

    pub fn is_folder(self) -> bool {
        !matches!(self, Self::Movie | Self::Episode | Self::Track)
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Self::Movie | Self::Episode => "Video",
            Self::Track | Self::Playlist => "Audio",
            _ => "Unknown",
        }
    }

    pub fn of(id: ItemId) -> Option<Self> {
        Some(match id {
            ItemId::Movie(_) => Self::Movie,
            ItemId::Show(_) => Self::Series,
            ItemId::Season { .. } => Self::Season,
            ItemId::Episode(_) => Self::Episode,
            ItemId::Artist(_) => Self::Artist,
            ItemId::Album(_) => Self::Album,
            ItemId::Track(_) => Self::Track,
            ItemId::Playlist(_) => Self::Playlist,
            _ => return None,
        })
    }

    fn item(self, id: i64, season_number: i32) -> ItemId {
        match self {
            Self::Movie => ItemId::Movie(id),
            Self::Series => ItemId::Show(id),
            Self::Season => ItemId::Season { show_id: id, season_number },
            Self::Episode => ItemId::Episode(id),
            Self::Artist => ItemId::Artist(id),
            Self::Album => ItemId::Album(id),
            Self::Track => ItemId::Track(id),
            Self::Playlist => ItemId::Playlist(id),
        }
    }

    /// Tables and condition that make up the items of this kind.
    fn from(self) -> (&'static str, &'static str) {
        match self {
            Self::Movie => ("media_items m", "m.kind = 'movie'"),
            Self::Series => ("shows s", "1"),
            Self::Season => (
                "(SELECT show_id, coalesce(season_number, 0) number, max(added_at) added_at FROM media_items
                  WHERE kind = 'episode' AND show_id IS NOT NULL GROUP BY 1, 2) n JOIN shows s ON s.id = n.show_id",
                "1",
            ),
            Self::Episode => ("media_items m LEFT JOIN shows s ON s.id = m.show_id", "m.kind = 'episode'"),
            Self::Artist => ("artists r", "1"),
            Self::Album => ("albums a", "1"),
            Self::Track => ("tracks t", "1"),
            // Playlists are private.
            Self::Playlist => ("playlists p", "p.user_id = ?1"),
        }
    }

    fn id_column(self) -> &'static str {
        match self {
            Self::Movie | Self::Episode => "m.id",
            Self::Series | Self::Season => "s.id",
            Self::Artist => "r.id",
            Self::Album => "a.id",
            Self::Track => "t.id",
            Self::Playlist => "p.id",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Movie | Self::Episode => "m.title",
            Self::Series => "s.title",
            Self::Season => "n.number",
            Self::Artist => "r.name",
            Self::Album => "a.title",
            Self::Track => "t.title",
            Self::Playlist => "p.name",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    DateCreated,
    LastContent,
    Year,
    Rating,
    OfficialRating,
    Random,
    Index,
    ParentIndex,
    DatePlayed,
    PlayCount,
    Runtime,
    Album,
    Artist,
    AlbumArtist,
    SeriesName,
}

impl Sort {
    /// Orders that make no sense here, such as by bitrate, are skipped.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "default" | "sortname" | "name" => Self::Name,
            "datecreated" => Self::DateCreated,
            "datelastcontentadded" => Self::LastContent,
            // Only the year of a release is known.
            "productionyear" | "premieredate" => Self::Year,
            "communityrating" | "criticrating" => Self::Rating,
            "officialrating" => Self::OfficialRating,
            "random" => Self::Random,
            "indexnumber" => Self::Index,
            "parentindexnumber" => Self::ParentIndex,
            "dateplayed" | "seriesdateplayed" => Self::DatePlayed,
            "playcount" | "isplayed" | "isunplayed" => Self::PlayCount,
            "runtime" => Self::Runtime,
            "album" => Self::Album,
            "artist" => Self::Artist,
            "albumartist" => Self::AlbumArtist,
            "seriessortname" => Self::SeriesName,
            _ => return None,
        })
    }

    fn is_text(self) -> bool {
        matches!(self, Self::Name | Self::Album | Self::Artist | Self::AlbumArtist | Self::SeriesName)
    }

    /// The value to sort items of a kind by. `NULL` comes last.
    fn column(self, kind: Kind) -> &'static str {
        use Kind::{Album, Artist, Episode, Movie, Playlist, Season, Series, Track};
        match (self, kind) {
            (Self::Name, Movie) => "m.sort_title",
            // Like Jellyfin: by number, whatever the episodes are called.
            (Self::Name, Episode) => {
                "printf('%04d - %04d - %s', coalesce(m.season_number, 0), coalesce(m.episode_number, 0), m.sort_title)"
            }
            (Self::Name, Season) => "printf('%04d', n.number)",
            (Self::Name | Self::SeriesName, Series) | (Self::SeriesName, Season | Episode) => "s.sort_title",
            (Self::Name, Artist) => "r.sort_name",
            (Self::Name | Self::Album, Album) => "a.sort_title",
            (Self::Name, Track) => "t.sort_title",
            (Self::Name, Playlist) => "p.name",

            (Self::DateCreated | Self::LastContent, Movie | Episode) => "m.added_at",
            (Self::DateCreated, Series) => "s.added_at",
            (Self::LastContent, Series) => {
                "coalesce((SELECT max(added_at) FROM media_items WHERE show_id = s.id), s.added_at)"
            }
            (Self::DateCreated | Self::LastContent, Season) => "n.added_at",
            (Self::DateCreated | Self::LastContent, Album) => "a.added_at",
            (Self::DateCreated | Self::LastContent, Track) => "t.added_at",
            (Self::DateCreated | Self::LastContent, Playlist) => "p.created_at",

            (Self::Year, Movie) => "m.year",
            (Self::Year, Episode) => "coalesce(m.year, s.year)",
            (Self::Year, Series | Season) => "s.year",
            (Self::Year, Album) => "a.year",
            (Self::Year, Track) => "t.year",
            (Self::Rating, Movie | Episode) => "m.rating",
            (Self::Rating, Series) => "s.rating",
            (Self::OfficialRating, Movie | Episode) => "m.content_rating",
            (Self::OfficialRating, Series) => "s.content_rating",

            (Self::Index, Episode) => "m.episode_number",
            (Self::Index, Season) => "n.number",
            (Self::Index, Track) => "t.track_number",
            (Self::ParentIndex, Episode) => "m.season_number",
            (Self::ParentIndex, Track) => "t.disc_number",

            (Self::DatePlayed, Movie | Episode) => {
                "(SELECT updated_at FROM media_progress WHERE user_id = ?1 AND media_id = m.id)"
            }
            (Self::DatePlayed, Series) => {
                "(SELECT max(d.updated_at) FROM media_progress d JOIN media_items e ON e.id = d.media_id
                  WHERE d.user_id = ?1 AND e.show_id = s.id)"
            }
            (Self::DatePlayed, Track) => {
                "(SELECT last_played_at FROM track_plays WHERE user_id = ?1 AND track_id = t.id)"
            }
            (Self::PlayCount, Movie | Episode) => {
                "coalesce((SELECT completed FROM media_progress WHERE user_id = ?1 AND media_id = m.id), 0)"
            }
            (Self::PlayCount, Track) => {
                "coalesce((SELECT play_count FROM track_plays WHERE user_id = ?1 AND track_id = t.id), 0)"
            }

            (Self::Runtime, Movie | Episode) => "m.runtime_sec",
            (Self::Runtime, Album) => "a.duration_sec",
            (Self::Runtime, Track) => "t.duration_sec",
            (Self::Album, Track) => "t.album",
            (Self::Artist, Track) => "t.artist",
            (Self::AlbumArtist, Track) => "t.album_artist",
            (Self::Artist | Self::AlbumArtist, Album) => "a.artist",
            (Self::Artist | Self::AlbumArtist, Artist) => "r.sort_name",
            _ => "NULL",
        }
    }
}

/// Where to look for items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parent {
    #[default]
    Anywhere,
    Library(i64),
    Show(i64),
    Season(i64, i32),
    Artist(i64),
    Album(i64),
    Playlist(i64),
}

#[derive(Clone, Debug, Default)]
pub struct Search {
    pub kinds: Vec<Kind>,
    pub parent: Parent,
    pub text: Option<String>,
    pub starts_with: Option<String>,
    pub starts_at_or_after: Option<String>,
    pub starts_before: Option<String>,
    pub genres: Option<Vec<String>>,
    pub years: Option<Vec<i64>>,
    pub favorite: Option<bool>,
    pub played: Option<bool>,
    pub resumable: bool,
    /// Items by any of these artists, whatever their role.
    pub artists: Option<Vec<i64>>,
    pub album_artists: Option<Vec<i64>>,
    /// Artists who are heard on somebody else's album.
    pub contributing_artists: Option<Vec<i64>>,
    pub albums: Option<Vec<i64>>,
    /// Only artists that albums are filed under.
    pub only_album_artists: bool,
    /// Whether to sort in descending order.
    pub sort: Vec<(Sort, bool)>,
    pub paging: Paging,
}

/// Finds the ids of one page of items, and how many there are in total.
pub fn find(conn: &Connection, user_id: i64, search: &Search) -> ApiResult<Page<ItemId>> {
    if search.kinds.is_empty() {
        return Ok(Page { items: Vec::new(), total: 0 });
    }
    let mut filter = Filter::new(user_id);
    let mut terms = search.sort.clone();
    if terms.is_empty() && matches!(search.parent, Parent::Season(..) | Parent::Album(_)) {
        terms.extend([(Sort::ParentIndex, false), (Sort::Index, false)]);
    }
    if !terms.iter().any(|(sort, _)| *sort == Sort::Name) {
        terms.push((Sort::Name, false));
    }
    let prefix = search.text.as_ref().map(|text| filter.bind(text.to_lowercase()));
    let position = match search.parent {
        Parent::Playlist(id) if search.sort.is_empty() => Some(filter.bind(id)),
        _ => None,
    };
    // Constant for an hour, so that pages fit together without repeats.
    let seed = chrono::Utc::now().timestamp() / 3600 * 1000 + user_id;

    let mut selects = Vec::new();
    for (number, kind) in search.kinds.iter().enumerate() {
        let (tables, condition) = kind.from();
        filter.push(condition);
        restrict(&mut filter, *kind, search)?;
        let (id, title) = (kind.id_column(), kind.title());
        let season = if *kind == Kind::Season { "n.number" } else { "0" };
        // What begins with the text is a better match than what merely contains it.
        let first = match (&prefix, &position) {
            (Some(text), _) => format!("instr(lower({title}), {text}) != 1"),
            (_, Some(list)) => {
                format!("(SELECT position FROM playlist_items WHERE playlist_id = {list} AND track_id = {id})")
            }
            _ => "0".to_owned(),
        };
        let keys = terms.iter().enumerate().map(|(at, (sort, _))| match sort {
            Sort::Random => format!("seeded_rank({id} * 8 + {number}, {seed}) k{at}"),
            sort => format!("{} k{at}", sort.column(*kind)),
        });
        let columns: Vec<String> =
            [format!("{number} kind, {id} id, {season} season, {first} first")].into_iter().chain(keys).collect();
        selects.push(format!("SELECT {} FROM {tables} {}", columns.join(", "), filter.take_where()));
    }
    let union = selects.join(" UNION ALL ");
    // SQLite expects as many arguments as the highest number it sees, and some of them may
    // belong to conditions that turned out not to apply.
    let last = filter.bind(0);
    let total = conn
        .prepare_cached(&format!("SELECT count(*) FROM ({union}) WHERE {last} = 0"))?
        .query_row(filter.params(), |r| r.get(0))?;

    let order: Vec<String> = terms
        .iter()
        .enumerate()
        .map(|(at, (sort, descending))| {
            let collation = if sort.is_text() { "COLLATE NOCASE" } else { "" };
            format!("k{at} {collation} {} NULLS LAST", if *descending { "DESC" } else { "ASC" })
        })
        .collect();
    let limit = filter.bind(i64::try_from(search.paging.limit)?);
    let start = filter.bind(i64::try_from(search.paging.start)?);
    let sql = format!(
        "SELECT kind, id, season FROM ({union}) ORDER BY first, {}, kind, id, season LIMIT {limit} OFFSET {start}",
        order.join(", ")
    );
    let items = conn
        .prepare_cached(&sql)?
        .query_map(filter.params(), |r| Ok(search.kinds[usize::from(r.get::<_, u8>(0)?)].item(r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    Ok(Page { items, total })
}

/// Adds the conditions of a search, in terms of the tables of one kind. What cannot apply to a
/// kind excludes it: an artist has no year, so no artist is from 1992.
fn restrict(filter: &mut Filter, kind: Kind, search: &Search) -> ApiResult<()> {
    use Kind::{Album, Artist, Episode, Movie, Playlist, Season, Series, Track};
    let id = kind.id_column();

    let clause = match (search.parent, kind) {
        (Parent::Anywhere, _) => None,
        // See `restrict_artists`.
        (Parent::Library(_), Artist) => None,
        (Parent::Library(library), _) => {
            let arg = filter.bind(library);
            Some(match kind {
                Movie | Episode => format!("m.library_id = {arg}"),
                Series | Season => format!("s.library_id = {arg}"),
                Album => format!("a.library_id = {arg}"),
                Track => format!("t.library_id = {arg}"),
                Artist | Playlist => "0".to_owned(),
            })
        }
        (Parent::Show(show), Season | Episode) => {
            let arg = filter.bind(show);
            Some(format!("s.id = {arg}"))
        }
        (Parent::Season(show, number), Episode) => {
            let (show, number) = (filter.bind(show), filter.bind(i64::from(number)));
            Some(format!("m.show_id = {show} AND coalesce(m.season_number, 0) = {number}"))
        }
        (Parent::Artist(artist), Album | Track) => {
            let arg = filter.bind(artist);
            Some(match kind {
                Album => format!("a.artist_id = {arg}"),
                _ => format!("{arg} IN (t.artist_id, t.album_artist_id)"),
            })
        }
        (Parent::Album(album), Track) => {
            let arg = filter.bind(album);
            Some(format!("t.album_id = {arg}"))
        }
        (Parent::Playlist(list), Track) => {
            let arg = filter.bind(list);
            Some(format!(
                "t.id IN (SELECT i.track_id FROM playlist_items i JOIN playlists l ON l.id = i.playlist_id
                          WHERE l.id = {arg} AND l.user_id = ?1)"
            ))
        }
        _ => Some("0".to_owned()),
    };
    if let Some(clause) = clause {
        filter.push(clause);
    }

    if let Some(text) = &search.text {
        // Only names: descriptions mention all kinds of things, and nothing would show why.
        let (fts, columns) = match kind {
            Movie | Episode => ("media_fts", "title"),
            Series => ("shows_fts", "title"),
            Artist => ("artists_fts", "name"),
            Album => ("albums_fts", "title artist"),
            Track => ("tracks_fts", "title artist"),
            Season | Playlist => ("", ""),
        };
        match (kind, db::fts_query(text)) {
            (Playlist, _) => {
                let arg = filter.bind(text.to_lowercase());
                filter.push(format!("instr(lower(p.name), {arg}) > 0"));
            }
            (Season, _) | (_, None) => filter.push("0"),
            (_, Some(query)) => {
                let arg = filter.bind(format!("{{{columns}}} : ({query})"));
                filter.push(format!("{id} IN (SELECT rowid FROM {fts} WHERE {fts} MATCH {arg})"));
            }
        }
    }
    let name = if kind == Season { "''" } else { Sort::Name.column(if kind == Episode { Movie } else { kind }) };
    if let Some(text) = &search.starts_with {
        let arg = filter.bind(text.to_lowercase());
        filter.push(format!("instr(lower({name}), {arg}) = 1"));
    }
    for (text, operator) in [(&search.starts_at_or_after, ">="), (&search.starts_before, "<")] {
        if let Some(text) = text {
            let arg = filter.bind(text.clone());
            filter.push(format!("{name} {operator} {arg} COLLATE NOCASE"));
        }
    }

    if kind == Artist {
        restrict_artists(filter, search)?;
    } else if let Some(genres) = &search.genres {
        let arg = filter.bind(serde_json::to_string(genres)?);
        let wanted = |column: &str| is_genre(column, &arg);
        let any = |json: &str| format!("EXISTS (SELECT 1 FROM json_each({json}) g WHERE {})", wanted("g.value"));
        filter.push(match kind {
            Movie => any("m.genres"),
            Episode => any("CASE m.genres WHEN '[]' THEN coalesce(s.genres, '[]') ELSE m.genres END"),
            Series | Season => any("s.genres"),
            Track => wanted("t.genre"),
            Album => format!("EXISTS (SELECT 1 FROM tracks g WHERE g.album_id = a.id AND {})", wanted("g.genre")),
            Artist | Playlist => "0".to_owned(),
        });
    }
    if let Some(years) = &search.years {
        let arg = filter.bind(serde_json::to_string(years)?);
        filter.push(format!("{} IN (SELECT value FROM json_each({arg}))", Sort::Year.column(kind)));
    }

    if let Some(favorite) = search.favorite {
        let is_favorite = match kind {
            Movie | Episode => "EXISTS (SELECT 1 FROM media_favorites WHERE media_id = m.id AND user_id = ?1)",
            Track => FAVORITE_TRACK,
            _ => "0",
        };
        filter.push(if favorite { is_favorite.to_owned() } else { format!("NOT {is_favorite}") });
    }
    if let Some(played) = search.played {
        let watched =
            "EXISTS (SELECT 1 FROM media_progress w WHERE w.user_id = ?1 AND w.completed = 1 AND w.media_id =";
        let heard = "EXISTS (SELECT 1 FROM track_plays w WHERE w.user_id = ?1 AND w.play_count > 0 AND w.track_id =";
        let is_played = match kind {
            Movie | Episode => format!("{watched} m.id)"),
            Series => {
                format!("NOT EXISTS (SELECT 1 FROM media_items e WHERE e.show_id = s.id AND NOT {watched} e.id))")
            }
            Season => format!(
                "NOT EXISTS (SELECT 1 FROM media_items e WHERE e.show_id = s.id
                     AND coalesce(e.season_number, 0) = n.number AND NOT {watched} e.id))"
            ),
            Track => format!("{heard} t.id)"),
            Album => format!("NOT EXISTS (SELECT 1 FROM tracks e WHERE e.album_id = a.id AND NOT {heard} e.id))"),
            Artist | Playlist => "0".to_owned(),
        };
        filter.push(if played { is_played } else { format!("NOT {is_played}") });
    }
    if search.resumable {
        filter.push(match kind {
            Movie | Episode => {
                "EXISTS (SELECT 1 FROM media_progress WHERE user_id = ?1 AND media_id = m.id
                         AND completed = 0 AND position_sec > 0)"
            }
            _ => "0",
        });
    }

    let mut any_of = |ids: &Option<Vec<i64>>, clause: &dyn Fn(&str) -> String| -> ApiResult<()> {
        if let Some(ids) = ids {
            let arg = filter.bind(serde_json::to_string(ids)?);
            filter.push(clause(&format!("IN (SELECT value FROM json_each({arg}))")));
        }
        Ok(())
    };
    let never = || "0".to_owned();
    any_of(&search.artists, &|ids| match kind {
        Track => format!("(t.artist_id {ids} OR t.album_artist_id {ids})"),
        Album => format!("(a.artist_id {ids} OR a.id IN (SELECT album_id FROM tracks WHERE artist_id {ids}))"),
        _ => never(),
    })?;
    any_of(&search.album_artists, &|ids| match kind {
        Track => format!("t.album_artist_id {ids}"),
        Album => format!("a.artist_id {ids}"),
        _ => never(),
    })?;
    any_of(&search.contributing_artists, &|ids| match kind {
        Track => format!("(t.artist_id {ids} AND NOT t.album_artist_id {ids})"),
        Album => format!("(NOT a.artist_id {ids} AND a.id IN (SELECT album_id FROM tracks WHERE artist_id {ids}))"),
        _ => never(),
    })?;
    any_of(&search.albums, &|ids| if kind == Track { format!("t.album_id {ids}") } else { never() })?;
    Ok(())
}

fn is_genre(column: &str, names: &str) -> String {
    format!("{column} COLLATE NOCASE IN (SELECT value FROM json_each({names}))")
}

/// An artist belongs to the libraries and genres of the tracks they are on. All conditions are
/// about the same tracks: an artist with jazz in one library and rock in another has no jazz in
/// the latter. The list is made once, instead of looking through the tracks for every artist.
fn restrict_artists(filter: &mut Filter, search: &Search) -> ApiResult<()> {
    let mut conditions = Vec::new();
    if let Parent::Library(library) = search.parent {
        conditions.push(format!("library_id = {}", filter.bind(library)));
    }
    if let Some(genres) = &search.genres {
        conditions.push(is_genre("genre", &filter.bind(serde_json::to_string(genres)?)));
    }
    if conditions.is_empty() && !search.only_album_artists {
        return Ok(());
    }
    let condition = if conditions.is_empty() { "1".to_owned() } else { conditions.join(" AND ") };
    let roles: &[&str] =
        if search.only_album_artists { &["album_artist_id"] } else { &["artist_id", "album_artist_id"] };
    let lists: Vec<String> = roles.iter().map(|role| format!("SELECT {role} FROM tracks WHERE {condition}")).collect();
    filter.push(format!("r.id IN ({})", lists.join(" UNION ")));
    Ok(())
}

/// Names of the genres of films and shows, or of music, that occur in a library or anywhere.
pub fn genres(conn: &Connection, library: Option<i64>, music: bool, video: bool) -> ApiResult<Vec<String>> {
    let sql = "SELECT min(name) FROM (
             SELECT g.value name FROM media_items m, json_each(m.genres) g
                 WHERE ?2 AND (?1 IS NULL OR m.library_id = ?1)
             UNION SELECT g.value FROM shows s, json_each(s.genres) g WHERE ?2 AND (?1 IS NULL OR s.library_id = ?1)
             UNION SELECT t.genre FROM tracks t
                 WHERE ?3 AND t.genre IS NOT NULL AND (?1 IS NULL OR t.library_id = ?1))
         GROUP BY name COLLATE NOCASE ORDER BY name COLLATE NOCASE";
    let mut stmt = conn.prepare_cached(sql)?;
    Ok(stmt.query_map((library, video, music), |r| r.get(0))?.collect::<Result<_, _>>()?)
}

pub fn years(conn: &Connection, library: Option<i64>) -> ApiResult<Vec<i64>> {
    let sql = "SELECT year FROM media_items WHERE year IS NOT NULL AND (?1 IS NULL OR library_id = ?1)
         UNION SELECT year FROM shows WHERE year IS NOT NULL AND (?1 IS NULL OR library_id = ?1)
         UNION SELECT year FROM albums WHERE year IS NOT NULL AND (?1 IS NULL OR library_id = ?1) ORDER BY 1";
    let mut stmt = conn.prepare_cached(sql)?;
    Ok(stmt.query_map([library], |r| r.get(0))?.collect::<Result<_, _>>()?)
}
