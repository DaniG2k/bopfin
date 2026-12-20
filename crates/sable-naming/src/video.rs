//! Video files, offline media, extras, multipart stacks and alternate versions.
use crate::{
    SEPARATORS, clean_datetime, extension, has_extension, leaf, music, parent, stem,
    try_clean_string, tv,
};
use std::collections::{BTreeMap, HashMap};

pub fn is_video(path: &str) -> bool {
    has_extension(
        path,
        &[
            "3g2", "3gp", "asf", "avi", "bdmv", "divx", "dvr-ms", "f4v", "flv", "img", "iso",
            "m2t", "m2ts", "m2v", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "ogm", "ogv",
            "rm", "rmvb", "strm", "ts", "vob", "webm", "wmv", "wtv",
        ],
    )
}

pub fn is_stub(path: &str) -> bool {
    has_extension(path, &["disc"])
}

pub fn stub_type(path: &str) -> Option<&'static str> {
    if !is_stub(path) {
        return None;
    }
    Some(match extension(stem(path)).to_ascii_lowercase().as_str() {
        "dvd" => "dvd",
        "hddvd" => "hddvd",
        "bluray" | "brrip" | "bd25" | "bd50" => "bluray",
        "vhs" => "vhs",
        "hdtv" | "pdtv" | "dsr" => "tv",
        _ => return None,
    })
}

pub fn format_3d(path: &str) -> Option<&'static str> {
    const FORMATS: [&str; 8] = ["hsbs", "sbs", "fsbs", "htab", "tab", "ftab", "mvc", "sbs3d"];
    leaf(path)
        .split(|c: char| !c.is_alphanumeric())
        .find_map(|word| FORMATS.into_iter().find(|f| f.eq_ignore_ascii_case(word)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraType {
    Trailer,
    ThemeSong,
    ThemeVideo,
    Scene,
    Clip,
    DeletedScene,
    Interview,
    BehindTheScenes,
    Featurette,
    Short,
    Sample,
    Unknown,
}

pub fn extra_type(path: &str, library_root: Option<&str>) -> Option<ExtraType> {
    use ExtraType::*;
    let dir = parent(path);
    let at_root = library_root
        .is_some_and(|root| root.trim_end_matches(['/', '\\']).eq_ignore_ascii_case(dir));
    let folder = if at_root {
        String::new()
    } else {
        leaf(dir).to_ascii_lowercase()
    };
    if music::is_audio(path) {
        return (stem(path).eq_ignore_ascii_case("theme") || folder == "theme-music")
            .then_some(ThemeSong);
    }
    if !is_video(path) {
        return None;
    }
    let category = match folder.as_str() {
        "behind the scenes" => BehindTheScenes,
        "deleted scenes" => DeletedScene,
        "interviews" => Interview,
        "scenes" => Scene,
        "samples" => Sample,
        "shorts" => Short,
        "trailers" => Trailer,
        "featurettes" => Featurette,
        "clips" => Clip,
        "backdrops" => ThemeVideo,
        "extra" | "extras" | "other" => Unknown,
        _ => {
            let name = stem(path);
            let token = name
                .rsplit(['-', '.', '_'])
                .next()?
                .trim()
                .trim_end_matches(|c: char| c.is_ascii_digit());
            match token.to_ascii_lowercase().as_str() {
                "trailer" => Trailer,
                "sample" => Sample,
                "scene" => Scene,
                "clip" => Clip,
                "deleted" | "deletedscene" => DeletedScene,
                "interview" => Interview,
                "behindthescenes" => BehindTheScenes,
                "featurette" => Featurette,
                "short" => Short,
                "extra" | "other" => Unknown,
                _ => return None,
            }
        }
    };
    Some(category)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFile<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub container: Option<&'a str>,
    pub year: Option<u16>,
    pub extra_type: Option<ExtraType>,
    pub format_3d: Option<&'static str>,
    pub is_stub: bool,
    pub stub_type: Option<&'static str>,
    pub is_directory: bool,
}

impl<'a> VideoFile<'a> {
    pub fn file_name(&self) -> &'a str {
        if self.is_directory {
            leaf(self.path)
        } else {
            stem(self.path)
        }
    }
}

pub fn resolve(path: &str) -> Option<VideoFile<'_>> {
    resolve_entry(path, false, None)
}
pub fn resolve_directory(path: &str) -> Option<VideoFile<'_>> {
    resolve_entry(path, true, None)
}

pub fn resolve_entry<'a>(
    path: &'a str,
    directory: bool,
    library_root: Option<&str>,
) -> Option<VideoFile<'a>> {
    let stub = !directory && is_stub(path);
    if !directory && !stub && !is_video(path) {
        return None;
    }
    let kind = if stub { stub_type(path) } else { None };
    let raw = if directory {
        leaf(path)
    } else if kind.is_some() {
        stem(stem(path))
    } else {
        stem(path)
    };
    if raw.trim().is_empty() {
        return None;
    }
    let (title, year) = clean_datetime(raw);
    let name = try_clean_string(title).unwrap_or(title);
    Some(VideoFile {
        path,
        name,
        year,
        container: (!directory).then(|| extension(path)),
        extra_type: if directory {
            None
        } else {
            extra_type(path, library_root)
        },
        is_directory: directory,
        format_3d: format_3d(path),
        is_stub: stub,
        stub_type: kind,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video<'a> {
    pub name: &'a str,
    pub files: Vec<VideoFile<'a>>,
    pub alternate_versions: Vec<Video<'a>>,
    pub extra_type: Option<ExtraType>,
}

impl<'a> Video<'a> {
    pub fn contains_file(&self, path: &str, directory: bool) -> bool {
        self.files
            .iter()
            .any(|f| f.is_directory == directory && f.path == path)
    }

    fn single(file: VideoFile<'a>) -> Self {
        Self {
            name: file.name,
            files: vec![file],
            alternate_versions: vec![],
            extra_type: file.extra_type,
        }
    }

    fn base(&self) -> &'a str {
        if self.files.len() > 1 {
            self.name
        } else {
            self.files[0].file_name()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    Movies,
    TvShows,
}

fn part(name: &str) -> Option<(&str, bool, u32)> {
    let c = pattern!(
        r"(?i)(?:[ ._-]+\(?|\(|(\]))(?:cd|dvd|disc|disk|part|pt)[ ._-]*([0-9]+|[a-d])\)?$"
    )
    .captures(name)?;
    let end = c.get(1).map_or(c.get(0)?.start(), |m| m.end());
    let prefix = name[..end].trim_end_matches(SEPARATORS);
    if prefix.is_empty() {
        return None;
    }
    let alpha = c[2].as_bytes()[0].is_ascii_alphabetic();
    let index = if alpha {
        u32::from(c[2].as_bytes()[0].to_ascii_lowercase() - b'a') + 1
    } else {
        c[2].parse().ok()?
    };
    Some((prefix, alpha, index))
}

// Files and directories, and numeric and alphabetic parts, form independent stacks.
fn split_stacks<'a>(
    files: impl IntoIterator<Item = VideoFile<'a>>,
) -> (Vec<Video<'a>>, Vec<Video<'a>>) {
    let mut parts = BTreeMap::new();
    let mut singles = Vec::new();
    for file in files {
        if file.extra_type.is_none()
            && let Some((name, alpha, n)) = part(file.file_name())
        {
            parts
                .entry((parent(file.path), name, file.is_directory, alpha))
                .or_insert_with(Vec::new)
                .push((n, file));
        } else {
            singles.push(Video::single(file));
        }
    }
    let mut stacks = Vec::new();
    for ((_, name, _, _), mut group) in parts {
        group.sort_by_key(|(n, _)| *n);
        if group.len() < 2 || group.windows(2).any(|w| w[0].0 == w[1].0) {
            singles.extend(group.into_iter().map(|(_, file)| Video::single(file)));
        } else {
            stacks.push(Video {
                name,
                files: group.into_iter().map(|(_, f)| f).collect(),
                alternate_versions: vec![],
                extra_type: None,
            });
        }
    }
    (stacks, singles)
}

pub fn resolve_stacks<'a>(files: impl IntoIterator<Item = VideoFile<'a>>) -> Vec<Video<'a>> {
    split_stacks(files).0
}

fn movie_version(name: &str, folder: &str) -> bool {
    if folder.is_empty()
        || !name
            .get(..folder.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(folder))
    {
        return false;
    }
    let suffix = name[folder.len()..].trim_start();
    suffix.is_empty()
        || suffix.starts_with(['-', '.', '_'])
        || (suffix.starts_with('[') && suffix.matches('[').count() == suffix.matches(']').count())
}

fn resolution(name: &str) -> u16 {
    let Some(c) = pattern!(r"(?i)(?:^|[^a-z0-9])([0-9]{3,4})[pi]\b|(?:^|[^a-z0-9])(4k|uhd|8k)\b")
        .captures(name)
    else {
        return 0;
    };
    if let Some(n) = c.get(1) {
        n.as_str().parse().unwrap_or(0)
    } else if c[2].eq_ignore_ascii_case("8k") {
        4320
    } else {
        2160
    }
}

pub fn resolve_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<Video<'a>> {
    resolve_files(paths.into_iter().filter_map(resolve), Collection::Movies)
}

/// Stack parts first, then rank complete versions. Extras never join version groups.
pub fn resolve_files<'a>(
    files: impl IntoIterator<Item = VideoFile<'a>>,
    collection: Collection,
) -> Vec<Video<'a>> {
    let (stacks, singles) = split_stacks(files);
    let mut groups: Vec<Vec<Video<'a>>> = Vec::new();
    let mut positions = HashMap::new();
    let mut extras = Vec::new();
    for v in stacks.into_iter().chain(singles) {
        if v.extra_type.is_some() {
            extras.push(v);
            continue;
        }
        let file = v.files[0];
        let dir = parent(file.path);
        let key = match collection {
            Collection::Movies => {
                movie_version(v.base(), leaf(dir)).then_some((dir, file.year, None))
            }
            Collection::TvShows => tv::parse_episode(file.path)
                .and_then(|e| Some((dir, Some(e.season?), Some(e.episode?)))),
        };
        let index = key.map_or(groups.len(), |k| {
            *positions.entry(k).or_insert(groups.len())
        });
        if index == groups.len() {
            groups.push(Vec::new());
        }
        groups[index].push(v);
    }
    let mut result = Vec::new();
    for mut versions in groups {
        if versions.len() > 1 {
            versions.sort_by_cached_key(|v| {
                let file = v.files[0];
                let folder = leaf(parent(file.path));
                let exact = collection == Collection::Movies
                    && file.file_name().eq_ignore_ascii_case(folder);
                (
                    !exact,
                    v.files.len() == 1,
                    std::cmp::Reverse(resolution(v.base())),
                    v.base().to_lowercase(),
                )
            });
        }
        let mut iter = versions.into_iter();
        if let Some(mut main) = iter.next() {
            main.alternate_versions = iter.collect();
            result.push(main);
        }
    }
    result.extend(extras);
    result
}

/// A custom video extra pattern, matched against the filename including its extension.
#[derive(Debug, Clone)]
pub struct ExtraRule {
    pub kind: ExtraType,
    pub regex: regex::Regex,
}

impl ExtraRule {
    pub fn classify(&self, path: &str) -> Option<ExtraType> {
        (is_video(path) && self.regex.is_match(leaf(path))).then_some(self.kind)
    }
}
