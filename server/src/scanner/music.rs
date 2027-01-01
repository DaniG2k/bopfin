//! Music: tags, covers, and the album and artist rows derived from them.

use std::{
    collections::{HashMap, HashSet},
    sync::atomic::Ordering::Relaxed,
};

use rayon::prelude::*;
use rusqlite::{Connection, Params, Transaction, params};

use super::{
    Scan, pool,
    tree::{FileInfo, Tree},
};
use crate::{
    artwork::Art,
    db::write_tx,
    extract::{self, AudioMeta, VARIOUS_ARTISTS},
    parser::{self, AUDIO_EXTENSIONS},
};

const BATCH: usize = 256;
const COVERS: [&str; 6] = ["cover", "folder", "front", "album", "albumart", "artwork"];
const ARTIST_IMAGES: [&str; 3] = ["artist", "folder", "poster"];
const UNKNOWN_ALBUM: &str = "Unknown Album";

struct Job<'a> {
    file: &'a FileInfo,
    dir: &'a str,
    fingerprint: String,
    has_local_cover: bool,
}

/// Ids resolved so far, so that each artist and album hits the database only once.
#[derive(Default)]
struct Ids {
    artists: HashMap<String, i64>,
    albums: HashMap<String, i64>,
}

impl Scan<'_> {
    pub(super) fn scan_music(&self, tree: &Tree) -> anyhow::Result<()> {
        let known = self.known(&*self.app.db.conn()?, "tracks")?;
        let mut seen: HashSet<&str> = HashSet::new();
        let mut jobs = Vec::new();
        let mut covers: HashMap<&str, Option<Art>> = HashMap::new();
        for (dir, entry) in &tree.dirs {
            let local = local_cover(tree, dir);
            for file in entry.with_ext(AUDIO_EXTENSIONS).filter(|f| f.size > 0) {
                seen.insert(&file.rel);
                self.app.scan.files_scanned.fetch_add(1, Relaxed);
                let cover = local.map_or_else(String::new, |c| format!("{}|{}", c.name, c.stamp()));
                let fingerprint = format!("2|{}|{cover}", file.stamp());
                if known.get(&file.rel).is_some_and(|(_, old)| *old == fingerprint) {
                    continue;
                }
                // A cover in the folder is read once instead of once per track.
                let imported = covers
                    .entry(dir)
                    .or_insert_with(|| local.and_then(|c| self.app.artwork.import(&self.root.join(&c.rel))));
                jobs.push(Job { file, dir, fingerprint, has_local_cover: imported.is_some() });
            }
        }

        let pool = pool(16)?;
        let mut ids = Ids::default();
        for batch in jobs.chunks(BATCH) {
            self.app.scan.check_cancelled()?;
            let records: Vec<(AudioMeta, Option<Art>)> = pool.install(|| {
                batch
                    .par_iter()
                    .map(|job| {
                        self.app.scan.visiting(&job.file.rel);
                        let path = self.root.join(&job.file.rel);
                        let mut meta =
                            extract::read_audio(&path, &job.file.rel, !job.has_local_cover, &self.app.ffmpeg);
                        let embedded = meta.cover.take().and_then(|data| self.app.artwork.store(&data).ok().flatten());
                        (meta, embedded)
                    })
                    .collect()
            });
            let mut conn = self.app.db.conn()?;
            let tx = write_tx(&mut conn)?;
            self.library_exists(&tx)?;
            for (job, (meta, embedded)) in batch.iter().zip(&records) {
                let art = embedded.as_ref().or_else(|| covers.get(job.dir)?.as_ref());
                self.write_track(&tx, job, meta, art, &mut ids)?;
            }
            tx.commit()?;
            for job in batch {
                self.count_write(&known, &job.file.rel);
            }
        }
        self.remove_missing("tracks", &known, &seen, tree)?;

        let mut conn = self.app.db.conn()?;
        // Reading files takes a while, so it is done before anyone else is kept from writing.
        let images = self.artist_images(&conn, tree)?;
        let tx = write_tx(&mut conn)?;
        refresh_albums(&tx, Albums::Library(self.library))?;
        refresh_artists(&tx)?;
        for (key, art) in &images {
            art.record(&tx)?;
            tx.execute("UPDATE artists SET art_hash = ?2 WHERE match_key = ?1", (key, &art.hash))?;
        }
        tx.commit()?;
        Ok(())
    }

    fn write_track(
        &self,
        tx: &Transaction,
        job: &Job,
        meta: &AudioMeta,
        art: Option<&Art>,
        ids: &mut Ids,
    ) -> anyhow::Result<()> {
        if let Some(art) = art {
            art.record(tx)?;
        }
        let added_at = self.added_at(job.file.mtime_ns);
        let artist_id = artist(tx, &mut ids.artists, &meta.artist)?;
        let album_dir = parser::album_dir(job.dir);
        // Without an album artist, the folder decides which tracks belong together; the
        // real artist is worked out once the whole album is known.
        let inferred = meta.album_artist.is_none() && meta.album.is_some() && !album_dir.is_empty();
        let album_artist = meta.album_artist.as_deref().unwrap_or(&meta.artist);
        let album_artist_id = artist(tx, &mut ids.artists, album_artist)?;
        let album = meta.album.as_deref().unwrap_or(UNKNOWN_ALBUM);
        let scope =
            if inferred { format!("dir:{album_dir}") } else { format!("artist:{}", parser::match_key(album_artist)) };
        let key = format!("{scope}\u{1f}{}", parser::match_key(album));
        let album_id = match ids.albums.get(&key) {
            Some(id) => *id,
            None => {
                let id = tx
                    .prepare_cached(
                        "INSERT INTO albums (library_id, match_key, title, sort_title, artist, artist_id, artist_inferred, added_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT (library_id, match_key) DO UPDATE SET
                             title = excluded.title, sort_title = excluded.sort_title, artist_inferred = excluded.artist_inferred
                         RETURNING id",
                    )?
                    .query_row(
                        params![
                            self.library,
                            key,
                            album,
                            parser::sort_title(album),
                            album_artist,
                            album_artist_id,
                            inferred,
                            added_at
                        ],
                        |r| r.get(0),
                    )?;
                ids.albums.insert(key, id);
                id
            }
        };
        tx.prepare_cached(
            "INSERT INTO tracks (library_id, path, fingerprint, title, sort_title, artist, artist_id, album_artist,
                 album_artist_id, album, album_id, genre, year, track_number, disc_number, duration_sec, bitrate_kbps,
                 sample_rate, channels, codec, lossless, file_size, art_hash, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                 ?23, ?24)
             ON CONFLICT (library_id, path) DO UPDATE SET
                 fingerprint = excluded.fingerprint, title = excluded.title, sort_title = excluded.sort_title,
                 artist = excluded.artist, artist_id = excluded.artist_id, album_artist = excluded.album_artist,
                 album_artist_id = excluded.album_artist_id, album = excluded.album, album_id = excluded.album_id,
                 genre = excluded.genre, year = excluded.year, track_number = excluded.track_number,
                 disc_number = excluded.disc_number, duration_sec = excluded.duration_sec,
                 bitrate_kbps = excluded.bitrate_kbps, sample_rate = excluded.sample_rate,
                 channels = excluded.channels, codec = excluded.codec, lossless = excluded.lossless,
                 file_size = excluded.file_size, art_hash = excluded.art_hash",
        )?
        .execute(params![
            self.library,
            job.file.rel,
            job.fingerprint,
            meta.title,
            parser::sort_title(&meta.title),
            meta.artist,
            artist_id,
            album_artist,
            album_artist_id,
            album,
            album_id,
            meta.genre,
            meta.year,
            meta.track_number,
            meta.disc_number,
            meta.duration_sec,
            meta.bitrate_kbps,
            meta.sample_rate,
            meta.channels,
            meta.codec,
            meta.lossless,
            job.file.size as i64,
            art.map(|a| &a.hash),
            added_at,
        ])?;
        Ok(())
    }

    /// `Artist/artist.jpg` next to the album folders overrides the album cover. Returns the
    /// images of all known artists by their key.
    fn artist_images(&self, conn: &Connection, tree: &Tree) -> anyhow::Result<Vec<(String, Art)>> {
        let various_artists = parser::match_key(VARIOUS_ARTISTS);
        let mut images = Vec::new();
        for (dir, entry) in tree.dirs.iter().filter(|(dir, _)| !dir.is_empty()) {
            let has_tracks = entry.with_ext(AUDIO_EXTENSIONS).next().is_some();
            // In a folder with tracks, `folder.jpg` is the album's cover.
            let names = if has_tracks { &ARTIST_IMAGES[..1] } else { &ARTIST_IMAGES[..] };
            let Some(image) = entry.image(names) else { continue };
            let key = parser::match_key(parser::split_dir(dir).1);
            // That one may only be created when the artists of albums are worked out.
            let exists = key == various_artists
                || conn.prepare_cached("SELECT 1 FROM artists WHERE match_key = ?1")?.exists([&key])?;
            if exists && let Some(art) = self.app.artwork.import(&self.root.join(&image.rel)) {
                images.push((key, art));
            }
        }
        Ok(images)
    }
}

/// Cover image for the tracks in `dir`; disc folders share the one of their album.
fn local_cover<'t>(tree: &'t Tree, dir: &str) -> Option<&'t FileInfo> {
    let find = |dir: &str| if dir.is_empty() { None } else { tree.dirs.get(dir)?.image(&COVERS) };
    find(dir).or_else(|| find(parser::album_dir(dir)))
}

fn artist(tx: &Connection, cache: &mut HashMap<String, i64>, name: &str) -> anyhow::Result<i64> {
    let key = parser::match_key(name);
    if let Some(id) = cache.get(&key) {
        return Ok(*id);
    }
    tx.prepare_cached("INSERT OR IGNORE INTO artists (match_key, name, sort_name) VALUES (?1, ?2, ?3)")?.execute((
        &key,
        name,
        parser::sort_title(name),
    ))?;
    let id = tx.prepare_cached("SELECT id FROM artists WHERE match_key = ?1")?.query_row([&key], |r| r.get(0))?;
    cache.insert(key, id);
    Ok(id)
}

enum Albums {
    Library(i64),
    One(i64),
}

/// A compilation can gain a different majority artist when a song disappears.
/// Include both its old and new album artist in the totals.
pub(crate) fn refresh_after_deletion(
    tx: &Transaction,
    album: i64,
    artist: i64,
    album_artist: i64,
) -> anyhow::Result<()> {
    refresh_albums(tx, Albums::One(album))?;
    refresh_selected_artists(
        tx,
        "id IN (?1, ?2, (SELECT artist_id FROM albums WHERE id = ?3))",
        (artist, album_artist, album),
    )?;
    Ok(())
}

/// Albums without an album artist tag get the artist of most of their tracks, or
/// "Various Artists" when nobody dominates.
fn infer_album_artists(tx: &Transaction, column: &str, id: i64) -> anyhow::Result<()> {
    struct Tally {
        total: i64,
        top: (i64, i64, String),
    }
    let mut albums: HashMap<i64, Tally> = HashMap::new();
    {
        let mut stmt = tx.prepare(&format!(
            "SELECT t.album_id, t.artist_id, r.name, count(*) FROM tracks t
             JOIN albums a ON a.id = t.album_id JOIN artists r ON r.id = t.artist_id
             WHERE a.{column} = ?1 AND a.artist_inferred = 1 GROUP BY t.album_id, t.artist_id ORDER BY t.artist_id",
        ))?;
        let mut rows = stmt.query([id])?;
        while let Some(row) = rows.next()? {
            let (album, artist, name, count): (i64, i64, String, i64) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            let tally = albums.entry(album).or_insert_with(|| Tally { total: 0, top: (0, 0, String::new()) });
            tally.total += count;
            if count > tally.top.0 {
                tally.top = (count, artist, name);
            }
        }
    }
    let mut cache = HashMap::new();
    for (album, Tally { total, top: (count, id, name) }) in albums {
        let (id, name) = if count * 2 > total {
            (id, name)
        } else {
            (artist(tx, &mut cache, VARIOUS_ARTISTS)?, VARIOUS_ARTISTS.to_owned())
        };
        tx.prepare_cached(
            "UPDATE albums SET artist_id = ?2, artist = ?3 WHERE id = ?1 AND (artist_id != ?2 OR artist != ?3)",
        )?
        .execute((album, id, name))?;
    }
    tx.execute(
        &format!(
            "UPDATE tracks SET album_artist = a.artist, album_artist_id = a.artist_id FROM albums a
             WHERE a.id = tracks.album_id AND a.{column} = ?1 AND a.artist_inferred = 1
                 AND (tracks.album_artist_id != a.artist_id OR tracks.album_artist != a.artist)"
        ),
        [id],
    )?;
    Ok(())
}

fn refresh_albums(tx: &Transaction, albums: Albums) -> anyhow::Result<()> {
    let (column, id) = match albums {
        Albums::Library(library) => ("library_id", library),
        Albums::One(album) => ("id", album),
    };
    infer_album_artists(tx, column, id)?;
    tx.execute(
        &format!(
            "DELETE FROM albums WHERE {column} = ?1
             AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = albums.id)"
        ),
        [id],
    )?;
    tx.execute(
        &format!(
            "UPDATE albums SET
                 track_count = (SELECT count(*) FROM tracks t WHERE t.album_id = albums.id),
                 duration_sec = (SELECT sum(duration_sec) FROM tracks t WHERE t.album_id = albums.id),
                 year = (SELECT max(year) FROM tracks t WHERE t.album_id = albums.id),
                 added_at = (SELECT max(added_at) FROM tracks t WHERE t.album_id = albums.id),
                 genre = (SELECT genre FROM tracks t WHERE t.album_id = albums.id AND genre IS NOT NULL
                          GROUP BY genre ORDER BY count(*) DESC, genre LIMIT 1),
                 art_hash = (SELECT art_hash FROM tracks t WHERE t.album_id = albums.id AND art_hash IS NOT NULL
                             GROUP BY art_hash ORDER BY count(*) DESC, art_hash LIMIT 1)
             WHERE {column} = ?1"
        ),
        [id],
    )?;
    Ok(())
}

/// Recomputes artist totals and drops artists nothing refers to any more.
pub fn refresh_artists(conn: &Connection) -> rusqlite::Result<()> {
    refresh_selected_artists(conn, "1", ())
}

fn refresh_selected_artists(conn: &Connection, selected: &str, args: impl Params + Copy) -> rusqlite::Result<()> {
    conn.execute(
        &format!(
            "UPDATE artists SET
                 album_count = (SELECT count(*) FROM albums a WHERE a.artist_id = artists.id),
                 track_count = (SELECT count(*) FROM tracks t
                                WHERE t.artist_id = artists.id OR t.album_artist_id = artists.id)
             WHERE {selected}"
        ),
        args,
    )?;
    conn.execute(&format!("DELETE FROM artists WHERE album_count = 0 AND track_count = 0 AND {selected}"), args)?;
    conn.execute(
        &format!(
            "UPDATE artists SET art_hash = coalesce(
                 (SELECT a.art_hash FROM albums a WHERE a.artist_id = artists.id AND a.art_hash IS NOT NULL
                  ORDER BY a.year DESC, a.id LIMIT 1),
                 (SELECT a.art_hash FROM tracks t JOIN albums a ON a.id = t.album_id
                  WHERE t.artist_id = artists.id AND a.art_hash IS NOT NULL LIMIT 1))
             WHERE art_hash IS NULL AND {selected}"
        ),
        args,
    )?;
    Ok(())
}
