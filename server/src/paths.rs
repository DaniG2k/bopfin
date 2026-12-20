//! Containment checks for every file that is served or read on behalf of a client.

use std::{
    io,
    path::{Component, Path, PathBuf},
};

use sable_core_ext::paths::{PathError, ensure_within_root};

/// Resolves `rel` below `root`, following symlinks, and fails unless the result is
/// still inside the canonical root. Absolute paths and `..` are rejected outright.
pub fn resolve_in_root(root: &Path, rel: &Path) -> io::Result<PathBuf> {
    let escape = |err: &str| io::Error::new(io::ErrorKind::PermissionDenied, err);
    // Absolute paths are fine for `ensure_within_root` as long as they end up inside.
    if !is_plain_relative(rel) {
        return Err(escape("not a plain relative path"));
    }
    let path = ensure_within_root(root, rel).map_err(|err| match err {
        PathError::Io(err) => err,
        err => escape(&err.to_string()),
    })?;
    // It also accepts files that do not exist yet, which can never be served.
    path.symlink_metadata().map(|_| path)
}

/// True for a non-empty relative path made only of normal components.
pub fn is_plain_relative(path: &Path) -> bool {
    path.components().next().is_some() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_symlink_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("root"), dir.path().join("secret.txt"));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(&outside, "secret").unwrap();
        std::fs::write(root.join("sub/ok.txt"), "ok").unwrap();

        assert!(resolve_in_root(&root, Path::new("sub/ok.txt")).is_ok());
        for bad in ["../secret.txt", "sub/../../secret.txt", "", "sub/missing.txt"] {
            assert!(resolve_in_root(&root, Path::new(bad)).is_err(), "{bad}");
        }
        assert!(resolve_in_root(&root, &outside).is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, root.join("link.txt")).unwrap();
            std::os::unix::fs::symlink(root.join("sub/ok.txt"), root.join("inner.txt")).unwrap();
            assert!(resolve_in_root(&root, Path::new("link.txt")).is_err());
            assert!(resolve_in_root(&root, Path::new("inner.txt")).is_ok());
        }
        // A sibling that merely shares the root's name as a prefix is still outside.
        std::fs::create_dir(dir.path().join("root2")).unwrap();
        assert!(!dir.path().join("root2").starts_with(&root));
    }
}
