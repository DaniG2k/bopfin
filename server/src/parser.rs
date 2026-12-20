//! Pure path and filename parsing. Nothing in here touches the filesystem.
//!
//! `sable-naming` recognises numbering, season folders, extras and subtitle suffixes; this
//! module adds what the library needs on top: titles, years, show folders and grouping keys.
//!
//! All paths are relative to a library root and use `/` as separator.

use std::sync::LazyLock;

use chrono::Datelike;
use regex::Regex;
use sable_core_ext::strings;
use sable_metadata::{ProviderKind, ids::extract_ids_from_name};
use sable_naming::{
    external::ExternalPathParser,
    try_clean_string, tv,
    video::{self, ExtraType},
};

pub const VIDEO_EXTENSIONS: &[&str] =
    &["mp4", "mkv", "avi", "ogm", "m4v", "mov", "webm", "ts", "wmv", "flv", "mpg", "mpeg", "m2ts", "ogv", "divx"];
pub const AUDIO_EXTENSIONS: &[&str] =
    &["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "aiff", "alac", "wv", "ape", "wma", "aif", "oga"];
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "vtt", "ass", "ssa"];
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

macro_rules! re {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("valid pattern"));
    };
}

/// Splits `Movie.2020.mkv` into its stem and lowercase extension.
pub fn split_ext(name: &str) -> (&str, String) {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, ext.to_ascii_lowercase()),
        _ => (name, String::new()),
    }
}

pub fn has_ext(name: &str, extensions: &[&str]) -> bool {
    extensions.contains(&split_ext(name).1.as_str())
}

/// Directory part and file name of a relative path; the root directory is `""`.
pub fn split_dir(rel: &str) -> (&str, &str) {
    rel.rsplit_once('/').unwrap_or(("", rel))
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") }
}

// --- Title cleaning -----------------------------------------------------------------

re!(BRACKETED, r"\[[^\]]*\]|\{[^}]*\}");
re!(PAREN_YEAR, r"\(\s*((?:18|19|20|21)\d{2})(?:\s*[-–]\s*(?:\d{4})?)?\s*\)");
re!(BARE_YEAR, r"\b((?:19|20)\d{2})\b");
re!(
    RELEASE_TAG,
    r"(?ix)\b(?:
        \d{3,4}[pi] | [48]k | uhd | blu-?ray | b[dr]-?rip | bdremux | dvd(?:-?rip|scr|[59])? | web-?(?:rip|dl) | webrip |
        hd-?(?:tv|rip|cam) | pdtv | dsr | vhs-?rip | x\.?26[45] | h\.?\s?26[45] | hevc | avc | av1 | xvid | divx | remux |
        hdr(?:10)?\+? | dolby\s?vision | 10-?bit | dts(?:-?(?:hd|x|es))? | true-?hd | e?ac-?3 | aac(?:\d(?:\.\d)?)? |
        dd[p+]?5\.1 | 5\.1 | 7\.1 | multi(?:-?sub)? | proper | repack | dual-?audio | amzn | nf | dsnp
    )(?:\b|$)"
);

fn tidy(s: &str) -> String {
    // Dots and underscores are word separators only in names that do not use spaces;
    // "Mr. Robot" has to keep its dot.
    let s = if s.trim().contains(' ') { s.replace('_', " ") } else { s.replace(['.', '_'], " ") };
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | ',' | '+'))
        .replace(" ()", "")
        .trim()
        .to_owned()
}

fn max_year() -> i64 {
    i64::from(chrono::Utc::now().year()) + 2
}

/// Splits a release-style name into its title and, when present, the year.
pub fn parse_title(raw: &str) -> (String, Option<i64>) {
    let name = BRACKETED.replace_all(raw, " ");
    let name = if name.trim().is_empty() { raw.into() } else { name };

    let valid = |y: &str| y.parse::<i64>().ok().filter(|y| (1870..=max_year()).contains(y));
    if let Some(m) = PAREN_YEAR.captures_iter(&name).filter(|m| valid(&m[1]).is_some()).last() {
        let title = tidy(&name[..m.get(0).unwrap().start()]);
        if !title.is_empty() {
            return (title, valid(&m[1]));
        }
    }
    let tag = RELEASE_TAG.find_iter(&name).find(|m| !tidy(&name[..m.start()]).is_empty());
    let end = tag.map_or(name.len(), |m| m.start());
    let head = try_clean_string(&name[..end]).unwrap_or(&name[..end]);
    if let Some(m) = BARE_YEAR.captures_iter(head).filter(|m| valid(&m[1]).is_some()).last() {
        let title = tidy(&head[..m.get(0).unwrap().start()]);
        // "1917" and "2012" are titles, not years.
        if !title.is_empty() {
            return (title, valid(&m[1]));
        }
    }
    let title = tidy(head);
    (if title.is_empty() { tidy(raw) } else { title }, None)
}

/// Title without leading article and accents, for alphabetical ordering.
pub fn sort_title(title: &str) -> String {
    strings::sort_title(title)
}

/// TMDB id in a file or folder name, such as `Heat (1995) {tmdb-949}`.
pub fn tmdb_id(name: &str) -> Option<i64> {
    extract_ids_from_name(name).get(ProviderKind::Tmdb)?.parse().ok()
}

/// Case- and punctuation-insensitive form used to group albums, artists and shows.
pub fn match_key(s: &str) -> String {
    let key: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // Names made only of symbols ("!!!") must not all collapse into the empty key.
    if key.is_empty() { s.trim().to_lowercase() } else { key }
}

// --- Movies -------------------------------------------------------------------------

re!(PART_SUFFIX, r"(?i)[-_. ]+(?:cd|dvd|disc|disk|part|pt)[-_. ]?(\d{1,2})$");

const EXTRA_DIRS: &[&str] = &[
    "extras",
    "trailers",
    "sample",
    "samples",
    "featurettes",
    "behind the scenes",
    "deleted scenes",
    "interviews",
    "scenes",
    "shorts",
    "clips",
    "backdrops",
    "theme-music",
];

/// Trailers, samples and bonus material that must not show up as library items.
pub fn is_extra(rel: &str) -> bool {
    let (dir, name) = split_dir(rel);
    let stem = split_ext(name).0.to_lowercase();
    // "Short.mkv" and "The.Other.mkv" are films, "Heat-short.mkv" is not.
    let is_suffix = stem.contains(['-', '.', '_']) && !stem.ends_with("other");
    let named = match video::extra_type(name, None) {
        Some(ExtraType::Trailer | ExtraType::Sample) => true,
        kind => kind.is_some() && is_suffix,
    };
    if named || stem.ends_with(" trailer") || stem.ends_with(" sample") {
        return true;
    }
    // A top-level "Extras" folder is far more likely to be the TV show.
    dir.split('/').skip(1).any(|part| EXTRA_DIRS.iter().any(|extra| part.eq_ignore_ascii_case(extra)))
}

#[derive(Debug, PartialEq)]
pub struct MovieName {
    pub title: String,
    pub year: Option<i64>,
    /// The name came from a folder dedicated to this movie.
    pub from_folder: bool,
    pub tmdb_id: Option<i64>,
}

pub fn parse_movie(rel: &str, only_video_in_dir: bool) -> MovieName {
    let (dir, name) = split_dir(rel);
    let (stem, _) = split_ext(name);
    let part = PART_SUFFIX.captures(stem).map(|m| m[1].to_owned());
    let stem = if part.is_some() { &stem[..PART_SUFFIX.find(stem).unwrap().start()] } else { stem };
    let (mut title, mut year) = parse_title(stem);
    let mut from_folder = false;
    let mut tmdb_id = tmdb_id(name);
    if !dir.is_empty() {
        let folder = split_dir(dir).1;
        let (folder_title, folder_year) = parse_title(folder);
        let same = match_key(&folder_title) == match_key(&title);
        // A folder with a year describes one movie; trust it unless the file disagrees.
        if folder_year.is_some() && (same || only_video_in_dir) && (year.is_none() || year == folder_year) {
            (title, year, from_folder) = (folder_title, folder_year, true);
            tmdb_id = tmdb_id.or_else(|| self::tmdb_id(folder));
        }
    }
    if let Some(part) = part {
        title = format!("{title} (Part {})", part.trim_start_matches('0'));
    }
    MovieName { title, year, from_folder, tmdb_id }
}

// --- TV -----------------------------------------------------------------------------

re!(SEASON_DIR, r"(?i)^(?:season|series|staffel|saison|stagione|temporada|seizoen|s)[ ._-]*(\d{1,4})\b");
re!(DISC_DIR, r"(?i)^(?:cd|dvd|disc|disk|vol|volume)[ ._-]*\d+$");
re!(VIDEO_CODEC, r"(?i)\b[xh][. ]?26[45]\b");
re!(VERSION, r"(?i)(\d)v\d\b");
re!(SEASON_IN_NAME, r"(?i)[ ._-]+(?:s\d{1,2}(?:[ ._-]?(?:e\d+|-?\s?s\d{1,2}))?|season[ ._-]*\d+|complete)\b.*$");

/// Season number of a folder such as `Season 01`, `S2` or `Specials`.
pub fn season_of_dir(dir: &str) -> Option<i64> {
    let (show, name) = split_dir(dir);
    if name.eq_ignore_ascii_case("specials") || name.eq_ignore_ascii_case("special") {
        return Some(0);
    }
    // Plain numbers are not taken for seasons: "24" is a show.
    match tv::parse_season(name, show, true) {
        Some(season) => Some(i64::from(season)),
        None => SEASON_DIR.captures(name)?[1].parse().ok(),
    }
}

#[derive(Debug, PartialEq)]
pub struct EpisodeName {
    pub show_title: String,
    pub show_year: Option<i64>,
    /// Folder holding the show's metadata; `None` for files at the library root.
    pub show_dir: Option<String>,
    pub season: i64,
    pub episode: Option<i64>,
    pub title: Option<String>,
    /// TMDB id of the show.
    pub tmdb_id: Option<i64>,
}

/// `is_show_dir` tells whether a folder is known to be a show, i.e. has a `tvshow.nfo`.
pub fn parse_episode(rel: &str, is_show_dir: impl Fn(&str) -> bool) -> EpisodeName {
    let (dir, name) = split_dir(rel);
    // "05v2" is the second release of episode 5.
    let stem = VERSION.replace_all(split_ext(name).0, "$1");
    let stem = stem.as_ref();

    let ancestors: Vec<&str> =
        std::iter::successors((!dir.is_empty()).then_some(dir), |d| d.rsplit_once('/').map(|(p, _)| p)).collect();
    let is_sub = |d: &&str| season_of_dir(d).is_some() || DISC_DIR.is_match(split_dir(d).1);
    let dir_season = ancestors.iter().filter(|d| d.contains('/')).find_map(|d| season_of_dir(d));
    let show_dir = ancestors
        .iter()
        .find(|d| is_show_dir(d))
        .or_else(|| {
            // The folder right above the season folders, otherwise the top-level one.
            let seasons = ancestors.iter().rposition(|d| d.contains('/') && is_sub(d));
            seasons.map_or(ancestors.last(), |i| ancestors.get(i + 1))
        })
        .map(|d| (*d).to_owned());

    let folder = show_dir.as_deref().map(|dir| {
        let name = split_dir(dir).1;
        let (title, year) = parse_title(&SEASON_IN_NAME.replace(name, ""));
        (title, year.or_else(|| parse_title(name).1))
    });
    let numbering = number_episode(stem, folder.as_ref().map(|f| f.0.as_str()));
    let (season, episode, at, rest) = match numbering {
        Some(n) => (n.season, Some(n.episode), n.at, &stem[n.end..]),
        None => (None, None, 0, stem),
    };
    let (show_title, show_year) = folder.unwrap_or_else(|| parse_title(if at > 0 { &stem[..at] } else { stem }));
    EpisodeName {
        title: episode_title(rest, &show_title),
        show_title,
        show_year,
        tmdb_id: show_dir.as_deref().and_then(|dir| tmdb_id(split_dir(dir).1)),
        show_dir,
        season: season.or(dir_season).unwrap_or(1),
        episode,
    }
}

struct Numbering {
    season: Option<i64>,
    episode: i64,
    /// The show's name ends at `at`, the numbering at `end`.
    at: usize,
    end: usize,
}

fn number_episode(stem: &str, show: Option<&str>) -> Option<Numbering> {
    // "05 x264" is not episode 264 of season 5. Same length, so that positions stay valid.
    let masked = VIDEO_CODEC.replace_all(stem, |m: &regex::Captures| "-".repeat(m[0].len()));
    if let Some(found) = parse_numbering(&masked).filter(|n| n.season.is_some()) {
        return Some(found);
    }
    // Resolutions and other release tags would otherwise be mistaken for episodes.
    let end = RELEASE_TAG.find(stem).filter(|m| m.start() > 0).map_or(stem.len(), |m| m.start());
    let end = stem[..end].rfind(['[', '(']).filter(|i| *i > 0 && !stem[*i..end].contains([']', ')'])).unwrap_or(end);
    // "24 - 05" is an episode of "24".
    let mut start = show
        .filter(|show| stem[..end].get(..show.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(show)))
        .map(str::len)
        .filter(|at| stem[*at..end].starts_with([' ', '.', '_', '-']))
        .filter(|at| stem[*at..end].contains(|c: char| c.is_ascii_digit()))
        .unwrap_or(0);
    loop {
        let found = parse_numbering(&masked[start..end])?;
        // So would years, which can be followed by the real number.
        if !(1900..=max_year()).contains(&found.episode) {
            return Some(Numbering { at: start + found.at, end: start + found.end, ..found });
        }
        start += found.end;
    }
}

fn parse_numbering(name: &str) -> Option<Numbering> {
    // "Show_102" is taken literally rather than as season 1, episode 2.
    let found = tv::parse_path(name, true, name.contains('_'))?;
    let at = name.find(found.series_name)? + found.series_name.len();
    let (season, episode, mut numbers) = if let Some(date) = found.date {
        let [year, month, day] = [i64::from(date.year()), i64::from(date.month()), i64::from(date.day())];
        (Some(year), month * 100 + day, vec![year, month, day])
    } else {
        let (season, episode) = (found.season.map(i64::from), i64::from(found.episode?));
        (season, episode, season.into_iter().chain([episode]).collect())
    };
    numbers.extend(found.ending_episode.map(i64::from).filter(|last| *last > episode));
    // The numbering ends where the last of its numbers does.
    let end = numbers.into_iter().try_fold(at, |from, number| end_of_number(name, from, number))?;
    Some(Numbering { season, episode, at, end })
}

/// End of the next occurrence of `number` in `s`.
fn end_of_number(s: &str, mut from: usize, number: i64) -> Option<usize> {
    loop {
        let start = from + s[from..].find(|c: char| c.is_ascii_digit())?;
        let end = s[start..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |len| start + len);
        if s[start..end].parse() == Ok(number) {
            return Some(end);
        }
        from = end;
    }
}

fn episode_title(rest: &str, show: &str) -> Option<String> {
    let rest = BRACKETED.replace_all(rest, " ");
    let end = RELEASE_TAG.find(&rest).map_or(rest.len(), |m| m.start());
    let title = tidy(rest[..end].trim_end_matches(['(', '[', ' ']));
    let title = title.trim_start_matches(|c: char| c == '.' || c == ':' || c.is_whitespace()).to_owned();
    (title.chars().any(char::is_alphanumeric) && match_key(&title) != match_key(show)).then_some(title)
}

// --- Music --------------------------------------------------------------------------

re!(TRACK_PREFIX, r"^(?:(\d{1,2})[-.])?(\d{1,3})(?:\s*[-._]\s*|\s+)(\S.*)$");

#[derive(Debug, Default, PartialEq)]
pub struct TrackName {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub disc: Option<i64>,
    pub track: Option<i64>,
}

/// Fallback metadata for untagged files in an `Artist/Album/01 - Title.ext` layout.
pub fn parse_track(rel: &str) -> TrackName {
    let (dir, name) = split_dir(rel);
    let (stem, _) = split_ext(name);
    let stem = if stem.contains(' ') { stem.to_owned() } else { stem.replace('_', " ") };
    let (disc, track, rest) = match TRACK_PREFIX.captures(&stem) {
        Some(m) => (m.get(1).and_then(|d| d.as_str().parse().ok()), m[2].parse().ok(), m[3].to_owned()),
        None => (None, None, stem.clone()),
    };
    let dir = album_dir(dir);
    let (parent, album) = split_dir(dir);
    let (mut title, mut artist) = (rest.trim().to_owned(), None);
    if let Some((a, t)) = rest.split_once(" - ") {
        (artist, title) = (Some(a.trim().to_owned()), t.trim().to_owned());
    }
    if !parent.is_empty() {
        artist = Some(split_dir(parent).1.to_owned());
    }
    let album = (!album.is_empty()).then(|| album.to_owned());
    TrackName { title, artist, album, disc: disc.or_else(|| disc_of_dir(split_dir(rel).0)), track }
}

fn disc_of_dir(dir: &str) -> Option<i64> {
    let name = split_dir(dir).1;
    DISC_DIR.is_match(name).then(|| name.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())?
}

/// Folder that represents the whole album: multi-disc subfolders are folded into it.
pub fn album_dir(dir: &str) -> &str {
    let (parent, name) = split_dir(dir);
    if !parent.is_empty() && DISC_DIR.is_match(name) { parent } else { dir }
}

// --- Subtitles ----------------------------------------------------------------------

re!(LOCALE, r"(?i)^[a-z]{2,3}-(?:[a-z]{2}|[a-z]{4}|\d{3})$");

#[derive(Debug, Default, PartialEq)]
pub struct SubtitleName {
    pub language: Option<String>,
    pub title: Option<String>,
}

/// Interprets what is left of a sidecar name once the video's stem is removed, such as
/// `.en.forced` or `2_English`.
pub fn parse_subtitle(suffix: &str) -> SubtitleName {
    let mut tokens = Vec::new();
    for token in suffix.split(['.', '_', ' ', '(', ')', '[', ']']).map(|t| t.trim_matches('-')) {
        let lower = token.to_ascii_lowercase();
        // "pt-BR" is one tag, "en-forced" are two.
        if LOCALE.is_match(token) && !lower.ends_with("-cc") && !lower.ends_with("-hi") {
            tokens.push(token);
        } else {
            tokens.extend(token.split('-').filter(|t| !t.is_empty()));
        }
    }
    // Names such as "English" become codes; "hi" stays ambiguous for the parser to decide.
    let code = |token: &&str| if token.eq_ignore_ascii_case("hi") { None } else { language_code(token) };
    let dotted: String = tokens.iter().map(|t| format!(".{}", code(t).unwrap_or(t))).collect();
    let Some(track) = ExternalPathParser::Subtitle.parse_file("_.srt", &dotted) else { return SubtitleName::default() };

    let language = track.language.map(|tag| {
        let base = tag.split('-').next().unwrap_or(&tag);
        language_code(base).unwrap_or(base).to_owned()
    });
    // Only a suffix right behind the video's name describes the track; a file in a
    // subtitle folder may have any name.
    let words = track
        .title
        .map(|t| t.replace('.', " "))
        .filter(|t| suffix.starts_with('.') && t.chars().all(|c| c.is_alphabetic() || c == ' '));
    let notes = [track.is_forced.then_some("Forced"), track.is_hearing_impaired.then_some("SDH")];
    let title: Vec<&str> = words.as_deref().into_iter().chain(notes.into_iter().flatten()).collect();
    SubtitleName { language, title: (!title.is_empty()).then(|| title.join(", ")) }
}

/// ISO 639-1 code, the 639-2 codes and the English name of common subtitle languages.
const LANGUAGES: &[(&str, &[&str])] = &[
    ("ar", &["ara", "arabic"]),
    ("bg", &["bul", "bulgarian"]),
    ("bn", &["ben", "bengali"]),
    ("bs", &["bos", "bosnian"]),
    ("ca", &["cat", "catalan"]),
    ("cs", &["ces", "cze", "czech"]),
    ("da", &["dan", "danish"]),
    ("de", &["deu", "ger", "german", "deutsch"]),
    ("el", &["ell", "gre", "greek"]),
    ("en", &["eng", "english"]),
    ("es", &["spa", "spanish", "espanol", "español", "castellano"]),
    ("et", &["est", "estonian"]),
    ("eu", &["eus", "baq", "basque"]),
    ("fa", &["fas", "per", "persian", "farsi"]),
    ("fi", &["fin", "finnish"]),
    ("fr", &["fra", "fre", "french", "français"]),
    ("gl", &["glg", "galician"]),
    ("he", &["heb", "hebrew"]),
    ("hi", &["hin", "hindi"]),
    ("hr", &["hrv", "croatian"]),
    ("hu", &["hun", "hungarian"]),
    ("id", &["ind", "indonesian"]),
    ("is", &["isl", "ice", "icelandic"]),
    ("it", &["ita", "italian", "italiano"]),
    ("ja", &["jpn", "jp", "japanese"]),
    ("ko", &["kor", "korean"]),
    ("lt", &["lit", "lithuanian"]),
    ("lv", &["lav", "latvian"]),
    ("mk", &["mkd", "mac", "macedonian"]),
    ("ms", &["msa", "may", "malay"]),
    ("nl", &["nld", "dut", "dutch"]),
    ("no", &["nor", "nob", "nb", "norwegian"]),
    ("pl", &["pol", "polish"]),
    ("pt", &["por", "pb", "br", "portuguese", "brazilian"]),
    ("ro", &["ron", "rum", "romanian"]),
    ("ru", &["rus", "russian"]),
    ("sk", &["slk", "slo", "slovak"]),
    ("sl", &["slv", "slovenian"]),
    ("sq", &["sqi", "alb", "albanian"]),
    ("sr", &["srp", "serbian"]),
    ("sv", &["swe", "swedish"]),
    ("ta", &["tam", "tamil"]),
    ("te", &["tel", "telugu"]),
    ("th", &["tha", "thai"]),
    ("tl", &["tgl", "tagalog"]),
    ("tr", &["tur", "turkish"]),
    ("uk", &["ukr", "ukrainian"]),
    ("ur", &["urd", "urdu"]),
    ("vi", &["vie", "vietnamese"]),
    ("zh", &["zho", "chi", "chinese", "chs", "cht"]),
];

/// Normalises a language tag or name to ISO 639-1.
pub fn language_code(token: &str) -> Option<&'static str> {
    let token = token.to_lowercase();
    LANGUAGES.iter().find(|(code, names)| *code == token || names.contains(&token.as_str())).map(|(code, _)| *code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(raw: &str) -> (String, Option<i64>) {
        parse_title(raw)
    }

    #[test]
    fn required_extensions_are_recognised() {
        for ext in ["mp4", "mkv", "avi", "ogm", "m4v", "mov", "webm", "ts", "wmv", "flv", "mpg", "mpeg"] {
            assert!(has_ext(&format!("a.{}", ext.to_uppercase()), VIDEO_EXTENSIONS), "{ext}");
        }
        for ext in ["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "aiff", "alac", "wv", "ape", "wma"] {
            assert!(has_ext(&format!("a.{ext}"), AUDIO_EXTENSIONS), "{ext}");
        }
        assert!(!has_ext(".mkv", VIDEO_EXTENSIONS));
        assert!(VIDEO_EXTENSIONS.iter().all(|ext| video::is_video(&format!("a.{ext}"))));
        assert!(AUDIO_EXTENSIONS.iter().all(|ext| sable_naming::music::is_audio(&format!("a.{ext}"))));
    }

    #[test]
    fn cleans_titles() {
        for (raw, want, year) in [
            ("Ranma ½ - Nihao My Concubine (1992)", "Ranma ½ - Nihao My Concubine", Some(1992)),
            ("The.Matrix.1999.1080p.BluRay.x264-GRP", "The Matrix", Some(1999)),
            ("Blade Runner 2049", "Blade Runner 2049", None),
            ("Blade.Runner.2049.2017.2160p.UHD", "Blade Runner 2049", Some(2017)),
            ("2001 A Space Odyssey (1968)", "2001 A Space Odyssey", Some(1968)),
            ("1917 (2019) [1080p]", "1917", Some(2019)),
            ("1917", "1917", None),
            ("2012.2009.720p", "2012", Some(2009)),
            ("Mr. Nobody (2009) {tmdb-31011}", "Mr. Nobody", Some(2009)),
            ("[Group] Akira [BD 1080p]", "Akira", None),
            ("Amélie_(2001)", "Amélie", Some(2001)),
            ("千と千尋の神隠し (2001)", "千と千尋の神隠し", Some(2001)),
            ("Wonder Woman 1984 (2020)", "Wonder Woman 1984", Some(2020)),
            ("WALL-E.2008.DVDRip.XviD", "WALL-E", Some(2008)),
            ("Alien.Remastered.1280x720", "Alien", None),
        ] {
            assert_eq!(title(raw), (want.to_owned(), year), "{raw}");
        }
    }

    #[test]
    fn movie_names_prefer_dedicated_folders() {
        let movie = |rel: &str, only| {
            let m = parse_movie(rel, only);
            (m.title, m.year, m.from_folder)
        };
        assert_eq!(movie("Alien (1979)/alien.1979.1080p.mkv", true), ("Alien".into(), Some(1979), true));
        assert_eq!(movie("Alien (1979)/movie.mkv", true), ("Alien".into(), Some(1979), true));
        assert_eq!(movie("Best Of (1992)/Heat (1995).mkv", true), ("Heat".into(), Some(1995), false));
        assert_eq!(
            movie("Ranma ½ Movies/Ranma ½ - Nihao My Concubine (1992).ogm", false),
            ("Ranma ½ - Nihao My Concubine".into(), Some(1992), false)
        );
        assert_eq!(movie("Heat (1995)/Heat (1995) - cd2.avi", false), ("Heat (Part 2)".into(), Some(1995), true));
    }

    #[test]
    fn skips_extras() {
        assert!(is_extra("Heat (1995)/Extras/Making of.mkv"));
        assert!(is_extra("Heat (1995)/Heat-trailer.mp4"));
        assert!(is_extra("Heat (1995)/sample.mkv"));
        assert!(!is_extra("Extras/Season 01/Extras S01E01.mkv"));
        assert!(is_extra("Heat (1995)/Heat_sample.avi"));
        assert!(is_extra("Heat trailer.mkv"));
        for film in ["The Big Short (2015).mkv", "The Big Short.mkv", "Short.mkv", "The.Other.mkv", "Interview.avi"] {
            assert!(!is_extra(film), "{film}");
        }
    }

    #[test]
    fn parses_episodes() {
        let parse = |rel: &str| {
            let e = parse_episode(rel, |_| false);
            (e.show_title, e.show_year, e.season, e.episode, e.title)
        };
        let s = |s: &str| Some(s.to_owned());
        for (rel, show, year, season, episode, title) in [
            (
                "Ranma ½ (1989)/Season 00/Ranma ½ - S00E01 - The Battle for Miss Beachside.mkv",
                "Ranma ½",
                Some(1989),
                0,
                Some(1),
                s("The Battle for Miss Beachside"),
            ),
            (
                "Ranma ½ (1989)/Season 00/Ranma ½ - 03 - Akane vs. Ranma.avi",
                "Ranma ½",
                Some(1989),
                0,
                Some(3),
                s("Akane vs. Ranma"),
            ),
            ("Ranma ½ (1989)/Specials/01.mkv", "Ranma ½", Some(1989), 0, Some(1), None),
            (
                "The Wire/Season 1/The.Wire.S01E02.The.Detail.720p.HDTV.x264.mkv",
                "The Wire",
                None,
                1,
                Some(2),
                s("The Detail"),
            ),
            ("Firefly/firefly.1x05.safe.avi", "Firefly", None, 1, Some(5), s("safe")),
            ("Friends/Season 2/02x03 - Heckles.mkv", "Friends", None, 2, Some(3), s("Heckles")),
            ("Show.S03.1080p.WEB-DL/Show.S03E04E05.mkv", "Show", None, 3, Some(4), None),
            ("Breaking.Bad.S05E14.Ozymandias.mkv", "Breaking Bad", None, 5, Some(14), s("Ozymandias")),
            ("Cowboy Bebop/[Grp] Cowboy Bebop - 05 [1080p][ABCD1234].mkv", "Cowboy Bebop", None, 1, Some(5), None),
            (
                "One Piece (1999)/One Piece - 1015 - Straw Hat Luffy.mkv",
                "One Piece",
                Some(1999),
                1,
                Some(1015),
                s("Straw Hat Luffy"),
            ),
            (
                "Planet Earth/Season 1/01. From Pole to Pole.mkv",
                "Planet Earth",
                None,
                1,
                Some(1),
                s("From Pole to Pole"),
            ),
            ("Daily Show/Daily Show 2024-03-05 Guest.mkv", "Daily Show", None, 2024, Some(305), s("Guest")),
            ("24/Season 01/24 - S01E03.mkv", "24", None, 1, Some(3), None),
            ("Monk/Season 2/Disc 1/Monk Episode 4.mkv", "Monk", None, 2, Some(4), None),
            ("Doku/Ein Film.mkv", "Doku", None, 1, None, s("Ein Film")),
            ("Doku/Ein Film 2012.mkv", "Doku", None, 1, None, s("Ein Film 2012")),
            ("Doku/Doku 2012 - 05 - Meer.mkv", "Doku", None, 1, Some(5), s("Meer")),
            ("24/24 - 05 - Noon.mkv", "24", None, 1, Some(5), s("Noon")),
            ("24/24 S02E05v2 1080p.mkv", "24", None, 2, Some(5), None),
            ("Bebop/Bebop - 05v2 x264.mkv", "Bebop", None, 1, Some(5), None),
            ("Bebop/Bebop [05] [1080p].mkv", "Bebop", None, 1, Some(5), None),
            ("One Piece/One_Piece_102.mkv", "One Piece", None, 1, Some(102), None),
            ("Show/Show 1080p S01E02 Pilot.mkv", "Show", None, 1, Some(2), s("Pilot")),
            ("Dark/Dark Season 2 Episode 3.mkv", "Dark", None, 2, Some(3), None),
            ("Ranma ½/Ranma ½ - S01E01-E03 - Arrival.ogm", "Ranma ½", None, 1, Some(1), s("Arrival")),
            ("Tatort/2. Staffel/05 - Mord.avi", "Tatort", None, 2, Some(5), s("Mord")),
            ("Lupin/Saison 3/Lupin - 04.mkv", "Lupin", None, 3, Some(4), None),
        ] {
            assert_eq!(parse(rel), (show.to_owned(), year, season, episode, title), "{rel}");
        }
    }

    #[test]
    fn finds_the_show_folder() {
        let dir = |rel: &str, nfo: &str| parse_episode(rel, |d| d == nfo).show_dir;
        assert_eq!(dir("Anime/Ranma ½ (1989)/Season 1/01.mkv", "-").as_deref(), Some("Anime/Ranma ½ (1989)"));
        assert_eq!(dir("Anime/Bebop/01.mkv", "Anime/Bebop").as_deref(), Some("Anime/Bebop"));
        assert_eq!(dir("Bebop/Arc/01.mkv", "-").as_deref(), Some("Bebop"));
        assert_eq!(dir("Bebop S01E01.mkv", "-"), None);
    }

    #[test]
    fn parses_untagged_tracks() {
        assert_eq!(
            parse_track("Daft Punk/Discovery/CD1/03 - Digital Love.flac"),
            TrackName {
                title: "Digital Love".into(),
                artist: Some("Daft Punk".into()),
                album: Some("Discovery".into()),
                disc: Some(1),
                track: Some(3)
            }
        );
        let loose = parse_track("Björk - Jóga.mp3");
        assert_eq!((loose.artist.as_deref(), loose.title.as_str(), loose.album), (Some("Björk"), "Jóga", None));
        assert_eq!(parse_track("Mixes/1-07 Intro.mp3").disc, Some(1));
        assert_eq!(parse_track("99 Luftballons.mp3").title, "Luftballons");
    }

    #[test]
    fn parses_subtitle_suffixes() {
        let parse = |s: &str| {
            let n = parse_subtitle(s);
            (n.language.unwrap_or_default(), n.title.unwrap_or_default())
        };
        assert_eq!(parse(".en"), ("en".into(), "".into()));
        assert_eq!(parse(".eng.forced"), ("en".into(), "Forced".into()));
        assert_eq!(parse("2_English"), ("en".into(), "".into()));
        assert_eq!(parse(".pt-BR.sdh"), ("pt".into(), "SDH".into()));
        assert_eq!(parse(".hi"), ("hi".into(), "".into()));
        assert_eq!(parse(".en.hi"), ("en".into(), "SDH".into()));
        assert_eq!(parse(""), ("".into(), "".into()));
        assert_eq!(parse("-en-forced"), ("en".into(), "Forced".into()));
        assert_eq!(parse(".commentary.en"), ("en".into(), "commentary".into()));
        assert_eq!(parse(".zh-Hans"), ("zh".into(), "".into()));
        assert_eq!(parse(".br"), ("pt".into(), "".into()));
        assert_eq!(parse("This.Is.It.2009.1080p.German"), ("de".into(), "".into()));
    }

    #[test]
    fn keys_and_sorting() {
        assert_eq!(match_key("AC/DC"), match_key("ac dc"));
        assert_ne!(match_key("!!!"), match_key("???"));
        assert_eq!(sort_title("The Matrix"), "Matrix");
        assert_eq!(sort_title("A"), "A");
        assert_eq!(sort_title("½ Prince"), "½ Prince");
        assert_eq!(sort_title("Élite"), "Elite");
    }

    #[test]
    fn reads_ids_from_names() {
        assert_eq!(parse_movie("Heat (1995) {tmdb-949}/Heat.mkv", true).tmdb_id, Some(949));
        assert_eq!(parse_movie("Heat (1995) [tmdbid=1].mkv", true).tmdb_id, Some(1));
        assert_eq!(parse_movie("Heat (1995) {imdb-tt0113277}.mkv", true).tmdb_id, None);
        let episode = parse_episode("Ranma ½ (1989) [tmdbid-1]/Season 1/01.mkv", |_| false);
        assert_eq!((episode.show_title.as_str(), episode.show_year, episode.tmdb_id), ("Ranma ½", Some(1989), Some(1)));
    }
}
