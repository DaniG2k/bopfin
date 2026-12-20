//! Local artwork discovery: `poster`, `fanart`, `backdrop`, `folder`, `cover`, `thumb`,
//! `banner`, `clearlogo` and friends.

mod common;

use common::write;
use sable_metadata::artwork::{
    SeasonRef, artwork_of, best_artwork, classify_image_name, classify_season_image,
    discover_artwork, is_image_file,
};
use sable_metadata::model::ImageKind;
use std::path::Path;

fn kind(name: &str) -> Option<ImageKind> {
    classify_image_name(name, None).map(|c| c.kind)
}

#[test]
fn poster_family_is_primary() {
    for name in [
        "poster.jpg",
        "folder.png",
        "cover.jpeg",
        "default.webp",
        "POSTER.JPG",
        "Folder.Jpg",
    ] {
        assert_eq!(kind(name), Some(ImageKind::Primary), "{name}");
    }
}

#[test]
fn fanart_and_backdrop_are_backdrops() {
    for name in ["fanart.jpg", "backdrop.png", "background.jpg", "Fanart.JPG"] {
        assert_eq!(kind(name), Some(ImageKind::Backdrop), "{name}");
    }
}

#[test]
fn thumb_banner_logo_art_disc() {
    assert_eq!(kind("thumb.jpg"), Some(ImageKind::Thumb));
    assert_eq!(kind("landscape.jpg"), Some(ImageKind::Thumb));
    assert_eq!(kind("banner.jpg"), Some(ImageKind::Banner));
    assert_eq!(kind("clearlogo.png"), Some(ImageKind::Logo));
    assert_eq!(kind("logo.png"), Some(ImageKind::Logo));
    assert_eq!(kind("clearart.png"), Some(ImageKind::Art));
    assert_eq!(kind("discart.png"), Some(ImageKind::Disc));
    assert_eq!(kind("cdart.png"), Some(ImageKind::Disc));
    assert_eq!(kind("disc.png"), Some(ImageKind::Disc));
}

#[test]
fn every_supported_extension_is_recognised() {
    for ext in ["jpg", "jpeg", "png", "webp", "tbn", "avif", "gif", "PNG"] {
        assert_eq!(
            kind(&format!("poster.{ext}")),
            Some(ImageKind::Primary),
            "{ext}"
        );
    }
}

#[test]
fn unsupported_and_unrelated_names_are_rejected() {
    for name in [
        "poster.txt",
        "poster.nfo",
        "poster",
        ".jpg",
        "holiday.jpg",
        "posters.jpg",
        "poster2.jpg",
        "movie.mkv",
    ] {
        assert_eq!(kind(name), None, "{name}");
    }
}

#[test]
fn numbered_backdrops_carry_their_index() {
    for (name, index) in [
        ("fanart1.jpg", 1),
        ("backdrop-2.png", 2),
        ("background_3.jpg", 3),
        ("fanart 4.jpg", 4),
    ] {
        let c = classify_image_name(name, None).unwrap();
        assert_eq!(
            (c.kind, c.index),
            (ImageKind::Backdrop, Some(index)),
            "{name}"
        );
    }
    assert_eq!(classify_image_name("fanart.jpg", None).unwrap().index, None);
}

#[test]
fn only_backdrops_may_be_numbered() {
    assert_eq!(kind("banner1.jpg"), None);
    assert_eq!(kind("thumb2.jpg"), None);
}

#[test]
fn media_specific_names() {
    let c = |name| classify_image_name(name, Some("Movie (2020)"));
    assert_eq!(
        c("Movie (2020).jpg").map(|c| (c.kind, c.media_specific)),
        Some((ImageKind::Primary, true))
    );
    assert_eq!(
        c("Movie (2020)-poster.jpg").map(|c| (c.kind, c.media_specific)),
        Some((ImageKind::Primary, true))
    );
    assert_eq!(
        c("Movie (2020)-fanart.jpg").map(|c| c.kind),
        Some(ImageKind::Backdrop)
    );
    assert_eq!(
        c("Movie (2020)-fanart2.jpg").map(|c| c.index),
        Some(Some(2))
    );
    assert_eq!(
        c("Movie (2020)-thumb.png").map(|c| c.kind),
        Some(ImageKind::Thumb)
    );
    assert_eq!(
        c("Movie (2020)-clearlogo.png").map(|c| c.kind),
        Some(ImageKind::Logo)
    );
    assert_eq!(
        c("movie (2020)-BANNER.jpg").map(|c| c.kind),
        Some(ImageKind::Banner),
        "case-insensitive"
    );
    assert_eq!(
        c("Movie (2020).poster.jpg").map(|c| c.kind),
        Some(ImageKind::Primary),
        "dot separator"
    );
}

#[test]
fn generic_names_still_work_with_a_media_stem() {
    let c = classify_image_name("poster.jpg", Some("Movie")).unwrap();
    assert!(!c.media_specific);
}

#[test]
fn another_movies_artwork_is_not_claimed() {
    assert_eq!(
        classify_image_name("Other Movie-poster.jpg", Some("Movie")),
        None
    );
    assert_eq!(classify_image_name("Movie 2.jpg", Some("Movie")), None);
}

#[test]
fn media_stem_with_multibyte_characters_does_not_panic() {
    assert_eq!(classify_image_name("é.jpg", Some("日本語")), None);
    assert!(classify_image_name("日本語-poster.jpg", Some("日本語")).is_some());
}

#[test]
fn season_artwork() {
    assert_eq!(
        classify_season_image("season01-poster.jpg"),
        Some((SeasonRef::Number(1), ImageKind::Primary))
    );
    assert_eq!(
        classify_season_image("season12-banner.png"),
        Some((SeasonRef::Number(12), ImageKind::Banner))
    );
    assert_eq!(
        classify_season_image("season02-landscape.jpg"),
        Some((SeasonRef::Number(2), ImageKind::Thumb))
    );
    assert_eq!(
        classify_season_image("season-specials-poster.jpg"),
        Some((SeasonRef::Specials, ImageKind::Primary))
    );
    assert_eq!(
        classify_season_image("season-all-poster.jpg"),
        Some((SeasonRef::All, ImageKind::Primary))
    );
    assert_eq!(
        classify_season_image("season03.jpg"),
        Some((SeasonRef::Number(3), ImageKind::Primary))
    );
    assert_eq!(
        classify_season_image("season-specials.jpg"),
        Some((SeasonRef::Specials, ImageKind::Primary))
    );
}

#[test]
fn season_artwork_rejects_other_names() {
    for name in [
        "poster.jpg",
        "seasonal.jpg",
        "season01-nonsense.jpg",
        "season01-poster.txt",
        "season.jpg",
    ] {
        assert_eq!(classify_season_image(name), None, "{name}");
    }
}

#[test]
fn is_image_file_checks_extension_only() {
    assert!(is_image_file("a.JPG"));
    assert!(!is_image_file("a.mkv"));
    assert!(!is_image_file("jpg"));
    assert!(!is_image_file(".png"));
}

#[test]
fn discover_lists_and_ranks_artwork_in_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "folder.jpg",
        "poster.png",
        "fanart.jpg",
        "fanart2.jpg",
        "banner.jpg",
        "clearlogo.png",
        "thumb.jpg",
        "notes.txt",
        "movie.mkv",
    ] {
        write(dir.path(), name, "");
    }
    let found = discover_artwork(dir.path(), None).unwrap();
    assert_eq!(found.len(), 7);

    // `poster` outranks `folder` among primaries.
    assert_eq!(
        best_artwork(&found, ImageKind::Primary)
            .unwrap()
            .path
            .file_name()
            .unwrap(),
        "poster.png"
    );
    // `fanart` outranks the numbered one.
    let backdrops: Vec<_> = artwork_of(&found, ImageKind::Backdrop)
        .map(|a| a.path.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(backdrops, ["fanart.jpg", "fanart2.jpg"]);
    assert!(best_artwork(&found, ImageKind::Banner).is_some());
    assert!(best_artwork(&found, ImageKind::Logo).is_some());
    assert!(best_artwork(&found, ImageKind::Thumb).is_some());
    assert!(best_artwork(&found, ImageKind::Disc).is_none());
}

#[test]
fn media_specific_artwork_outranks_generic() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["poster.jpg", "Movie-poster.jpg", "folder.jpg"] {
        write(dir.path(), name, "");
    }
    let found = discover_artwork(dir.path(), Some("Movie")).unwrap();
    let best = best_artwork(&found, ImageKind::Primary).unwrap();
    assert_eq!(best.path.file_name().unwrap(), "Movie-poster.jpg");
    assert!(best.media_specific);
}

#[test]
fn discover_includes_extrafanart_folder_after_regular_backdrops() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "fanart.jpg", "");
    write(dir.path(), "extrafanart/b.jpg", "");
    write(dir.path(), "extrafanart/a.jpg", "");
    write(dir.path(), "extrafanart/readme.txt", "");
    let found = discover_artwork(dir.path(), None).unwrap();
    let backdrops: Vec<_> = artwork_of(&found, ImageKind::Backdrop)
        .map(|a| a.path.clone())
        .collect();
    assert_eq!(backdrops.len(), 3);
    assert_eq!(backdrops[0], dir.path().join("fanart.jpg"));
    assert_eq!(backdrops[1], dir.path().join("extrafanart/a.jpg"));
    assert_eq!(backdrops[2], dir.path().join("extrafanart/b.jpg"));
}

#[test]
fn discover_in_missing_or_empty_directory_is_empty() {
    assert!(
        discover_artwork(Path::new("/definitely/not/here"), None)
            .unwrap()
            .is_empty()
    );
    let dir = tempfile::tempdir().unwrap();
    assert!(discover_artwork(dir.path(), None).unwrap().is_empty());
}

#[test]
fn discover_ignores_subdirectories_named_like_images() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("poster.jpg")).unwrap();
    assert!(discover_artwork(dir.path(), None).unwrap().is_empty());
}

#[test]
fn discover_on_a_file_path_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "a.txt", "");
    assert!(discover_artwork(&file, None).is_err());
}
