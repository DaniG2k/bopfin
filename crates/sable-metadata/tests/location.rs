//! NFO location rules. Ported from Jellyfin's `MovieNfoLocationTests` (save paths) and
//! extended to the read side (`find_*`) and the other item kinds.

mod common;

use common::write;
use sable_metadata::location::{
    MovieLayout, album_nfo_paths, episode_nfo_paths, find_album_nfo, find_artist_nfo,
    find_episode_nfo, find_movie_nfo, find_season_nfo, find_series_nfo, first_existing_with,
    movie_nfo_paths, season_nfo_paths, series_nfo_paths,
};
use std::path::{Path, PathBuf};

fn paths(items: &[&str]) -> Vec<PathBuf> {
    items.iter().map(PathBuf::from).collect()
}

#[test]
fn movie_mixed_folder_has_a_single_candidate() {
    let found = movie_nfo_paths(
        Path::new("/media/movies/Avengers Endgame.mp4"),
        MovieLayout::MixedFolder,
    );
    assert_eq!(found, paths(&["/media/movies/Avengers Endgame.nfo"]));
}

#[test]
fn movie_separate_folder_has_named_and_generic_candidates() {
    let found = movie_nfo_paths(
        Path::new("/media/movies/Avengers Endgame/Avengers Endgame.mp4"),
        MovieLayout::SeparateFolder,
    );
    assert_eq!(found.len(), 2);
    assert!(found.contains(&PathBuf::from(
        "/media/movies/Avengers Endgame/Avengers Endgame.nfo"
    )));
    assert!(found.contains(&PathBuf::from("/media/movies/Avengers Endgame/movie.nfo")));
}

#[test]
fn movie_separate_folder_prefers_the_named_nfo() {
    let found = movie_nfo_paths(Path::new("/m/Movie/Movie.mkv"), MovieLayout::default());
    assert_eq!(found[0], Path::new("/m/Movie/Movie.nfo"));
    assert_eq!(found[1], Path::new("/m/Movie/movie.nfo"));
}

#[test]
fn movie_dvd_adds_the_video_ts_candidate() {
    let found = movie_nfo_paths(
        Path::new("/media/movies/Avengers Endgame"),
        MovieLayout::Dvd,
    );
    assert_eq!(found.len(), 3);
    assert!(found.contains(&PathBuf::from(
        "/media/movies/Avengers Endgame/Avengers Endgame.nfo"
    )));
    assert!(found.contains(&PathBuf::from(
        "/media/movies/Avengers Endgame/VIDEO_TS/VIDEO_TS.nfo"
    )));
    assert!(found.contains(&PathBuf::from("/media/movies/Avengers Endgame/movie.nfo")));
}

#[test]
fn movie_bluray_adds_the_bdmv_candidate() {
    let found = movie_nfo_paths(Path::new("/media/movies/Heat"), MovieLayout::BluRay);
    assert_eq!(found.len(), 3);
    assert!(found.contains(&PathBuf::from("/media/movies/Heat/Heat.nfo")));
    assert!(found.contains(&PathBuf::from("/media/movies/Heat/BDMV/index.nfo")));
    assert!(found.contains(&PathBuf::from("/media/movies/Heat/movie.nfo")));
}

#[test]
fn only_the_extension_is_replaced_for_names_with_dots() {
    let found = movie_nfo_paths(
        Path::new("/m/Mr. Nobody (2009)/Mr. Nobody (2009).mkv"),
        MovieLayout::MixedFolder,
    );
    assert_eq!(
        found,
        paths(&["/m/Mr. Nobody (2009)/Mr. Nobody (2009).nfo"])
    );
}

#[test]
fn episode_nfo_sits_beside_the_file() {
    assert_eq!(
        episode_nfo_paths(Path::new("/tv/Show/Season 1/Show S01E01.mkv")),
        paths(&["/tv/Show/Season 1/Show S01E01.nfo"])
    );
}

#[test]
fn series_season_and_album_candidates() {
    assert_eq!(
        series_nfo_paths(Path::new("/tv/Show")),
        paths(&["/tv/Show/tvshow.nfo"])
    );
    assert_eq!(
        season_nfo_paths(Path::new("/tv/Show/Season 1")),
        paths(&["/tv/Show/Season 1/season.nfo"])
    );
    assert_eq!(
        album_nfo_paths(Path::new("/music/U2/Boy")),
        paths(&["/music/U2/Boy/album.nfo"])
    );
}

#[test]
fn find_movie_nfo_prefers_the_named_file_when_both_exist() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Movie/Movie.mkv", "");
    let named = write(dir.path(), "Movie/Movie.nfo", "<movie/>");
    write(dir.path(), "Movie/movie.nfo", "<movie/>");
    let found = find_movie_nfo(
        &dir.path().join("Movie/Movie.mkv"),
        MovieLayout::SeparateFolder,
    );
    assert_eq!(found.as_deref(), Some(named.as_path()));
}

#[test]
fn find_movie_nfo_falls_back_to_movie_nfo() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Movie/Some Release Name.mkv", "");
    let generic = write(dir.path(), "Movie/movie.nfo", "<movie/>");
    let found = find_movie_nfo(
        &dir.path().join("Movie/Some Release Name.mkv"),
        MovieLayout::SeparateFolder,
    );
    assert_eq!(found.as_deref(), Some(generic.as_path()));
}

#[test]
fn find_movie_nfo_in_a_mixed_folder_ignores_movie_nfo() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "A.mkv", "");
    write(dir.path(), "movie.nfo", "<movie/>");
    assert_eq!(
        find_movie_nfo(&dir.path().join("A.mkv"), MovieLayout::MixedFolder),
        None
    );
}

#[test]
fn find_movie_nfo_for_a_dvd_folder() {
    let dir = tempfile::tempdir().unwrap();
    let disc = write(dir.path(), "Disc Movie/VIDEO_TS/VIDEO_TS.nfo", "<movie/>");
    let found = find_movie_nfo(&dir.path().join("Disc Movie"), MovieLayout::Dvd);
    assert_eq!(found.as_deref(), Some(disc.as_path()));
}

#[test]
fn find_returns_none_when_nothing_exists() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        find_movie_nfo(&dir.path().join("x.mkv"), MovieLayout::SeparateFolder),
        None
    );
    assert_eq!(find_episode_nfo(&dir.path().join("x.mkv")), None);
    assert_eq!(find_series_nfo(dir.path()), None);
    assert_eq!(find_season_nfo(dir.path()), None);
    assert_eq!(find_album_nfo(dir.path()), None);
    assert_eq!(find_artist_nfo(dir.path()), None);
}

#[test]
fn a_directory_named_like_an_nfo_is_not_a_match() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("tvshow.nfo")).unwrap();
    assert_eq!(find_series_nfo(dir.path()), None);
}

#[test]
fn find_episode_series_season_album_artist() {
    let dir = tempfile::tempdir().unwrap();
    let episode = write(
        dir.path(),
        "Show/Season 1/Show S01E01.nfo",
        "<episodedetails/>",
    );
    let series = write(dir.path(), "Show/tvshow.nfo", "<tvshow/>");
    let season = write(dir.path(), "Show/Season 1/season.nfo", "<season/>");
    let album = write(dir.path(), "Band/Album/album.nfo", "<album/>");
    let artist = write(dir.path(), "Band/artist.nfo", "<artist/>");

    assert_eq!(
        find_episode_nfo(&dir.path().join("Show/Season 1/Show S01E01.mkv")),
        Some(episode)
    );
    assert_eq!(find_series_nfo(&dir.path().join("Show")), Some(series));
    assert_eq!(
        find_season_nfo(&dir.path().join("Show/Season 1")),
        Some(season)
    );
    assert_eq!(find_album_nfo(&dir.path().join("Band/Album")), Some(album));
    assert_eq!(find_artist_nfo(&dir.path().join("Band")), Some(artist));
}

#[test]
fn candidates_can_be_resolved_against_a_virtual_file_system() {
    let existing = [PathBuf::from("/m/Movie/movie.nfo")];
    let found = first_existing_with(
        movie_nfo_paths(Path::new("/m/Movie/Movie.mkv"), MovieLayout::SeparateFolder),
        |p| existing.iter().any(|e| e == p),
    );
    assert_eq!(found, Some(PathBuf::from("/m/Movie/movie.nfo")));
}

#[test]
fn located_nfo_can_be_parsed() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "M/M.mkv", "");
    write(dir.path(), "M/M.nfo", "<movie><title>Found</title></movie>");
    let nfo = find_movie_nfo(&dir.path().join("M/M.mkv"), MovieLayout::SeparateFolder).unwrap();
    let movie = sable_metadata::parse_movie_nfo_file(nfo).unwrap();
    assert_eq!(movie.title.as_deref(), Some("Found"));
}
