//! Where NFO files live next to media.
//!
//! The `*_nfo_paths` functions are pure: they list candidate paths in priority order.
//! The `find_*` functions return the first candidate that exists as a file.

use std::path::{Path, PathBuf};

/// How a movie is stored on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MovieLayout {
    /// A video file in a folder of its own.
    #[default]
    SeparateFolder,
    /// A video file sharing a folder with other movies.
    MixedFolder,
    /// A DVD folder (`path` is the directory holding `VIDEO_TS`).
    Dvd,
    /// A Blu-ray folder (`path` is the directory holding `BDMV`).
    BluRay,
}

fn with_nfo_extension(path: &Path) -> PathBuf {
    path.with_extension("nfo")
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new(""))
}

/// Candidate NFO paths for a movie, best first.
///
/// * mixed folder: `<name>.nfo` beside the file;
/// * separate folder: `<name>.nfo`, then `movie.nfo`, in the movie's folder;
/// * DVD / Blu-ray: `<folder>.nfo` inside the folder, the disc-structure NFO
///   (`VIDEO_TS/VIDEO_TS.nfo`, `BDMV/index.nfo`), then `movie.nfo`.
pub fn movie_nfo_paths(path: &Path, layout: MovieLayout) -> Vec<PathBuf> {
    match layout {
        MovieLayout::MixedFolder => vec![with_nfo_extension(path)],
        MovieLayout::SeparateFolder => {
            vec![with_nfo_extension(path), folder_of(path).join("movie.nfo")]
        }
        MovieLayout::Dvd | MovieLayout::BluRay => {
            let name = path
                .file_name()
                .map(|n| format!("{}.nfo", n.to_string_lossy()));
            let disc = if layout == MovieLayout::Dvd {
                "VIDEO_TS/VIDEO_TS.nfo"
            } else {
                "BDMV/index.nfo"
            };
            name.into_iter()
                .map(|n| path.join(n))
                .chain([path.join(disc), path.join("movie.nfo")])
                .collect()
        }
    }
}

/// Candidate NFO paths for an episode file: `<name>.nfo` beside it. Multi-episode files
/// share a single NFO.
pub fn episode_nfo_paths(path: &Path) -> Vec<PathBuf> {
    vec![with_nfo_extension(path)]
}

/// Candidate NFO paths for a series folder: `tvshow.nfo`.
pub fn series_nfo_paths(series_dir: &Path) -> Vec<PathBuf> {
    vec![series_dir.join("tvshow.nfo")]
}

/// Candidate NFO paths for a season folder: `season.nfo`.
pub fn season_nfo_paths(season_dir: &Path) -> Vec<PathBuf> {
    vec![season_dir.join("season.nfo")]
}

/// Candidate NFO paths for an album folder: `album.nfo`.
pub fn album_nfo_paths(album_dir: &Path) -> Vec<PathBuf> {
    vec![album_dir.join("album.nfo")]
}

/// Candidate NFO paths for an artist folder: `artist.nfo`.
pub fn artist_nfo_paths(artist_dir: &Path) -> Vec<PathBuf> {
    vec![artist_dir.join("artist.nfo")]
}

/// First candidate that exists as a regular file, according to `exists`.
pub fn first_existing_with(
    candidates: Vec<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    candidates.into_iter().find(|p| exists(p))
}

fn first_existing(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    first_existing_with(candidates, Path::is_file)
}

pub fn find_movie_nfo(path: &Path, layout: MovieLayout) -> Option<PathBuf> {
    first_existing(movie_nfo_paths(path, layout))
}

pub fn find_episode_nfo(path: &Path) -> Option<PathBuf> {
    first_existing(episode_nfo_paths(path))
}

pub fn find_series_nfo(series_dir: &Path) -> Option<PathBuf> {
    first_existing(series_nfo_paths(series_dir))
}

pub fn find_season_nfo(season_dir: &Path) -> Option<PathBuf> {
    first_existing(season_nfo_paths(season_dir))
}

pub fn find_album_nfo(album_dir: &Path) -> Option<PathBuf> {
    first_existing(album_nfo_paths(album_dir))
}

pub fn find_artist_nfo(artist_dir: &Path) -> Option<PathBuf> {
    first_existing(artist_nfo_paths(artist_dir))
}
