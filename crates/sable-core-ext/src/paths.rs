//! Safe library-root path containment, symlink escape prevention, leaf filename
//! extraction, and hidden/system entry detection.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};

/// Errors returned when validating a path against a canonical library root.
#[derive(Debug)]
pub enum PathError {
    /// Either the root or candidate path contains an interior NUL byte.
    NullByte,
    /// Either the root or candidate path is empty.
    EmptyPath,
    /// Candidate path contains a parent-directory traversal (`..`) component.
    ParentTraversal,
    /// Candidate path is lexically inside the root, but a symlink escapes the root.
    SymlinkEscape,
    /// Candidate path resolves outside the library root (including sibling prefix confusion).
    OutsideRoot,
    /// Filesystem I/O failure during canonicalization.
    Io(io::Error),
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NullByte => write!(f, "path contains a NUL byte"),
            Self::EmptyPath => write!(f, "path is empty"),
            Self::ParentTraversal => write!(f, "path contains parent directory traversal (..)"),
            Self::SymlinkEscape => write!(f, "symlink target escapes library root"),
            Self::OutsideRoot => write!(f, "path is outside library root"),
            Self::Io(err) => write!(f, "path I/O error: {err}"),
        }
    }
}

impl std::error::Error for PathError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for PathError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

#[inline]
fn contains_nul(path: &Path) -> bool {
    path.as_os_str().as_encoded_bytes().contains(&0)
}

#[inline]
fn has_parent_dir(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::ParentDir))
}

/// Lexically normalizes a path by resolving `.` and `..` components without touching disk.
///
/// Never pops past a root directory; if a relative path has leading `..` that cannot be
/// resolved, those `..` components are preserved so containment checks fail safely.
#[must_use]
pub fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut has_root = false;

    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => {
                has_root = true;
                out.push(comp.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {
                    // Stay at filesystem root.
                }
                _ if !has_root => {
                    out.push(comp.as_os_str());
                }
                _ => {}
            },
            Component::Normal(seg) => out.push(seg),
        }
    }

    out
}

/// Canonicalizes `path` even when its leaf (or trailing directory components) do not yet
/// exist on disk, while still following any symlinks along existing components (including
/// dangling symlinks) up to a cycle limit.
fn canonicalize_allowing_nonexistent(path: &Path) -> Result<PathBuf, PathError> {
    canonicalize_inner(path, &mut HashSet::new(), 0)
}

fn canonicalize_inner(
    path: &Path,
    visited: &mut HashSet<PathBuf>,
    depth: usize,
) -> Result<PathBuf, PathError> {
    const MAX_SYMLINK_DEPTH: usize = 40;
    if depth > MAX_SYMLINK_DEPTH {
        return Err(PathError::SymlinkEscape);
    }

    if let Ok(canon) = fs::canonicalize(path) {
        return Ok(canon);
    }

    // Walk up until we find the deepest ancestor that either exists or is a dangling symlink.
    let mut tail: Vec<&OsStr> = Vec::new();
    let mut current = path;

    loop {
        if let Ok(meta) = fs::symlink_metadata(current) {
            if meta.file_type().is_symlink() {
                let target = fs::read_link(current)?;
                let parent = current.parent().unwrap_or_else(|| Path::new("/"));
                let resolved = if target.is_absolute() {
                    target
                } else {
                    parent.join(target)
                };
                if !visited.insert(current.to_path_buf()) {
                    return Err(PathError::SymlinkEscape);
                }
                let mut base = canonicalize_inner(&resolved, visited, depth + 1)?;
                for seg in tail.into_iter().rev() {
                    base.push(seg);
                }
                return Ok(lexical_normalize(&base));
            }
            if let Ok(mut canon) = fs::canonicalize(current) {
                for seg in tail.into_iter().rev() {
                    canon.push(seg);
                }
                return Ok(lexical_normalize(&canon));
            }
        }

        match (current.file_name(), current.parent()) {
            (Some(name), Some(parent)) if !parent.as_os_str().is_empty() => {
                tail.push(name);
                current = parent;
            }
            _ => {
                // No existing ancestor found; fall back to lexical normalization.
                return Ok(lexical_normalize(path));
            }
        }
    }
}

/// Ensures that `candidate` lies strictly within `root` (or equals `root`).
///
/// Security guarantees:
/// - Rejects interior NUL bytes (`\0`) in either path.
/// - Rejects any parent-directory traversal (`..`) component in `candidate`.
/// - Prevents sibling prefix confusion (e.g. `/media/music2` is rejected for root `/media/music`).
/// - Resolves symlinks (including dangling symlinks) so symlink escapes out of `root` are rejected.
/// - Supports both relative `candidate` paths (resolved under `root`) and absolute paths.
pub fn ensure_within_root(
    root: impl AsRef<Path>,
    candidate: impl AsRef<Path>,
) -> Result<PathBuf, PathError> {
    let root = root.as_ref();
    let candidate = candidate.as_ref();

    if root.as_os_str().is_empty() || candidate.as_os_str().is_empty() {
        return Err(PathError::EmptyPath);
    }
    if contains_nul(root) || contains_nul(candidate) {
        return Err(PathError::NullByte);
    }
    if has_parent_dir(candidate) {
        return Err(PathError::ParentTraversal);
    }

    let abs_root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()?.join(root)
    };
    let canonical_root = canonicalize_allowing_nonexistent(&abs_root)?;

    let raw_candidate = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        abs_root.join(candidate)
    };

    let lexical_root = lexical_normalize(&abs_root);
    let lexical_candidate = lexical_normalize(&raw_candidate);
    let lexically_inside = lexical_candidate.starts_with(&lexical_root)
        || lexical_candidate.starts_with(&canonical_root);

    let canonical_candidate = canonicalize_allowing_nonexistent(&raw_candidate)?;

    if canonical_candidate.starts_with(&canonical_root) {
        Ok(canonical_candidate)
    } else if lexically_inside {
        Err(PathError::SymlinkEscape)
    } else {
        Err(PathError::OutsideRoot)
    }
}

/// Checks whether `candidate` is contained within `root` (or equals `root`).
///
/// Mirrors Jellyfin's `PathHelper.IsContainedIn(root, candidate)` while also defending
/// against NUL bytes, sibling prefix collisions (`/var/data` vs `/var/dataset`),
/// traversal escapes (`..`), and on-disk symlink escapes.
#[must_use]
pub fn is_contained_in(root: impl AsRef<Path>, candidate: impl AsRef<Path>) -> bool {
    let root = root.as_ref();
    let candidate = candidate.as_ref();

    if root.as_os_str().is_empty() || candidate.as_os_str().is_empty() {
        return false;
    }
    if contains_nul(root) || contains_nul(candidate) {
        return false;
    }

    let full_candidate = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };

    let norm_root = lexical_normalize(root);
    let norm_candidate = lexical_normalize(&full_candidate);

    if !norm_candidate.starts_with(&norm_root) {
        return false;
    }

    // If the root exists on disk, also verify canonical symlink containment.
    if fs::symlink_metadata(root).is_ok() {
        let Ok(canon_root) = canonicalize_allowing_nonexistent(root) else {
            return false;
        };
        let Ok(canon_candidate) = canonicalize_allowing_nonexistent(&full_candidate) else {
            return false;
        };
        return canon_candidate.starts_with(&canon_root);
    }

    true
}

/// Extracts a safe leaf filename from an arbitrary path string, rejecting empty inputs,
/// NUL bytes, `.`, `..`, and trailing directory separators.
///
/// Mirrors Jellyfin's `PathHelper.GetSafeLeafFileName`.
#[must_use]
pub fn get_safe_leaf_file_name(input: &str) -> Option<String> {
    if input.is_empty() || input.contains('\0') {
        return None;
    }
    if input.ends_with('/') || input.ends_with('\\') {
        return None;
    }
    let leaf = input.rsplit(['/', '\\']).next()?;
    if leaf.is_empty() || leaf == "." || leaf == ".." {
        return None;
    }
    Some(leaf.to_owned())
}

/// Returns `true` if a single filename component is hidden (Unix dotfile such as
/// `.DS_Store`, `.git`, `.nomedia`, `._appledouble`), excluding `.` and `..`.
#[must_use]
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.') && name != "." && name != ".."
}

/// Returns `true` if the final filename component of `path` is hidden.
#[must_use]
pub fn is_hidden_path(path: impl AsRef<Path>) -> bool {
    path.as_ref()
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(is_hidden_name)
}

/// Returns `true` if any path component of `path` strictly below `root` is hidden.
///
/// Ancestor dot-directories *above* `root` (e.g. `/Users/alice/.local/share/media`)
/// are deliberately ignored so libraries mounted under hidden parent paths scan cleanly.
#[must_use]
pub fn has_hidden_component_under_root(root: impl AsRef<Path>, path: impl AsRef<Path>) -> bool {
    let root = root.as_ref();
    let path = path.as_ref();

    let relative = match path.strip_prefix(root) {
        Ok(rel) => rel.to_path_buf(),
        Err(_) => {
            let norm_root = lexical_normalize(root);
            let norm_path = lexical_normalize(path);
            match norm_path.strip_prefix(&norm_root) {
                Ok(rel) => rel.to_path_buf(),
                Err(_) => return is_hidden_path(path),
            }
        }
    };

    relative.components().any(|c| match c {
        Component::Normal(seg) => seg.to_str().is_some_and(is_hidden_name),
        _ => false,
    })
}

/// Returns `true` if `name` is a hidden dotfile or well-known OS/NAS metadata junk entry
/// (`Thumbs.db`, `desktop.ini`, `@eaDir`, `#recycle`, `$RECYCLE.BIN`).
#[must_use]
pub fn is_ignored_system_entry(name: &str) -> bool {
    is_hidden_name(name)
        || name.eq_ignore_ascii_case("thumbs.db")
        || name.eq_ignore_ascii_case("desktop.ini")
        || name.eq_ignore_ascii_case("@eadir")
        || name.eq_ignore_ascii_case("#recycle")
        || name.eq_ignore_ascii_case("$recycle.bin")
}

/// Creates an empty file at `path` (truncating if it already exists).
///
/// Mirrors Jellyfin's `FileHelper.CreateEmpty`.
pub fn create_empty(path: impl AsRef<Path>) -> io::Result<()> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)?;
    Ok(())
}
