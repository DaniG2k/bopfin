//! Content-addressed artwork store: `{data_dir}/artwork/{hash[..2]}/{sha256}`.

use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::db;

const MAX_ART_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct ArtStore {
    root: PathBuf,
}

/// An image that is on disk but not necessarily recorded in the database yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Art {
    pub hash: String,
    pub mime: &'static str,
    pub size: u64,
}

impl Art {
    pub fn record(&self, conn: &Connection) -> rusqlite::Result<()> {
        conn.prepare_cached("INSERT OR IGNORE INTO artwork (hash, mime, size, created_at) VALUES (?1, ?2, ?3, ?4)")?
            .execute((&self.hash, self.mime, self.size as i64, db::now()))?;
        Ok(())
    }
}

impl ArtStore {
    pub fn open(root: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn path(&self, hash: &str) -> PathBuf {
        self.root.join(hash.get(..2).unwrap_or("00")).join(hash)
    }

    /// Stores an image unless an identical one is already present. Returns `None` for
    /// anything that is not a JPEG, PNG or WebP.
    pub fn store(&self, data: &[u8]) -> io::Result<Option<Art>> {
        let Some(mime) = sniff(data) else { return Ok(None) };
        let hash = hex::encode(Sha256::digest(data));
        let path = self.path(&hash);
        if !path.is_file() {
            let dir = path.parent().unwrap_or(&self.root);
            std::fs::create_dir_all(dir)?;
            // Scanner threads may race on the same cover, hence the unique temporary name.
            let tmp = dir.join(format!("{:016x}.tmp", rand::random::<u64>()));
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(data)?;
            drop(file);
            std::fs::rename(&tmp, &path)?;
        }
        Ok(Some(Art { hash, mime, size: data.len() as u64 }))
    }

    pub fn import(&self, path: &Path) -> Option<Art> {
        let read = || -> io::Result<Vec<u8>> {
            let mut data = Vec::new();
            std::fs::File::open(path)?.take(MAX_ART_BYTES + 1).read_to_end(&mut data)?;
            Ok(data)
        };
        match read().and_then(|data| if data.len() as u64 > MAX_ART_BYTES { Ok(None) } else { self.store(&data) }) {
            Ok(Some(art)) => Some(art),
            Ok(None) => {
                tracing::debug!("{} is not a usable image", path.display());
                None
            }
            Err(err) => {
                tracing::warn!("cannot import artwork {}: {err}", path.display());
                None
            }
        }
    }

    /// Removes images that no row refers to any more.
    pub fn collect_garbage(&self, conn: &mut Connection) -> rusqlite::Result<usize> {
        self.remove_unused(conn, None)
    }

    /// Removes one image, unless something still refers to it. True if it was removed.
    pub fn release(&self, conn: &mut Connection, hash: &str) -> rusqlite::Result<bool> {
        Ok(self.remove_unused(conn, Some(hash))? > 0)
    }

    /// All under the write lock: anything that stores an image and refers to it in the same
    /// write transaction, such as an uploaded backdrop, can never lose its file to a
    /// collection that judged it unused a moment earlier.
    fn remove_unused(&self, conn: &mut Connection, only: Option<&str>) -> rusqlite::Result<usize> {
        let tx = db::write_tx(conn)?;
        let unused: Vec<String> = tx
            .prepare_cached(
                "SELECT hash FROM artwork WHERE (?1 IS NULL OR hash = ?1) AND hash NOT IN (
                     SELECT poster_art FROM media_items WHERE poster_art IS NOT NULL
                     UNION SELECT backdrop_art FROM media_items WHERE backdrop_art IS NOT NULL
                     UNION SELECT thumb_art FROM media_items WHERE thumb_art IS NOT NULL
                     UNION SELECT poster_art FROM shows WHERE poster_art IS NOT NULL
                     UNION SELECT backdrop_art FROM shows WHERE backdrop_art IS NOT NULL
                     UNION SELECT art_hash FROM tracks WHERE art_hash IS NOT NULL
                     UNION SELECT art_hash FROM albums WHERE art_hash IS NOT NULL
                     UNION SELECT art_hash FROM artists WHERE art_hash IS NOT NULL
                     UNION SELECT value FROM settings WHERE key = 'background_hash')",
            )?
            .query_map([only], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for hash in &unused {
            tx.execute("DELETE FROM artwork WHERE hash = ?1", [hash])?;
            // Before the commit: should it fail, the rows are still unused, and `store`
            // writes a missing file again.
            let _ = std::fs::remove_file(self.path(hash));
        }
        tx.commit()?;
        Ok(unused.len())
    }
}

/// The type of a JPEG, PNG or WebP image, judged by its first bytes.
pub fn sniff(data: &[u8]) -> Option<&'static str> {
    match data {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_and_rejects_non_images() {
        let dir = tempfile::tempdir().unwrap();
        let store = ArtStore::open(dir.path().join("artwork")).unwrap();
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        let first = store.store(&jpeg).unwrap().unwrap();
        assert_eq!(store.store(&jpeg).unwrap().unwrap(), first);
        assert_eq!(first.mime, "image/jpeg");
        let files = walkdir::WalkDir::new(dir.path()).into_iter().flatten().filter(|e| e.file_type().is_file());
        assert_eq!(files.count(), 1);
        assert_eq!(store.store(b"<svg onload=alert(1)>").unwrap(), None);
    }
}
