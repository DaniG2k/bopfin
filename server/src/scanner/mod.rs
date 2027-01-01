//! Library scanning: a single background worker that brings the database in line with
//! the files on disk, incrementally and without ever writing to the media folders.

mod music;
mod online;
mod tree;
mod video;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};

use anyhow::{Context, bail};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use self::tree::Tree;
use crate::{
    db::{self, write_tx},
    models::{Id, LibraryKind},
    state::AppState,
};

pub(crate) use self::music::refresh_after_deletion;
pub use self::music::refresh_artists;

/// One library, or every library.
type Job = Option<i64>;

#[derive(Default)]
pub struct ScanManager {
    /// A song must not disappear between the directory walk and the final metadata batch.
    pub(crate) music: tokio::sync::Mutex<()>,
    state: Mutex<State>,
    files_scanned: AtomicU64,
    files_added: AtomicU64,
    files_updated: AtomicU64,
    files_removed: AtomicU64,
    cancelled: AtomicBool,
}

#[derive(Default)]
struct State {
    scanning: bool,
    current: Option<Job>,
    queue: VecDeque<Job>,
    library_id: Option<i64>,
    current_path: Option<String>,
    started_at: Option<String>,
    finished_at: Option<String>,
    last_error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ScanStatus {
    pub scanning: bool,
    pub library_id: Option<Id>,
    pub files_scanned: u64,
    pub files_added: u64,
    pub files_updated: u64,
    pub files_removed: u64,
    pub current_path: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub last_error: Option<String>,
}

impl ScanManager {
    pub fn status(&self) -> ScanStatus {
        let state = self.state.lock();
        ScanStatus {
            scanning: state.scanning,
            library_id: state.library_id.map(Id),
            files_scanned: self.files_scanned.load(Relaxed),
            files_added: self.files_added.load(Relaxed),
            files_updated: self.files_updated.load(Relaxed),
            files_removed: self.files_removed.load(Relaxed),
            current_path: state.current_path.clone(),
            started_at: state.started_at.clone(),
            finished_at: state.finished_at.clone(),
            last_error: state.last_error.clone(),
        }
    }

    /// Makes the worker stop at the next batch boundary.
    pub fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
    }

    fn fail(&self, message: String) {
        tracing::error!("scan: {message}");
        self.state.lock().last_error = Some(message);
    }

    fn visiting(&self, rel: &str) {
        self.state.lock().current_path = Some(rel.to_owned());
    }

    fn check_cancelled(&self) -> anyhow::Result<()> {
        if self.cancelled.load(Relaxed) { bail!("cancelled") } else { Ok(()) }
    }
}

/// Queues a scan. Starts the worker unless it is already running, in which case the job
/// is picked up next; duplicates of a running or queued job are dropped.
pub fn start(app: &AppState, job: Job) {
    enqueue(app, job, false);
}

/// Forgets which items of a library (or of all) were looked up online and queues a scan that
/// looks them up again. Runs after a scan of the same library that is already under way.
pub fn refresh_metadata(app: &AppState, job: Job) -> anyhow::Result<()> {
    let mut conn = app.db.conn()?;
    let tx = write_tx(&mut conn)?;
    for table in ["media_items", "shows"] {
        tx.execute(
            &format!(
                "UPDATE {table} SET online_checked = 0, tmdb_id = nullif(tmdb_id, 0)
                 WHERE ?1 IS NULL OR library_id = ?1"
            ),
            [job],
        )?;
    }
    tx.commit()?;
    enqueue(app, job, true);
    Ok(())
}

fn enqueue(app: &AppState, job: Job, after_current: bool) {
    let scan = &app.scan;
    let mut state = scan.state.lock();
    if (state.current == Some(job) && !after_current) || state.queue.contains(&job) {
        return;
    }
    state.queue.push_back(job);
    if state.scanning {
        return;
    }
    state.scanning = true;
    state.started_at = Some(db::now());
    state.finished_at = None;
    state.last_error = None;
    for counter in [&scan.files_scanned, &scan.files_added, &scan.files_updated, &scan.files_removed] {
        counter.store(0, Relaxed);
    }
    drop(state);

    // A plain thread rather than `spawn_blocking`, so that a long scan never delays exit.
    let worker = app.clone();
    let spawned = std::thread::Builder::new().name("scanner".into()).spawn(move || work(&worker));
    if let Err(err) = spawned {
        let mut state = scan.state.lock();
        state.scanning = false;
        state.queue.clear();
        state.last_error = Some(format!("cannot start the scanner: {err}"));
    }
}

fn work(app: &AppState) {
    let scan = &app.scan;
    loop {
        let job = {
            let mut state = scan.state.lock();
            state.current = state.queue.pop_front();
            state.library_id = state.current.flatten();
            state.current_path = None;
            match state.current {
                Some(job) if !scan.cancelled.load(Relaxed) => job,
                _ => {
                    state.current = None;
                    state.queue.clear();
                    state.library_id = None;
                    state.scanning = false;
                    state.finished_at = Some(db::now());
                    return;
                }
            }
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_job(app, job)));
        match result {
            Ok(Ok(())) => {}
            Ok(Err(err)) => scan.fail(format!("{err:#}")),
            Err(_) => scan.fail("the scanner crashed, see the server log".into()),
        }
    }
}

fn run_job(app: &AppState, job: Job) -> anyhow::Result<()> {
    let libraries: Vec<(i64, String, String, String, bool)> = app
        .db
        .conn()?
        .prepare(
            "SELECT id, name, kind, path, last_scan_at IS NULL FROM libraries WHERE ?1 IS NULL OR id = ?1 ORDER BY id",
        )?
        .query_map([job], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    for (id, name, kind, path, first_scan) in libraries {
        app.scan.state.lock().library_id = Some(id);
        let kind = LibraryKind::parse(&kind).context("unknown library kind")?;
        let ctx = Scan { app, library: id, root: PathBuf::from(path), first_scan };
        // One broken library must not keep the others from being scanned.
        match ctx.run(kind) {
            Ok(()) => {
                app.db.conn()?.execute("UPDATE libraries SET last_scan_at = ?2 WHERE id = ?1", (id, db::now()))?;
            }
            Err(err) => app.scan.fail(format!("{name}: {err:#}")),
        }
    }
    let mut conn = app.db.conn()?;
    app.artwork.collect_garbage(&mut conn)?;
    conn.execute_batch("PRAGMA optimize;")?;
    Ok(())
}

/// Everything needed while scanning one library.
struct Scan<'a> {
    app: &'a AppState,
    library: i64,
    root: PathBuf,
    first_scan: bool,
}

/// Path of every known item, mapped to its row id and fingerprint.
type Known = HashMap<String, (i64, String)>;

impl Scan<'_> {
    fn run(&self, kind: LibraryKind) -> anyhow::Result<()> {
        let _music = (kind == LibraryKind::Music).then(|| self.app.scan.music.blocking_lock());
        let tree = Tree::read(&self.root).with_context(|| format!("cannot read {}", self.root.display()))?;
        match kind {
            LibraryKind::Movies | LibraryKind::Tv => {
                self.scan_videos(kind, &tree)?;
                self.fetch_online(kind, &tree)?;
                self.extract_thumbnails()
            }
            LibraryKind::Music => self.scan_music(&tree),
        }
    }

    fn known(&self, conn: &Connection, table: &str) -> anyhow::Result<Known> {
        let known = conn
            .prepare(&format!("SELECT path, id, fingerprint FROM {table} WHERE library_id = ?1"))?
            .query_map([self.library], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<Result<_, _>>()?;
        Ok(known)
    }

    /// Deletes rows whose file is gone. Folders that could not be read keep their items, and
    /// so does a library that suddenly has no media at all: that is what an unmounted drive
    /// looks like, and deleting would take favorites, progress and playlists with it. The
    /// folder does not have to be empty for that. A mount point may well contain a `.DS_Store`,
    /// a `lost+found` or the folders of other drives.
    fn remove_missing(&self, table: &str, known: &Known, seen: &HashSet<&str>, tree: &Tree) -> anyhow::Result<()> {
        let missing: Vec<i64> = known
            .iter()
            .filter(|(path, _)| !seen.contains(path.as_str()) && !tree.is_unreadable(path))
            .map(|(_, (id, _))| *id)
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        if seen.is_empty() {
            bail!("no media files were found, is the drive mounted? Keeping {} known items", known.len());
        }
        let mut conn = self.app.db.conn()?;
        let tx = write_tx(&mut conn)?;
        {
            let mut stmt = tx.prepare(&format!("DELETE FROM {table} WHERE id = ?1"))?;
            for id in &missing {
                stmt.execute([id])?;
            }
        }
        tx.commit()?;
        self.app.scan.files_removed.fetch_add(missing.len() as u64, Relaxed);
        Ok(())
    }

    /// Counts a written file as added or updated.
    fn count_write(&self, known: &Known, rel: &str) {
        let scan = &self.app.scan;
        let counter = if known.contains_key(rel) { &scan.files_updated } else { &scan.files_added };
        counter.fetch_add(1, Relaxed);
    }

    /// The first import of an existing collection uses file dates, so that "recently
    /// added" is meaningful right away. Later additions count from when they are found.
    fn added_at(&self, mtime_ns: i64) -> String {
        let now = chrono::Utc::now();
        let mtime = chrono::DateTime::from_timestamp_nanos(mtime_ns);
        db::timestamp(if self.first_scan { mtime.min(now) } else { now })
    }

    fn library_exists(&self, conn: &Connection) -> anyhow::Result<()> {
        conn.query_row("SELECT 1 FROM libraries WHERE id = ?1", [self.library], |_| Ok(()))
            .optional()?
            .context("the library was removed while it was being scanned")
    }
}

/// Worker pool for jobs that mostly wait for a subprocess or the disk.
fn pool(max: usize) -> anyhow::Result<rayon::ThreadPool> {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    Ok(rayon::ThreadPoolBuilder::new().num_threads(cores.clamp(1, max)).build()?)
}
