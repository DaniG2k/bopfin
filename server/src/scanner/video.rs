//! Movies and TV shows.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    sync::atomic::Ordering::Relaxed,
};

use rayon::prelude::*;
use rusqlite::{Transaction, params};
use sable_metadata::model::ImageKind;
use sha2::{Digest, Sha256};

use super::{
    Scan, pool,
    tree::{FileInfo, Tree},
};
use crate::{
    artwork::Art,
    db::write_tx,
    ffmpeg::Probe,
    models::LibraryKind,
    nfo::{self, Nfo},
    parser::{self, EpisodeName, MovieName, SUBTITLE_EXTENSIONS, VIDEO_EXTENSIONS},
};

/// Small, so that progress is visible and nothing much is lost when interrupted.
const BATCH: usize = 24;
/// Ends the stored fingerprint of a file that ffprobe could not read. That may have been the
/// fault of a busy disk or a broken network share, so the next scan tries again.
const UNPROBED: &str = "?";
const POSTERS: [&str; 5] = ["poster", "folder", "cover", "movie", "default"];
const BACKDROPS: [&str; 4] = ["fanart", "backdrop", "background", "art"];
const SUBTITLE_DIRS: [&str; 5] = ["Subs", "subs", "Subtitles", "subtitles", "SUBS"];

/// A video file that is new or changed, with everything found next to it.
struct Job<'a> {
    file: &'a FileInfo,
    fingerprint: String,
    /// Nothing has changed, but ffprobe failed the last time.
    retry: bool,
    name: Name,
    sidecars: Sidecars<'a>,
}

enum Name {
    Movie(MovieName),
    Episode { name: EpisodeName, show: String },
}

#[derive(Default)]
struct Sidecars<'a> {
    nfo: Option<&'a FileInfo>,
    poster: Option<&'a FileInfo>,
    backdrop: Option<&'a FileInfo>,
    thumb: Option<&'a FileInfo>,
    /// File and the part of its name that describes the track.
    subtitles: Vec<(&'a FileInfo, String)>,
}

struct Record<'a> {
    job: &'a Job<'a>,
    nfo: Nfo,
    poster: Option<Art>,
    backdrop: Option<Art>,
    thumb: Option<Art>,
    /// `None` if ffprobe failed or is not installed.
    probe: Option<Probe>,
}

struct Show {
    title: String,
    year: Option<i64>,
    dir: Option<String>,
    mtime_ns: i64,
    tmdb_id: Option<i64>,
}

impl Scan<'_> {
    pub(super) fn scan_videos(&self, kind: LibraryKind, tree: &Tree) -> anyhow::Result<()> {
        let known = self.known(&*self.app.db.conn()?, "media_items")?;
        let probing = self.app.ffmpeg.probe_available;
        let is_show_dir = |dir: &str| tree.file(dir, "tvshow.nfo").is_some();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut shows: BTreeMap<String, Show> = BTreeMap::new();
        let mut jobs = Vec::new();

        for (dir, entry) in &tree.dirs {
            let videos: Vec<&FileInfo> =
                entry.with_ext(VIDEO_EXTENSIONS).filter(|f| f.size > 0 && !parser::is_extra(&f.rel)).collect();
            for file in &videos {
                seen.insert(&file.rel);
                self.app.scan.files_scanned.fetch_add(1, Relaxed);
                let only = videos.len() == 1;
                let name = if kind == LibraryKind::Tv {
                    let name = parser::parse_episode(&file.rel, is_show_dir);
                    let key = format!(
                        "{}|{}",
                        parser::match_key(&name.show_title),
                        name.show_year.map(|y| y.to_string()).unwrap_or_default()
                    );
                    shows.entry(key.clone()).or_insert_with(|| Show {
                        title: name.show_title.clone(),
                        year: name.show_year,
                        dir: name.show_dir.clone(),
                        mtime_ns: file.mtime_ns,
                        tmdb_id: name.tmdb_id,
                    });
                    Name::Episode { name, show: key }
                } else {
                    Name::Movie(parser::parse_movie(&file.rel, only))
                };
                let dedicated = !dir.is_empty()
                    && match &name {
                        Name::Movie(movie) => only || movie.from_folder,
                        Name::Episode { .. } => false,
                    };
                let episode = kind == LibraryKind::Tv;
                let sidecars = find_sidecars(tree, dir, file, dedicated, episode);
                let fingerprint = fingerprint(file, &name, &sidecars, probing);
                let old = known.get(&file.rel).map(|(_, old)| old.as_str());
                if old != Some(&fingerprint) {
                    let retry = old.and_then(|old| old.strip_suffix(UNPROBED)) == Some(&fingerprint);
                    jobs.push(Job { file, fingerprint, retry, name, sidecars });
                }
            }
        }

        let show_ids = self.write_shows(tree, &shows)?;
        let pool = pool(6)?;
        for batch in jobs.chunks(BATCH) {
            self.app.scan.check_cancelled()?;
            let records: Vec<Record> = pool.install(|| batch.par_iter().filter_map(|job| self.inspect(job)).collect());
            if records.is_empty() {
                continue;
            }
            let mut conn = self.app.db.conn()?;
            let tx = write_tx(&mut conn)?;
            self.library_exists(&tx)?;
            for record in &records {
                self.write_video(&tx, record, &show_ids)?;
            }
            tx.commit()?;
            for record in &records {
                self.count_write(&known, &record.job.file.rel);
            }
        }

        self.remove_missing("media_items", &known, &seen, tree)?;
        self.app.db.conn()?.execute(
            "DELETE FROM shows WHERE library_id = ?1 AND NOT EXISTS (SELECT 1 FROM media_items m WHERE m.show_id = shows.id)",
            [self.library],
        )?;
        Ok(())
    }

    fn import(&self, file: Option<&FileInfo>) -> Option<Art> {
        self.app.artwork.import(&self.root.join(&file?.rel))
    }

    fn read_nfo(&self, file: Option<&FileInfo>) -> Nfo {
        let Some(file) = file else { return Nfo::default() };
        let read = || -> std::io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            std::fs::File::open(self.root.join(&file.rel))?.take(nfo::MAX_BYTES + 1).read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        read().map(|bytes| nfo::parse(&bytes)).unwrap_or_default()
    }

    /// The slow part: reads sidecars and runs ffprobe. Runs on several threads. Returns
    /// `None` when there is nothing to write, because another attempt has failed as well.
    fn inspect<'j>(&self, job: &'j Job<'j>) -> Option<Record<'j>> {
        self.app.scan.visiting(&job.file.rel);
        let ffmpeg = &self.app.ffmpeg;
        let probe = ffmpeg.probe_available.then(|| ffmpeg.probe(&self.root.join(&job.file.rel)));
        let probe = probe
            .and_then(|result| result.inspect_err(|err| tracing::warn!("cannot probe {}: {err:#}", job.file.rel)).ok());
        if job.retry && probe.is_none() {
            return None;
        }
        Some(Record {
            job,
            nfo: self.read_nfo(job.sidecars.nfo),
            poster: self.import(job.sidecars.poster),
            backdrop: self.import(job.sidecars.backdrop),
            thumb: self.import(job.sidecars.thumb),
            probe,
        })
    }

    fn write_shows(&self, tree: &Tree, shows: &BTreeMap<String, Show>) -> anyhow::Result<HashMap<String, i64>> {
        let mut conn = self.app.db.conn()?;
        let mut ids: HashMap<String, i64> = HashMap::new();
        let mut fingerprints: HashMap<String, String> = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT match_key, id, fingerprint FROM shows WHERE library_id = ?1")?;
            let mut rows = stmt.query([self.library])?;
            while let Some(row) = rows.next()? {
                let key: String = row.get(0)?;
                ids.insert(key.clone(), row.get(1)?);
                fingerprints.insert(key, row.get(2)?);
            }
        }
        for (key, show) in shows {
            let dir = show.dir.as_deref().and_then(|d| tree.dirs.get(d));
            let nfo = dir.and_then(|d| d.get("tvshow.nfo"));
            let image = |names: &[&str], kind| dir.and_then(|d| d.image(names).or_else(|| d.artwork(None, kind)));
            let poster = image(&POSTERS, ImageKind::Primary);
            let backdrop = image(&BACKDROPS, ImageKind::Backdrop);
            let files = [nfo, poster, backdrop].map(|f| f.map_or_else(|| "-".into(), FileInfo::stamp));
            let stamp = format!("2;{};{:?}", files.join(";"), show.tmdb_id);
            if fingerprints.get(key) == Some(&stamp) {
                continue;
            }
            let (nfo, poster, backdrop) = (self.read_nfo(nfo), self.import(poster), self.import(backdrop));
            let title = nfo.title.as_deref().unwrap_or(&show.title);
            let tx = write_tx(&mut conn)?;
            self.library_exists(&tx)?;
            for art in [&poster, &backdrop].into_iter().flatten() {
                art.record(&tx)?;
            }
            let id = tx
                .prepare_cached(
                    "INSERT INTO shows (library_id, match_key, fingerprint, tmdb_id, title, sort_title, overview, year,
                         rating, content_rating, genres, poster_art, backdrop_art, added_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                     ON CONFLICT (library_id, match_key) DO UPDATE SET
                         fingerprint = excluded.fingerprint, tmdb_id = excluded.tmdb_id, title = excluded.title,
                         sort_title = excluded.sort_title, overview = excluded.overview, year = excluded.year,
                         rating = excluded.rating, content_rating = excluded.content_rating, genres = excluded.genres,
                         poster_art = excluded.poster_art, backdrop_art = excluded.backdrop_art, online_checked = 0
                     RETURNING id",
                )?
                .query_row(
                    params![
                        self.library,
                        key,
                        stamp,
                        nfo.tmdb_id.or(show.tmdb_id).map(|id| -id),
                        title,
                        nfo.sort_title.clone().unwrap_or_else(|| parser::sort_title(title)),
                        nfo.overview,
                        nfo.year.or(show.year),
                        nfo.rating,
                        nfo.content_rating,
                        serde_json::to_string(&nfo.genres)?,
                        poster.map(|a| a.hash),
                        backdrop.map(|a| a.hash),
                        self.added_at(show.mtime_ns),
                    ],
                    |r| r.get(0),
                )?;
            tx.commit()?;
            ids.insert(key.clone(), id);
        }
        Ok(ids)
    }

    fn write_video(&self, tx: &Transaction, record: &Record, show_ids: &HashMap<String, i64>) -> anyhow::Result<()> {
        let Record { job, nfo, poster, backdrop, thumb, probe } = record;
        for art in [poster, backdrop, thumb].into_iter().flatten() {
            art.record(tx)?;
        }
        let (kind, show_id, title, year, season, episode, tmdb_id) = match &job.name {
            Name::Movie(movie) => (
                "movie",
                None,
                nfo.title.clone().unwrap_or_else(|| movie.title.clone()),
                nfo.year.or(movie.year),
                None,
                None,
                nfo.tmdb_id.or(movie.tmdb_id),
            ),
            Name::Episode { name, show } => {
                // The file name is authoritative; the NFO only helps when it has no number.
                let (season, episode) = match name.episode {
                    Some(episode) => (name.season, Some(episode)),
                    None => (nfo.season.unwrap_or(name.season), nfo.episode),
                };
                let title = nfo.title.clone().or_else(|| name.title.clone()).unwrap_or_else(|| match episode {
                    Some(n) => format!("Episode {n}"),
                    None => name.show_title.clone(),
                });
                ("episode", show_ids.get(show).copied(), title, nfo.year, Some(season), episode, nfo.tmdb_id)
            }
        };
        let hash = |art: &Option<Art>| art.as_ref().map(|a| a.hash.clone());
        let video = probe.as_ref().and_then(|p| p.video.as_ref());
        let audio = probe.as_ref().and_then(Probe::audio);
        let runtime = probe.as_ref().map(|p| p.duration_sec).filter(|d| *d > 0.0);
        let runtime = runtime.unwrap_or_else(|| nfo.runtime_min.unwrap_or(0.0) * 60.0);
        let failed = probe.is_none() && self.app.ffmpeg.probe_available;
        let fingerprint = format!("{}{}", job.fingerprint, if failed { UNPROBED } else { "" });
        // Without a result (?31), an item keeps what an earlier probe has found out.
        let id: i64 = tx
            .prepare_cached(
                "INSERT INTO media_items (library_id, show_id, kind, path, fingerprint, tmdb_id, title, sort_title,
                     overview, tagline, year, rating, content_rating, genres, season_number, episode_number, runtime_sec,
                     width, height, video_codec, pix_fmt, audio_codec, audio_channels, container, hdr, file_size,
                     poster_art, backdrop_art, thumb_art, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21,
                     ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)
                 ON CONFLICT (library_id, path) DO UPDATE SET
                     show_id = excluded.show_id, kind = excluded.kind, fingerprint = excluded.fingerprint,
                     tmdb_id = excluded.tmdb_id, title = excluded.title, sort_title = excluded.sort_title,
                     overview = excluded.overview, tagline = excluded.tagline, year = excluded.year,
                     rating = excluded.rating, content_rating = excluded.content_rating, genres = excluded.genres,
                     season_number = excluded.season_number, episode_number = excluded.episode_number,
                     runtime_sec = iif(?31 OR runtime_sec = 0, excluded.runtime_sec, runtime_sec),
                     width = iif(?31, excluded.width, width), height = iif(?31, excluded.height, height),
                     video_codec = iif(?31, excluded.video_codec, video_codec),
                     pix_fmt = iif(?31, excluded.pix_fmt, pix_fmt),
                     audio_codec = iif(?31, excluded.audio_codec, audio_codec),
                     audio_channels = iif(?31, excluded.audio_channels, audio_channels),
                     hdr = iif(?31, excluded.hdr, hdr),
                     container = excluded.container, file_size = excluded.file_size,
                     poster_art = excluded.poster_art, backdrop_art = excluded.backdrop_art,
                     thumb_art = excluded.thumb_art, online_checked = 0
                 RETURNING id",
            )?
            .query_row(
                params![
                    self.library,
                    show_id,
                    kind,
                    job.file.rel,
                    fingerprint,
                    tmdb_id.map(|id| -id),
                    title,
                    nfo.sort_title.clone().unwrap_or_else(|| parser::sort_title(&title)),
                    nfo.overview,
                    nfo.tagline,
                    year,
                    nfo.rating,
                    nfo.content_rating,
                    serde_json::to_string(&nfo.genres)?,
                    season,
                    episode,
                    runtime,
                    video.and_then(|v| v.width),
                    video.and_then(|v| v.height),
                    video.map(|v| &v.codec),
                    video.and_then(|v| v.pix_fmt.as_ref()),
                    audio.map(|a| &a.codec),
                    audio.and_then(|a| a.channels),
                    parser::split_ext(&job.file.name).1,
                    video.is_some_and(|v| v.hdr),
                    job.file.size as i64,
                    hash(poster),
                    hash(backdrop),
                    hash(thumb),
                    self.added_at(job.file.mtime_ns),
                    probe.is_some(),
                ],
                |r| r.get(0),
            )?;

        tx.prepare_cached("DELETE FROM media_streams WHERE media_id = ?1 AND (?2 OR external = 1)")?
            .execute((id, probe.is_some()))?;
        let mut next: i64 = tx
            .prepare_cached("SELECT coalesce(max(stream_index) + 1, 0) FROM media_streams WHERE media_id = ?1")?
            .query_row([id], |r| r.get(0))?;
        let mut insert = tx.prepare_cached(
            "INSERT INTO media_streams (media_id, stream_index, kind, codec, language, title, channels, external, path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        for s in probe.iter().flat_map(|p| &p.streams) {
            let language = s.language.as_deref().map(|l| parser::language_code(l).unwrap_or(l));
            insert.execute(params![
                id,
                s.index,
                s.kind,
                s.codec,
                language,
                s.title,
                s.channels,
                false,
                None::<String>
            ])?;
            next = next.max(s.index + 1);
        }
        for (index, (file, suffix)) in (next..).zip(&job.sidecars.subtitles) {
            let name = parser::parse_subtitle(suffix);
            let codec = match parser::split_ext(&file.name).1.as_str() {
                "srt" => "subrip".to_owned(),
                "vtt" => "webvtt".to_owned(),
                other => other.to_owned(),
            };
            insert.execute(params![
                id,
                index,
                "subtitle",
                codec,
                name.language,
                name.title,
                None::<i64>,
                true,
                file.rel
            ])?;
        }
        Ok(())
    }

    /// Grabs a frame for every episode without a still, and every movie that lacks a poster or a
    /// backdrop, so that each has a picture in landscape format.
    pub(super) fn extract_thumbnails(&self) -> anyhow::Result<()> {
        if !self.app.ffmpeg.available {
            return Ok(());
        }
        let todo: Vec<(i64, String, f64)> = self
            .app
            .db
            .conn()?
            .prepare(
                "SELECT id, path, runtime_sec FROM media_items
                 WHERE library_id = ?1 AND thumb_art IS NULL
                     AND (kind = 'episode' OR poster_art IS NULL OR backdrop_art IS NULL)
                 ORDER BY id DESC",
            )?
            .query_map([self.library], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let pool = pool(3)?;
        for batch in todo.chunks(BATCH / 2) {
            self.app.scan.check_cancelled()?;
            let frames: Vec<(i64, Option<Art>)> = pool.install(|| {
                batch
                    .par_iter()
                    .map(|(id, rel, runtime)| {
                        self.app.scan.visiting(rel);
                        let frame = self.app.ffmpeg.thumbnail(&self.root.join(rel), *runtime, 1280);
                        if let Err(err) = &frame {
                            tracing::debug!("no thumbnail for {rel}: {err:#}");
                        }
                        (*id, frame.ok().and_then(|data| self.app.artwork.store(&data).ok().flatten()))
                    })
                    .collect()
            });
            let mut conn = self.app.db.conn()?;
            let tx = write_tx(&mut conn)?;
            for (id, art) in frames {
                if let Some(art) = &art {
                    art.record(&tx)?;
                }
                // An empty string marks a failed attempt, which is not repeated until
                // the file changes.
                let hash = art.map(|a| a.hash).unwrap_or_default();
                tx.execute("UPDATE media_items SET thumb_art = ?2 WHERE id = ?1", (id, hash))?;
            }
            tx.commit()?;
        }
        Ok(())
    }
}

fn find_sidecars<'t>(tree: &'t Tree, dir: &str, file: &FileInfo, dedicated: bool, episode: bool) -> Sidecars<'t> {
    let Some(entry) = tree.dirs.get(dir) else { return Sidecars::default() };
    let (stem, _) = parser::split_ext(&file.name);
    let named = |suffixes: &[&str]| {
        let stems: Vec<String> = suffixes.iter().map(|s| format!("{stem}{s}")).collect();
        entry.image(&stems.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let generic = |stems: &[&str], kind| {
        if dedicated { entry.image(stems).or_else(|| entry.artwork(Some(stem), kind)) } else { None }
    };
    let mut sidecars = Sidecars {
        nfo: entry.get(&format!("{stem}.nfo")).or_else(|| if dedicated { entry.get("movie.nfo") } else { None }),
        subtitles: find_subtitles(tree, dir, stem, dedicated),
        ..Default::default()
    };
    if episode {
        sidecars.thumb = episode_thumb(tree, dir, stem);
    } else {
        sidecars.poster =
            named(&["-poster", ".poster", "-cover", ""]).or_else(|| generic(&POSTERS, ImageKind::Primary));
        sidecars.backdrop =
            named(&["-fanart", ".fanart", "-backdrop"]).or_else(|| generic(&BACKDROPS, ImageKind::Backdrop));
        sidecars.thumb = named(&["-thumb", ".thumb"]).or_else(|| generic(&["thumb", "landscape"], ImageKind::Thumb));
    }
    sidecars
}

/// The still next to an episode: the plain `<episode>.jpg`, as posters belong to the show.
fn episode_thumb<'t>(tree: &'t Tree, dir: &str, stem: &str) -> Option<&'t FileInfo> {
    let entry = tree.dirs.get(dir)?;
    let stems = ["-thumb", ".thumb", ""].map(|suffix| format!("{stem}{suffix}"));
    entry
        .image(&stems.each_ref().map(String::as_str))
        .or_else(|| tree.dirs.get(&parser::join(dir, "metadata"))?.image(&[stem]))
}

/// True when the episode at `rel` has a still of its own, which nothing found online replaces.
pub(super) fn has_local_thumb(tree: &Tree, rel: &str) -> bool {
    let (dir, name) = parser::split_dir(rel);
    episode_thumb(tree, dir, parser::split_ext(name).0).is_some()
}

fn find_subtitles<'t>(tree: &'t Tree, dir: &str, stem: &str, dedicated: bool) -> Vec<(&'t FileInfo, String)> {
    let mut found: Vec<(&FileInfo, String)> = Vec::new();
    let mut collect = |dir: &str, take_all: bool| {
        for sub in tree.dirs.get(dir).into_iter().flat_map(|d| d.with_ext(SUBTITLE_EXTENSIONS)) {
            let name = parser::split_ext(&sub.name).0;
            let own = name
                .get(..stem.len())
                .filter(|prefix| prefix.eq_ignore_ascii_case(stem))
                .map(|_| &name[stem.len()..])
                // "Movie 2.srt" does not belong to "Movie.mkv".
                .filter(|rest| rest.is_empty() || rest.starts_with(['.', '_', '-']));
            if let Some(suffix) = own.or_else(|| take_all.then_some(name)) {
                found.push((sub, suffix.to_owned()));
            }
        }
    };
    collect(dir, false);
    for sub_dir in SUBTITLE_DIRS {
        let sub_dir = parser::join(dir, sub_dir);
        collect(&sub_dir, dedicated);
        collect(&parser::join(&sub_dir, stem), true);
    }
    found.sort_by(|a, b| a.0.rel.cmp(&b.0.rel));
    found.dedup_by(|a, b| a.0.rel == b.0.rel);
    found
}

/// Changes whenever the file, anything next to it, or the way it is interpreted changes.
fn fingerprint(file: &FileInfo, name: &Name, sidecars: &Sidecars, probing: bool) -> String {
    let mut hash = Sha256::new();
    hash.update(format!("2|{probing}|{}", file.stamp()));
    if let Name::Episode { name, show } = name {
        hash.update(format!("|{show}|{}|{:?}", name.season, name.episode));
    }
    let Sidecars { nfo, poster, backdrop, thumb, subtitles } = sidecars;
    for sidecar in [*nfo, *poster, *backdrop, *thumb].into_iter().flatten().chain(subtitles.iter().map(|s| s.0)) {
        hash.update(format!("|{}|{}", sidecar.rel, sidecar.stamp()));
    }
    hex::encode(&hash.finalize()[..16])
}
