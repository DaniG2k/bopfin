//! Snapshot of the relevant files below a library root.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

use sable_core_ext::paths::is_ignored_system_entry;
use sable_metadata::{
    artwork::classify_image_name,
    ignore::{DotIgnore, IGNORE_FILE},
    model::ImageKind,
};
use walkdir::{DirEntry, WalkDir};

use crate::parser::{self, AUDIO_EXTENSIONS, IMAGE_EXTENSIONS, SUBTITLE_EXTENSIONS, VIDEO_EXTENSIONS};

#[derive(Debug)]
pub struct FileInfo {
    pub name: String,
    pub rel: String,
    pub size: u64,
    pub mtime_ns: i64,
}

impl FileInfo {
    pub fn stamp(&self) -> String {
        format!("{}:{}", self.size, self.mtime_ns)
    }
}

#[derive(Default)]
pub struct Dir {
    pub files: Vec<FileInfo>,
    /// Lowercase file name to position in `files`.
    by_name: HashMap<String, usize>,
}

impl Dir {
    pub fn get(&self, name: &str) -> Option<&FileInfo> {
        self.by_name.get(&name.to_lowercase()).map(|i| &self.files[*i])
    }

    /// First image whose stem is one of `stems`, in order of preference.
    pub fn image(&self, stems: &[&str]) -> Option<&FileInfo> {
        stems.iter().find_map(|stem| IMAGE_EXTENSIONS.iter().find_map(|ext| self.get(&format!("{stem}.{ext}"))))
    }

    /// Image that is recognisably of this kind, belonging to the video called `media` if
    /// there is one and otherwise to the folder. For names [`Self::image`] is not told about,
    /// such as `fanart2.jpg` or `Heat_poster.png`.
    pub fn artwork(&self, media: Option<&str>, kind: ImageKind) -> Option<&FileInfo> {
        let images = self.with_ext(IMAGE_EXTENSIONS).filter_map(|file| {
            let found = classify_image_name(&file.name, media).filter(|found| found.kind == kind)?;
            Some(((!found.media_specific, found.index, &file.name), file))
        });
        images.min_by(|a, b| a.0.cmp(&b.0)).map(|(_, file)| file)
    }

    pub fn with_ext<'a>(&'a self, extensions: &'static [&str]) -> impl Iterator<Item = &'a FileInfo> {
        self.files.iter().filter(move |f| parser::has_ext(&f.name, extensions))
    }
}

pub struct Tree {
    /// Keyed by path relative to the root, which itself is `""`.
    pub dirs: BTreeMap<String, Dir>,
    unreadable: Vec<String>,
}

/// On top of what [`is_ignored_system_entry`] knows.
const SKIPPED_DIRS: &[&str] = &["lost+found", "system volume information"];

impl Tree {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        let root = root.canonicalize()?;
        // A walk reports this as one unreadable folder among many, but here it is fatal.
        std::fs::read_dir(&root)?;
        let mut tree = Tree { dirs: BTreeMap::new(), unreadable: Vec::new() };
        let mut filter = IgnoreFilter::new(&root);
        let walk = WalkDir::new(&root)
            .follow_links(true)
            .into_iter()
            .filter_entry(|entry| should_visit(entry, &root) && !filter.ignores(entry));
        for entry in walk {
            match entry {
                Ok(entry) if entry.file_type().is_file() => tree.add(&entry),
                Ok(_) => {}
                // A symlink cycle: everything in it is reachable through its real path.
                Err(err) if err.loop_ancestor().is_some() => {}
                Err(err) => {
                    tracing::warn!("cannot read part of the library: {err}");
                    let rel = err.path().and_then(|p| p.strip_prefix(&root).ok());
                    // Names that are not UTF-8 cannot belong to any item anyway.
                    let rel = rel.map(|p| slash_path(p).unwrap_or_else(|| p.to_string_lossy().into_owned()));
                    tree.unreadable.push(rel.unwrap_or_default());
                }
            }
        }
        Ok(tree)
    }

    fn add(&mut self, entry: &DirEntry) {
        let Some(rel) = slash_path(entry.relative_path()) else {
            tracing::warn!("skipping a file whose name is not valid UTF-8: {}", entry.path().display());
            return;
        };
        let rel = rel.as_str();
        let (dir, name) = parser::split_dir(rel);
        let ext = parser::split_ext(name).1;
        let relevant = ext == "nfo"
            || [VIDEO_EXTENSIONS, AUDIO_EXTENSIONS, SUBTITLE_EXTENSIONS, IMAGE_EXTENSIONS]
                .iter()
                .any(|list| list.contains(&ext.as_str()));
        if !relevant {
            return;
        }
        let Ok(meta) = entry.metadata() else {
            self.unreadable.push(rel.to_owned());
            return;
        };
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(0));
        let dir = self.dirs.entry(dir.to_owned()).or_default();
        dir.by_name.insert(name.to_lowercase(), dir.files.len());
        dir.files.push(FileInfo { name: name.to_owned(), rel: rel.to_owned(), size: meta.len(), mtime_ns });
    }

    pub fn file(&self, dir: &str, name: &str) -> Option<&FileInfo> {
        self.dirs.get(dir)?.get(name)
    }

    /// True if `rel` is, or is inside, something that could not be read.
    pub fn is_unreadable(&self, rel: &str) -> bool {
        self.unreadable.iter().any(|bad| {
            bad.is_empty() || rel.strip_prefix(bad.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('/'))
        })
    }
}

/// A relative path with `/` between its parts, also on Windows: that is how paths are
/// stored, and split by [`parser::split_dir`]. `None` if a name is not valid UTF-8.
fn slash_path(path: &Path) -> Option<String> {
    let parts = path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_str()),
        _ => None,
    });
    Some(parts.collect::<Option<Vec<_>>>()?.join("/"))
}

fn should_visit(entry: &DirEntry, root: &Path) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if is_ignored_system_entry(&name) || SKIPPED_DIRS.iter().any(|dir| name.eq_ignore_ascii_case(dir)) {
        return false;
    }
    // Links may point anywhere inside the library, but never out of it.
    let escapes = entry.path_is_symlink() && !entry.path().canonicalize().is_ok_and(|target| target.starts_with(root));
    if escapes {
        tracing::warn!("skipping {}: it links outside of the library", entry.path().display());
    }
    !escapes
}

/// Applies the `.nomedia` markers and `.ignore` rules of a library. Nothing above its root
/// is consulted. An ignored folder is not entered, so rules inside it cannot bring anything
/// back.
struct IgnoreFilter {
    rules: DotIgnore,
    /// Folders with an `.ignore` file. Most libraries have none, which saves looking for
    /// one in every parent folder of every single file.
    with_rules: Vec<PathBuf>,
}

impl IgnoreFilter {
    fn new(root: &Path) -> Self {
        let rules = DotIgnore::new();
        rules.set_library_roots(vec![root.to_owned()]);
        Self { rules, with_rules: Vec::new() }
    }

    /// Has to see a folder before anything that is in it.
    fn ignores(&mut self, entry: &DirEntry) -> bool {
        let path = entry.path();
        let is_dir = entry.file_type().is_dir();
        if is_dir && path.join(IGNORE_FILE).is_file() {
            self.with_rules.push(path.to_owned());
        }
        (is_dir || self.with_rules.iter().any(|dir| path.starts_with(dir))) && self.rules.should_ignore(path, is_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_use_forward_slashes() {
        let path: PathBuf = ["Show (2001)", "Season 01", "e01.mkv"].iter().collect();
        assert_eq!(slash_path(&path).as_deref(), Some("Show (2001)/Season 01/e01.mkv"));
        assert_eq!(slash_path(Path::new("")).as_deref(), Some(""));
        assert_eq!(slash_path(Path::new("./a/b.mkv")).as_deref(), Some("a/b.mkv"));
        #[cfg(windows)]
        assert_eq!(slash_path(Path::new(r"Show\Season 01\e01.mkv")).as_deref(), Some("Show/Season 01/e01.mkv"));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bad = Path::new("ok").join(std::ffi::OsStr::from_bytes(b"\xff.mkv"));
            assert_eq!(slash_path(&bad), None);
        }
    }

    #[test]
    fn honours_markers_hidden_files_and_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("lib");
        let touch = |rel: &str| {
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            // An empty `.ignore` stands for "everything".
            std::fs::write(path, if rel.ends_with(".ignore") { "" } else { "x" }).unwrap();
        };
        for file in [
            "lib/Ranma ½ (1989)/Season 00/a.OGM",
            "lib/private/.nomedia",
            "lib/private/b.mkv",
            "lib/skip/.ignore",
            "lib/skip/deep/c.mkv",
            "lib/.hidden/d.mkv",
            "lib/._e.mkv",
            "lib/notes.txt",
            "outside/f.mkv",
        ] {
            touch(file);
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(tmp.path().join("outside"), root.join("escape")).unwrap();
            std::os::unix::fs::symlink(&root, root.join("cycle")).unwrap();
        }
        let tree = Tree::read(&root).unwrap();
        let files: Vec<&str> = tree.dirs.values().flat_map(|d| &d.files).map(|f| f.rel.as_str()).collect();
        assert_eq!(files, ["Ranma ½ (1989)/Season 00/a.OGM"]);
        assert!(tree.file("Ranma ½ (1989)/Season 00", "A.ogm").is_some());
        assert!(!tree.is_unreadable("x"));
    }

    #[test]
    fn ignore_files_hold_patterns() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("lib");
        let write = |rel: &str, content: &str| {
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        };
        // Belongs to something else entirely.
        write(".ignore", "");
        write("lib/.ignore", "# home videos\nprivate/\n*.sample.mkv\n!keep.sample.mkv\n");
        write("lib/all/.ignore", "");
        write("lib/commented/.ignore", "# nothing\n");
        write("lib/Show/.ignore", "Season 0?\n!Season 02\n");
        for file in [
            "a.mkv",
            "a.SAMPLE.mkv",
            "keep.sample.mkv",
            "private/b.mkv",
            "deep/private/c.mkv",
            "all/d.mkv",
            "commented/e.mkv",
            "Show/Season 01/f.mkv",
            "Show/Season 02/g.mkv",
        ] {
            write(&format!("lib/{file}"), "x");
        }
        let files = || {
            let tree = Tree::read(&root).unwrap();
            let mut files: Vec<String> = tree.dirs.into_values().flat_map(|d| d.files).map(|f| f.rel).collect();
            files.sort();
            files
        };
        assert_eq!(files(), ["Show/Season 02/g.mkv", "a.mkv", "commented/e.mkv", "keep.sample.mkv"]);
        // A marker in the root hides the whole library.
        write("lib/.nomedia", "");
        assert!(files().is_empty());
    }
}
