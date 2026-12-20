use std::fs;
use std::path::Path;

use sable_core_ext::paths::{
    PathError, create_empty, ensure_within_root, get_safe_leaf_file_name,
    has_hidden_component_under_root, is_contained_in, is_hidden_name, is_hidden_path,
    is_ignored_system_entry,
};
use tempfile::tempdir;

/// Ported from `Jellyfin.Extensions.Tests/PathHelperTests.cs::GetSafeLeafFileName_*`.
#[test]
fn get_safe_leaf_file_name_ported_jellyfin_cases() {
    assert_eq!(
        get_safe_leaf_file_name("file.txt").as_deref(),
        Some("file.txt")
    );
    assert_eq!(
        get_safe_leaf_file_name("sub/file.txt").as_deref(),
        Some("file.txt")
    );
    assert_eq!(
        get_safe_leaf_file_name(r"sub\file.txt").as_deref(),
        Some("file.txt")
    );
    assert_eq!(
        get_safe_leaf_file_name("../../etc/passwd").as_deref(),
        Some("passwd")
    );

    assert_eq!(get_safe_leaf_file_name(""), None);
    assert_eq!(get_safe_leaf_file_name("."), None);
    assert_eq!(get_safe_leaf_file_name(".."), None);
    assert_eq!(get_safe_leaf_file_name("sub/"), None);
    assert_eq!(get_safe_leaf_file_name("sub/file\0.txt"), None);
}

/// Ported from `Jellyfin.Extensions.Tests/PathHelperTests.cs::IsContainedIn_*`.
#[test]
fn is_contained_in_ported_jellyfin_cases() {
    let base = std::env::temp_dir();
    let root = base.join("sable_nonexistent_root");
    let child = root.join("sub").join("file.txt");
    let escape = root.join("..").join("..").join("etc").join("passwd");

    assert!(is_contained_in(&root, &child));
    assert!(is_contained_in(&root, &root));
    assert!(!is_contained_in(&root, &escape));

    // Sibling prefix collision: "/var/data" must NOT contain "/var/dataset/file.txt".
    let data = base.join("sable_data");
    let dataset_file = base.join("sable_dataset").join("file.txt");
    assert!(!is_contained_in(&data, &dataset_file));
    assert!(!is_contained_in("/media/music", "/media/music2/track.flac"));
}

#[test]
fn ensure_within_root_allows_valid_children_and_rejects_attacks() {
    let dir = tempdir().unwrap();
    let music_root = dir.path().join("music");
    let music2_sibling = dir.path().join("music2");
    fs::create_dir_all(music_root.join("Artist/Album")).unwrap();
    fs::create_dir_all(&music2_sibling).unwrap();

    let valid_track = music_root.join("Artist/Album/01.flac");
    fs::write(&valid_track, b"flac").unwrap();
    let sibling_track = music2_sibling.join("01.flac");
    fs::write(&sibling_track, b"flac").unwrap();

    // Valid absolute and relative candidates inside root.
    let resolved_abs = ensure_within_root(&music_root, &valid_track).unwrap();
    assert!(resolved_abs.ends_with("Artist/Album/01.flac"));

    let resolved_rel = ensure_within_root(&music_root, "Artist/Album/01.flac").unwrap();
    assert_eq!(resolved_rel, resolved_abs);

    // Non-existent child inside root is allowed (e.g. destination path for transcode/cache).
    let future_file = ensure_within_root(&music_root, "Artist/Album/new.jpg").unwrap();
    assert!(future_file.starts_with(fs::canonicalize(&music_root).unwrap()));

    // Parent traversal `..` is rejected explicitly.
    let err = ensure_within_root(&music_root, "../music2/01.flac").unwrap_err();
    assert!(matches!(err, PathError::ParentTraversal));

    let err = ensure_within_root(&music_root, music_root.join("Artist/../..")).unwrap_err();
    assert!(matches!(err, PathError::ParentTraversal));

    // NUL byte injection is rejected.
    let err = ensure_within_root(&music_root, "Artist/01\0.flac").unwrap_err();
    assert!(matches!(err, PathError::NullByte));

    // Sibling prefix confusion (`/media/music2` vs `/media/music`) is rejected.
    let err = ensure_within_root(&music_root, &sibling_track).unwrap_err();
    assert!(matches!(err, PathError::OutsideRoot));

    // Empty paths are rejected.
    assert!(matches!(
        ensure_within_root(&music_root, ""),
        Err(PathError::EmptyPath)
    ));
}

#[cfg(unix)]
#[test]
fn ensure_within_root_blocks_symlink_escapes_and_allows_internal_symlinks() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let outside = dir.path().join("secrets");
    fs::create_dir_all(root.join("albums")).unwrap();
    fs::create_dir_all(&outside).unwrap();

    let secret_file = outside.join("token.txt");
    fs::write(&secret_file, b"top-secret").unwrap();

    let internal_file = root.join("albums/track.flac");
    fs::write(&internal_file, b"audio").unwrap();

    // Symlink pointing outside root -> MUST be rejected as SymlinkEscape.
    let evil_file_link = root.join("albums/evil.flac");
    symlink(&secret_file, &evil_file_link).unwrap();
    assert!(matches!(
        ensure_within_root(&root, &evil_file_link),
        Err(PathError::SymlinkEscape)
    ));
    assert!(!is_contained_in(&root, &evil_file_link));

    // Symlinked directory pointing outside root -> child path inside it MUST be rejected.
    let evil_dir_link = root.join("escape_dir");
    symlink(&outside, &evil_dir_link).unwrap();
    assert!(matches!(
        ensure_within_root(&root, evil_dir_link.join("token.txt")),
        Err(PathError::SymlinkEscape)
    ));
    assert!(matches!(
        ensure_within_root(&root, evil_dir_link.join("nonexistent.txt")),
        Err(PathError::SymlinkEscape)
    ));

    // Dangling symlink pointing outside root -> MUST also be rejected.
    let dangling_escape = root.join("dangling_out");
    symlink(outside.join("does_not_exist.txt"), &dangling_escape).unwrap();
    assert!(matches!(
        ensure_within_root(&root, &dangling_escape),
        Err(PathError::SymlinkEscape)
    ));

    // Internal symlink staying within root -> allowed.
    let good_link = root.join("good_link.flac");
    symlink(&internal_file, &good_link).unwrap();
    let resolved = ensure_within_root(&root, &good_link).unwrap();
    assert_eq!(resolved, fs::canonicalize(&internal_file).unwrap());
    assert!(is_contained_in(&root, &good_link));

    // Relative symlink escaping root -> MUST be rejected.
    let rel_escape = root.join("albums/rel_evil.flac");
    symlink("../../secrets/token.txt", &rel_escape).unwrap();
    assert!(matches!(
        ensure_within_root(&root, &rel_escape),
        Err(PathError::SymlinkEscape)
    ));

    // Symlink cycle inside root -> MUST terminate cleanly with SymlinkEscape (no hang).
    let loop_a = root.join("loop_a");
    let loop_b = root.join("loop_b");
    symlink(&loop_b, &loop_a).unwrap();
    symlink(&loop_a, &loop_b).unwrap();
    assert!(matches!(
        ensure_within_root(&root, &loop_a),
        Err(PathError::SymlinkEscape)
    ));

    // NUL byte inside root is also rejected.
    assert!(matches!(
        ensure_within_root("/media/mu\0sic", "track.flac"),
        Err(PathError::NullByte)
    ));
}

#[test]
fn hidden_file_and_system_entry_checks() {
    assert!(is_hidden_name(".DS_Store"));
    assert!(is_hidden_name(".git"));
    assert!(is_hidden_name("._01 Track.flac"));
    assert!(!is_hidden_name("."));
    assert!(!is_hidden_name(".."));
    assert!(!is_hidden_name("01 Track.flac"));

    assert!(is_hidden_path(Path::new("/media/music/.nomedia")));
    assert!(!is_hidden_path(Path::new("/media/music/01.flac")));

    // Hidden ancestor ABOVE library root must NOT flag media files inside the library.
    let root = Path::new("/Users/alice/.local/share/media");
    assert!(!has_hidden_component_under_root(
        root,
        "/Users/alice/.local/share/media/Artist/Album/01.flac"
    ));
    assert!(has_hidden_component_under_root(
        root,
        "/Users/alice/.local/share/media/.hidden_dir/01.flac"
    ));
    assert!(has_hidden_component_under_root(
        root,
        "/Users/alice/.local/share/media/Artist/.DS_Store"
    ));

    assert!(is_ignored_system_entry(".DS_Store"));
    assert!(is_ignored_system_entry("Thumbs.db"));
    assert!(is_ignored_system_entry("desktop.ini"));
    assert!(is_ignored_system_entry("@eaDir"));
    assert!(is_ignored_system_entry("$RECYCLE.BIN"));
    assert!(!is_ignored_system_entry("cover.jpg"));
}

/// Ported from `Jellyfin.Extensions.Tests/FileHelperTests.cs::CreateEmpty_Valid_Correct`.
#[test]
fn create_empty_creates_zero_byte_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("empty_marker.tmp");
    assert!(!path.exists());

    create_empty(&path).unwrap();
    assert!(path.exists());
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
}
