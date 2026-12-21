//! SQLite storage: connection pool, pragmas and schema migrations.

use std::{path::Path, time::Duration};

use anyhow::Context;
use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{Connection, Transaction, TransactionBehavior, functions::FunctionFlags};

use crate::error::ApiResult;

#[derive(Clone)]
pub struct Db {
    pool: Pool<SqliteConnectionManager>,
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        {
            // Journal mode is persistent, so set it once before the pool starts handing
            // out connections concurrently.
            let mut conn = Connection::open(path).with_context(|| format!("opening database {}", path.display()))?;
            configure(&mut conn)?;
            conn.pragma_update(None, "journal_mode", "WAL")?;
            migrate(&mut conn)?;
        }
        let manager = SqliteConnectionManager::file(path).with_init(configure);
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get() as u32);
        let pool = Pool::builder()
            .max_size(cores.clamp(4, 12))
            .min_idle(Some(1))
            .idle_timeout(Some(Duration::from_secs(300)))
            .connection_timeout(Duration::from_secs(10))
            .build(manager)?;
        Ok(Self { pool })
    }

    /// Blocking access, for code that already runs off the async runtime.
    pub fn conn(&self) -> anyhow::Result<PooledConnection<SqliteConnectionManager>> {
        Ok(self.pool.get()?)
    }

    /// Runs `f` with a pooled connection on the blocking thread pool, so that SQLite
    /// never stalls a Tokio worker.
    pub async fn call<T, F>(&self, f: F) -> ApiResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> ApiResult<T> + Send + 'static,
    {
        let db = self.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = db.conn()?;
            f(&mut conn)
        })
        .await?
    }

    pub fn optimize(&self) {
        if let Ok(conn) = self.conn() {
            let _ = conn.execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(TRUNCATE);");
        }
    }
}

/// Starts a write transaction that takes the write lock up front. Upgrading a deferred
/// transaction can fail with `SQLITE_BUSY` regardless of the busy timeout.
pub fn write_tx(conn: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Immediate)
}

fn configure(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_millis(5000))?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA synchronous = NORMAL;
         PRAGMA cache_size = -64000;
         PRAGMA temp_store = MEMORY;
         PRAGMA mmap_size = 268435456;",
    )?;
    conn.set_prepared_statement_cache_capacity(128);
    // Seeded pseudo-random sort key: lets `sort=random` be paged without repeats.
    conn.create_scalar_function(
        "seeded_rank",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let (id, seed): (i64, i64) = (ctx.get(0)?, ctx.get(1)?);
            Ok(splitmix64(id as u64 ^ splitmix64(seed as u64)) as i64)
        },
    )
}

fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Current UTC time in the format used by every timestamp column.
pub fn now() -> String {
    timestamp(chrono::Utc::now())
}

pub fn timestamp(at: chrono::DateTime<chrono::Utc>) -> String {
    at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Turns free-form user input into a safe FTS5 query: every word becomes a quoted
/// prefix term. Returns `None` when nothing searchable is left.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(12)
        .map(|t| format!("\"{t}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

fn migrate(conn: &mut Connection) -> anyhow::Result<()> {
    let migrations = [schema_v1(), SCHEMA_V2.to_owned(), SCHEMA_V3.to_owned()];
    let current = conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
    anyhow::ensure!(
        current <= migrations.len(),
        "the database was created by a newer version of Bopfin (schema {current})"
    );
    for (index, sql) in migrations.iter().enumerate().skip(current) {
        let tx = write_tx(conn)?;
        tx.execute_batch(sql).with_context(|| format!("applying migration {}", index + 1))?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// DDL for a full-text index over `columns` of `table`, kept in sync by triggers.
fn fts_index(table: &str, fts: &str, columns: &[&str]) -> String {
    let cols = columns.join(", ");
    let new_cols = columns.iter().map(|c| format!("new.{c}")).collect::<Vec<_>>().join(", ");
    format!(
        "CREATE VIRTUAL TABLE {fts} USING fts5({cols}, tokenize = 'unicode61 remove_diacritics 2', prefix = '1 2 3');
         CREATE TRIGGER {fts}_ai AFTER INSERT ON {table} BEGIN
             INSERT INTO {fts}(rowid, {cols}) VALUES (new.id, {new_cols});
         END;
         CREATE TRIGGER {fts}_ad AFTER DELETE ON {table} BEGIN
             DELETE FROM {fts} WHERE rowid = old.id;
         END;
         CREATE TRIGGER {fts}_au AFTER UPDATE OF {cols} ON {table} BEGIN
             DELETE FROM {fts} WHERE rowid = old.id;
             INSERT INTO {fts}(rowid, {cols}) VALUES (new.id, {new_cols});
         END;\n"
    )
}

fn schema_v1() -> String {
    let mut sql = String::from(SCHEMA_V1);
    sql += &fts_index("media_items", "media_fts", &["title", "genres", "overview"]);
    sql += &fts_index("shows", "shows_fts", &["title", "genres", "overview"]);
    sql += &fts_index("tracks", "tracks_fts", &["title", "artist", "album", "album_artist"]);
    sql += &fts_index("albums", "albums_fts", &["title", "artist"]);
    sql += &fts_index("artists", "artists_fts", &["name"]);
    sql
}

// Ids are AUTOINCREMENT so that they are never reused: cached artwork URLs and stored
// shuffle decks must not silently start pointing at a different item.
//
// `path` columns are relative to the library root. `tmdb_id` is NULL until a lookup was
// attempted, negative when only the id is known (from an NFO) and 0 when nothing was found; `thumb_art` is '' when extraction failed.
// The keyless sources keep track in `online_checked` instead (from schema 3 on).
const SCHEMA_V1: &str = "
CREATE TABLE users (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    username      TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    created_at    TEXT NOT NULL
);
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    expires_at INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX sessions_user ON sessions(user_id);
CREATE INDEX sessions_expiry ON sessions(expires_at);
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE libraries (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    name         TEXT NOT NULL,
    kind         TEXT NOT NULL CHECK (kind IN ('movies', 'tv', 'music')),
    path         TEXT NOT NULL UNIQUE,
    created_at   TEXT NOT NULL,
    last_scan_at TEXT
);
CREATE TABLE artwork (
    hash       TEXT PRIMARY KEY,
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    created_at TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE shows (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id     INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    match_key      TEXT NOT NULL,
    fingerprint    TEXT NOT NULL,
    tmdb_id        INTEGER,
    title          TEXT NOT NULL,
    sort_title     TEXT NOT NULL,
    overview       TEXT,
    year           INTEGER,
    rating         REAL,
    content_rating TEXT,
    genres         TEXT NOT NULL DEFAULT '[]',
    poster_art     TEXT,
    backdrop_art   TEXT,
    added_at       TEXT NOT NULL,
    UNIQUE (library_id, match_key)
);
CREATE TABLE media_items (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id     INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    show_id        INTEGER REFERENCES shows(id) ON DELETE CASCADE,
    kind           TEXT NOT NULL CHECK (kind IN ('movie', 'episode')),
    path           TEXT NOT NULL,
    fingerprint    TEXT NOT NULL,
    tmdb_id        INTEGER,
    title          TEXT NOT NULL,
    sort_title     TEXT NOT NULL,
    overview       TEXT,
    tagline        TEXT,
    year           INTEGER,
    rating         REAL,
    content_rating TEXT,
    genres         TEXT NOT NULL DEFAULT '[]',
    season_number  INTEGER,
    episode_number INTEGER,
    runtime_sec    REAL NOT NULL DEFAULT 0,
    width          INTEGER,
    height         INTEGER,
    video_codec    TEXT,
    pix_fmt        TEXT,
    audio_codec    TEXT,
    audio_channels INTEGER,
    container      TEXT,
    hdr            INTEGER NOT NULL DEFAULT 0,
    file_size      INTEGER NOT NULL,
    poster_art     TEXT,
    backdrop_art   TEXT,
    thumb_art      TEXT,
    added_at       TEXT NOT NULL,
    UNIQUE (library_id, path)
);
CREATE INDEX media_added ON media_items(kind, added_at DESC, id DESC);
CREATE INDEX media_sort ON media_items(kind, sort_title COLLATE NOCASE, id);
CREATE INDEX media_show ON media_items(show_id, season_number, episode_number);
CREATE TABLE media_streams (
    media_id     INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    stream_index INTEGER NOT NULL,
    kind         TEXT NOT NULL CHECK (kind IN ('video', 'audio', 'subtitle')),
    codec        TEXT NOT NULL,
    language     TEXT,
    title        TEXT,
    channels     INTEGER,
    external     INTEGER NOT NULL DEFAULT 0,
    path         TEXT,
    PRIMARY KEY (media_id, stream_index)
) WITHOUT ROWID;
CREATE TABLE media_progress (
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    media_id     INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    position_sec REAL NOT NULL,
    duration_sec REAL,
    completed    INTEGER NOT NULL DEFAULT 0,
    updated_at   TEXT NOT NULL,
    PRIMARY KEY (user_id, media_id)
) WITHOUT ROWID;
CREATE INDEX media_progress_media ON media_progress(media_id);
CREATE INDEX media_progress_recent ON media_progress(user_id, completed, updated_at DESC);
CREATE TABLE media_favorites (
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    media_id   INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    PRIMARY KEY (user_id, media_id)
) WITHOUT ROWID;
CREATE INDEX media_favorites_media ON media_favorites(media_id);

CREATE TABLE artists (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    match_key   TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL,
    sort_name   TEXT NOT NULL,
    album_count INTEGER NOT NULL DEFAULT 0,
    track_count INTEGER NOT NULL DEFAULT 0,
    art_hash    TEXT
);
CREATE INDEX artists_sort ON artists(sort_name COLLATE NOCASE, id);
CREATE TABLE albums (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id      INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    match_key       TEXT NOT NULL,
    title           TEXT NOT NULL,
    sort_title      TEXT NOT NULL,
    artist          TEXT NOT NULL,
    artist_id       INTEGER NOT NULL REFERENCES artists(id),
    artist_inferred INTEGER NOT NULL DEFAULT 0,
    year            INTEGER,
    genre           TEXT,
    track_count     INTEGER NOT NULL DEFAULT 0,
    duration_sec    REAL NOT NULL DEFAULT 0,
    art_hash        TEXT,
    added_at        TEXT NOT NULL,
    UNIQUE (library_id, match_key)
);
CREATE INDEX albums_artist ON albums(artist_id);
CREATE INDEX albums_sort ON albums(sort_title COLLATE NOCASE, id);
CREATE TABLE tracks (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id      INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    path            TEXT NOT NULL,
    fingerprint     TEXT NOT NULL,
    title           TEXT NOT NULL,
    sort_title      TEXT NOT NULL,
    artist          TEXT NOT NULL,
    artist_id       INTEGER NOT NULL REFERENCES artists(id),
    album_artist    TEXT NOT NULL,
    album_artist_id INTEGER NOT NULL REFERENCES artists(id),
    album           TEXT NOT NULL,
    album_id        INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
    genre           TEXT COLLATE NOCASE,
    year            INTEGER,
    track_number    INTEGER,
    disc_number     INTEGER,
    duration_sec    REAL NOT NULL DEFAULT 0,
    bitrate_kbps    INTEGER,
    sample_rate     INTEGER,
    channels        INTEGER,
    codec           TEXT NOT NULL,
    lossless        INTEGER NOT NULL DEFAULT 0,
    file_size       INTEGER NOT NULL,
    art_hash        TEXT,
    added_at        TEXT NOT NULL,
    UNIQUE (library_id, path)
);
CREATE INDEX tracks_title ON tracks(sort_title COLLATE NOCASE, id);
CREATE INDEX tracks_artist_sort ON tracks(artist COLLATE NOCASE, album COLLATE NOCASE, disc_number, track_number, id);
CREATE INDEX tracks_album_sort ON tracks(album COLLATE NOCASE, album_id, disc_number, track_number, id);
CREATE INDEX tracks_added ON tracks(added_at DESC, id DESC);
CREATE INDEX tracks_year ON tracks(year DESC, id);
CREATE INDEX tracks_album ON tracks(album_id, disc_number, track_number);
CREATE INDEX tracks_artist ON tracks(artist_id);
CREATE INDEX tracks_album_artist ON tracks(album_artist_id);
CREATE INDEX tracks_genre ON tracks(genre, artist_id);
CREATE TABLE track_favorites (
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    track_id   INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    PRIMARY KEY (user_id, track_id)
) WITHOUT ROWID;
CREATE INDEX track_favorites_track ON track_favorites(track_id);
CREATE TABLE track_plays (
    user_id        INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    track_id       INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    play_count     INTEGER NOT NULL DEFAULT 0,
    last_played_at TEXT NOT NULL,
    PRIMARY KEY (user_id, track_id)
) WITHOUT ROWID;
CREATE INDEX track_plays_track ON track_plays(track_id);

CREATE TABLE playlists (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX playlists_user ON playlists(user_id);
CREATE TABLE playlist_items (
    id          INTEGER PRIMARY KEY,
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id    INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    UNIQUE (playlist_id, track_id)
);
CREATE INDEX playlist_items_order ON playlist_items(playlist_id, position);
CREATE INDEX playlist_items_track ON playlist_items(track_id);

CREATE TABLE shuffle_sessions (
    id         TEXT PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mode       TEXT NOT NULL,
    seed       INTEGER NOT NULL,
    filter     TEXT NOT NULL,
    deck       BLOB NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX shuffle_sessions_user ON shuffle_sessions(user_id, updated_at DESC);
";

// From here on setup leaves this mark itself.
const SCHEMA_V2: &str = "
INSERT OR IGNORE INTO settings (key, value) SELECT 'initialized', '1' WHERE EXISTS (SELECT 1 FROM users);
";

// Whether the keyless online sources were asked about an item. Existing libraries start at 0,
// so their next scan fills in posters and descriptions without being added again.
const SCHEMA_V3: &str = "
ALTER TABLE shows ADD COLUMN online_checked INTEGER NOT NULL DEFAULT 0;
ALTER TABLE media_items ADD COLUMN online_checked INTEGER NOT NULL DEFAULT 0;
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_safe_fts_queries() {
        assert_eq!(fts_query("AC/DC \"back\""), Some("\"AC\"* \"DC\"* \"back\"*".into()));
        assert_eq!(fts_query("  *()-  "), None);
    }

    #[test]
    fn existing_servers_are_marked_as_initialized() {
        for (users, want) in [(0, false), (1, true)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("t.db");
            let mut conn = Connection::open(&path).unwrap();
            configure(&mut conn).unwrap();
            conn.execute_batch(&schema_v1()).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            for _ in 0..users {
                conn.execute(
                    "INSERT INTO users (username, password_hash, role, created_at) VALUES ('a', '', 'admin', '')",
                    [],
                )
                .unwrap();
            }
            drop(conn);
            let marked = Db::open(&path).unwrap().conn().unwrap().query_row(
                "SELECT EXISTS (SELECT 1 FROM settings WHERE key = 'initialized' AND value = '1')",
                [],
                |r| r.get::<_, bool>(0),
            );
            assert_eq!(marked.unwrap(), want);
        }
    }

    #[test]
    fn existing_items_are_not_yet_checked_online() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let mut conn = Connection::open(&path).unwrap();
        configure(&mut conn).unwrap();
        conn.execute_batch(&schema_v1()).unwrap();
        conn.execute_batch(SCHEMA_V2).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute_batch(
            "INSERT INTO libraries (name, kind, path, created_at) VALUES ('TV', 'tv', '/tv', '');
             INSERT INTO shows (library_id, match_key, fingerprint, title, sort_title, added_at)
                 VALUES (1, 'x', '', 'X', 'X', '');",
        )
        .unwrap();
        drop(conn);
        for _ in 0..2 {
            let db = Db::open(&path).unwrap();
            let conn = db.conn().unwrap();
            let checked: i64 = conn.query_row("SELECT online_checked FROM shows", [], |r| r.get(0)).unwrap();
            assert_eq!(checked, 0);
            assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 3);
        }
    }

    #[test]
    fn migrations_are_idempotent_and_fts_stays_in_sync() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        drop(Db::open(&path).unwrap());
        let db = Db::open(&path).unwrap();
        let conn = db.conn().unwrap();
        let hits = |q: &str| -> i64 {
            conn.query_row("SELECT count(*) FROM artists_fts WHERE artists_fts MATCH ?1", [fts_query(q)], |r| r.get(0))
                .unwrap()
        };
        conn.execute("INSERT INTO artists (match_key, name, sort_name) VALUES ('b', 'Björk', 'Björk')", []).unwrap();
        assert_eq!((hits("bjo"), hits("aphex")), (1, 0));
        conn.execute("UPDATE artists SET name = 'Aphex Twin'", []).unwrap();
        assert_eq!((hits("bjo"), hits("aphex")), (0, 1));
        conn.execute("DELETE FROM artists", []).unwrap();
        assert_eq!(hits("aphex"), 0);
    }
}
