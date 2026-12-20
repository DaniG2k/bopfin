//! File-system `.ignore` / `.nomedia` behaviour. Ported from Jellyfin's `DotIgnoreIgnoreRuleTest`
//! (cache, library roots), `LibraryRootIgnoreTests` and `DotIgnoreLibraryRootTests`.

mod common;

use common::write;
use sable_metadata::ignore::{DotIgnore, library_roots_from_user_views};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// A dot-ignore whose walk is bounded by `root`, so a stray `.ignore` above the system
/// temp directory can never influence a test.
fn bounded(root: &Path) -> DotIgnore {
    let rule = DotIgnore::new();
    rule.set_library_roots(vec![root.to_path_buf()]);
    rule
}

#[test]
fn cache_hit_repeated_calls_do_not_reread_files() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "*.tmp");
    let sub = dir.path().join("subdir");
    fs::create_dir(&sub).unwrap();
    let rule = bounded(dir.path());

    assert!(rule.should_ignore(&sub.join("test.tmp"), false));
    assert_eq!(rule.parse_count(), 1);
    assert!(rule.should_ignore(&sub.join("test.tmp"), false));
    assert!(rule.should_ignore(&sub.join("other.tmp"), false));
    assert!(!rule.should_ignore(&sub.join("other.txt"), false));
    assert_eq!(rule.parse_count(), 1, "one parse served every call");
}

#[test]
fn cache_invalidation_modifying_the_file_reparses() {
    let dir = tempfile::tempdir().unwrap();
    let ignore = write(dir.path(), ".ignore", "*.tmp");
    let rule = bounded(dir.path());
    let tmp = dir.path().join("test.tmp");
    let txt = dir.path().join("test.txt");

    assert!(rule.should_ignore(&tmp, false));
    thread::sleep(Duration::from_millis(50));
    fs::write(&ignore, "*.txt\n").unwrap();

    assert!(
        !rule.should_ignore(&tmp, false),
        ".tmp is no longer ignored"
    );
    assert!(rule.should_ignore(&txt, false), ".txt is now ignored");
    assert_eq!(rule.parse_count(), 2);
}

#[test]
fn empty_ignore_file_ignores_everything() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "");
    assert!(bounded(dir.path()).should_ignore(&dir.path().join("anyfile.mkv"), false));
}

#[test]
fn empty_ignore_file_ignores_its_own_directory() {
    let dir = tempfile::tempdir().unwrap();
    let movie = dir.path().join("Movie (2020)");
    write(&movie, ".ignore", "");
    let rule = bounded(dir.path());
    assert!(rule.should_ignore(&movie, true), "the directory itself");
    assert!(
        rule.should_ignore(&movie.join("deep/er/file.mkv"), false),
        "and everything below"
    );
    assert!(
        !rule.should_ignore(&dir.path().join("Other"), true),
        "siblings are untouched"
    );
}

#[test]
fn whitespace_only_ignore_file_ignores_everything() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "   \n\t\n   ");
    assert!(bounded(dir.path()).should_ignore(&dir.path().join("anyfile.mkv"), false));
}

#[test]
fn no_ignore_file_does_not_ignore() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!bounded(dir.path()).should_ignore(&dir.path().join("anyfile.mkv"), false));
}

#[test]
fn concurrent_access_is_thread_safe() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "*.tmp");
    let rule = Arc::new(bounded(dir.path()));
    let root = dir.path().to_path_buf();

    thread::scope(|scope| {
        for worker in 0..8 {
            let (rule, root) = (Arc::clone(&rule), root.clone());
            scope.spawn(move || {
                for i in 0..100 {
                    assert!(rule.should_ignore(&root.join(format!("test{worker}-{i}.tmp")), false));
                    assert!(
                        !rule.should_ignore(&root.join(format!("test{worker}-{i}.txt")), false)
                    );
                }
            });
        }
    });
}

#[test]
fn clear_cache_forgets_parsed_files() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "*.tmp");
    let rule = bounded(dir.path());
    let file = dir.path().join("test.tmp");

    assert!(rule.should_ignore(&file, false));
    rule.clear_directory_cache();
    assert!(
        rule.should_ignore(&file, false),
        "still works after clearing"
    );
    assert_eq!(rule.parse_count(), 2, "and re-parsed");
}

#[test]
fn deleted_ignore_file_is_handled() {
    let dir = tempfile::tempdir().unwrap();
    let ignore = write(dir.path(), ".ignore", "*.tmp");
    let rule = bounded(dir.path());
    let file = dir.path().join("test.tmp");

    assert!(rule.should_ignore(&file, false));
    fs::remove_file(ignore).unwrap();
    assert!(!rule.should_ignore(&file, false));
}

#[test]
fn parent_ignore_file_applies_to_subdirectories() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "*.tmp");
    let sub2 = dir.path().join("sub1/sub2");
    fs::create_dir_all(&sub2).unwrap();
    let rule = bounded(dir.path());
    assert!(rule.should_ignore(&sub2.join("test.tmp"), false));
    assert!(rule.should_ignore(&dir.path().join("sub1/test.tmp"), false));
    assert!(!rule.should_ignore(&sub2.join("test.mkv"), false));
}

#[test]
fn trailing_slash_pattern_matches_the_directory_only() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "videos/");
    let videos = dir.path().join("videos");
    fs::create_dir(&videos).unwrap();
    let rule = bounded(dir.path());
    assert!(rule.should_ignore(&videos, true));
    assert!(rule.should_ignore(&videos.join("movie.mkv"), false));
    // Unlike the unspecified upstream behaviour, a plain file called "videos" is kept.
    assert!(!rule.should_ignore(&dir.path().join("videos-file"), false));
}

#[test]
fn nested_ignore_files_override_outer_ones() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "*.mkv");
    let inner = dir.path().join("Keepers");
    write(&inner, ".ignore", "!*.mkv\n*.sample");
    let rule = bounded(dir.path());

    assert!(
        rule.should_ignore(&dir.path().join("a.mkv"), false),
        "outer rule"
    );
    assert!(
        !rule.should_ignore(&inner.join("b.mkv"), false),
        "inner file re-includes"
    );
    assert!(
        rule.should_ignore(&inner.join("b.sample"), false),
        "inner adds its own"
    );
}

#[test]
fn inner_ignore_all_overrides_an_outer_negation() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "!*.mkv");
    let inner = dir.path().join("Hidden");
    write(&inner, ".ignore", "");
    let rule = bounded(dir.path());
    assert!(!rule.should_ignore(&dir.path().join("a.mkv"), false));
    assert!(rule.should_ignore(&inner.join("a.mkv"), false));
}

#[test]
fn inner_file_without_an_opinion_keeps_the_outer_verdict() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ignore", "*.mkv");
    let inner = dir.path().join("Inner");
    write(&inner, ".ignore", "*.sample");
    assert!(bounded(dir.path()).should_ignore(&inner.join("a.mkv"), false));
}

#[test]
fn anchored_patterns_are_relative_to_their_own_ignore_file() {
    let dir = tempfile::tempdir().unwrap();
    let show = dir.path().join("Show");
    write(&show, ".ignore", "/Extras");
    let rule = bounded(dir.path());
    assert!(rule.should_ignore(&show.join("Extras"), true));
    assert!(rule.should_ignore(&show.join("Extras/clip.mkv"), false));
    assert!(!rule.should_ignore(&show.join("Season 1/Extras"), true));
}

#[test]
fn unreadable_ignore_directory_entry_is_not_a_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".ignore")).unwrap(); // a *directory* named .ignore
    assert!(!bounded(dir.path()).should_ignore(&dir.path().join("a.mkv"), false));
}

#[test]
fn invalid_utf8_in_ignore_file_is_tolerated() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".ignore"), b"*.tmp\n\xFF\xFE\n").unwrap();
    assert!(bounded(dir.path()).should_ignore(&dir.path().join("a.tmp"), false));
}

// ------------------------------------------------------------------ .nomedia

#[test]
fn nomedia_hides_the_directory_and_everything_below() {
    let dir = tempfile::tempdir().unwrap();
    let private = dir.path().join("Private");
    write(&private, ".nomedia", "");
    let rule = bounded(dir.path());
    assert!(rule.should_ignore(&private, true));
    assert!(rule.should_ignore(&private.join("deep/clip.mkv"), false));
    assert!(!rule.should_ignore(&dir.path().join("Public/clip.mkv"), false));
}

#[test]
fn nomedia_cannot_be_overridden_by_an_inner_negation() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".nomedia", "");
    let inner = dir.path().join("inner");
    write(&inner, ".ignore", "!*.mkv");
    assert!(bounded(dir.path()).should_ignore(&inner.join("a.mkv"), false));
}

// ------------------------------------------------------------------ library roots

#[test]
fn library_root_ignore_file_above_root_is_not_consulted() {
    let dir = tempfile::tempdir().unwrap();
    let library_root = dir.path().join("Movies");
    let movie = write(&library_root, "Movie (2020)/Movie (2020).mkv", "");
    write(dir.path(), ".ignore", "");

    let rule = DotIgnore::new();
    // Without library roots the walk reaches the file system root.
    assert!(rule.should_ignore(&movie, false));

    rule.set_library_roots(vec![library_root.clone()]);
    assert!(!rule.should_ignore(&movie, false));

    // A .ignore in the library root itself still applies.
    write(&library_root, ".ignore", "*.mkv");
    rule.clear_directory_cache();
    assert!(rule.should_ignore(&movie, false));
}

#[test]
fn library_root_with_trailing_separator_is_equivalent() {
    let dir = tempfile::tempdir().unwrap();
    let library_root = dir.path().join("Movies");
    let movie = write(&library_root, "Movie.mkv", "");
    write(dir.path(), ".ignore", "");
    let rule = DotIgnore::new();
    rule.set_library_roots(vec![
        Path::new(&format!(
            "{}{}",
            library_root.display(),
            std::path::MAIN_SEPARATOR
        ))
        .to_path_buf(),
    ]);
    assert!(!rule.should_ignore(&movie, false));
}

#[test]
fn library_root_nested_roots_stop_at_the_outermost() {
    let dir = tempfile::tempdir().unwrap();
    let outer = dir.path().join("Media");
    let inner = outer.join("Movies");
    fs::create_dir_all(&inner).unwrap();
    write(&outer, ".ignore", "*.mkv");

    let rule = DotIgnore::new();
    rule.set_library_roots(vec![inner.clone(), outer.clone()]);
    assert!(rule.should_ignore(&inner.join("Movie.mkv"), false));
}

#[test]
fn library_root_path_outside_libraries_walks_to_the_file_system_root() {
    let dir = tempfile::tempdir().unwrap();
    let library_root = dir.path().join("Movies");
    let other = dir.path().join("Other/Sub");
    fs::create_dir_all(&library_root).unwrap();
    fs::create_dir_all(&other).unwrap();
    write(dir.path(), ".ignore", "");

    let rule = DotIgnore::new();
    rule.set_library_roots(vec![library_root]);

    // A sibling whose name merely shares the root's prefix is not inside the library.
    assert!(rule.should_ignore(&dir.path().join("MoviesExtra/Movie.mkv"), false));
    assert!(rule.should_ignore(&other.join("Movie.mkv"), false));
}

#[test]
fn library_roots_provider_is_re_evaluated_on_each_check() {
    let dir = tempfile::tempdir().unwrap();
    let library_root = dir.path().join("Movies");
    let movie = write(&library_root, "Movie.mkv", "");
    write(dir.path(), ".ignore", "");

    let rule = DotIgnore::new();
    let enabled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&enabled);
    let root = library_root.clone();
    rule.set_library_roots_provider(move || {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            vec![root.clone()]
        } else {
            Vec::new()
        }
    });
    assert!(rule.should_ignore(&movie, false));
    enabled.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(!rule.should_ignore(&movie, false));
}

// ------------------------------------------------------------------ .mblink library roots

#[test]
fn mblink_library_root_ignore_file_above_root_is_not_consulted() {
    let dir = tempfile::tempdir().unwrap();
    let user_views = dir.path().join("root/default");
    let library_root = dir.path().join("media/Movies");
    let movie = write(&library_root, "Movie (2020)/Movie (2020).mkv", "");
    write(dir.path(), ".ignore", "");
    write(
        &user_views,
        "Movies/Movies.mblink",
        &format!("{}\n", library_root.display()),
    );

    let rule = DotIgnore::new();
    rule.set_user_views_path(user_views);
    assert!(!rule.should_ignore(&movie, false));
}

#[test]
fn mblink_user_views_path_missing_walks_to_the_file_system_root() {
    let dir = tempfile::tempdir().unwrap();
    let user_views = dir.path().join("root/default");
    let movie = write(
        &dir.path().join("media/Movies"),
        "Movie (2020)/Movie (2020).mkv",
        "",
    );
    write(dir.path(), ".ignore", "");

    assert!(!user_views.exists());
    let rule = DotIgnore::new();
    rule.set_user_views_path(user_views);
    assert!(rule.should_ignore(&movie, false));
}

#[test]
fn mblink_roots_are_read_from_each_view_folder() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Movies/Movies.mblink", "/data/movies\n");
    write(dir.path(), "Shows/Shows.MBLINK", "  /data/shows  \n\n");
    write(dir.path(), "Shows/notes.txt", "/not/a/root");
    write(dir.path(), "empty/empty.mblink", "   \n");
    let mut roots = library_roots_from_user_views(dir.path());
    roots.sort();
    assert_eq!(roots, [Path::new("/data/movies"), Path::new("/data/shows")]);
}

#[test]
fn mblink_roots_missing_directory_is_empty() {
    assert!(library_roots_from_user_views(Path::new("/definitely/not/here")).is_empty());
}

#[test]
fn debug_output_names_the_type() {
    assert!(format!("{:?}", DotIgnore::new()).starts_with("DotIgnore"));
}
