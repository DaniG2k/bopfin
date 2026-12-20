//! Series, season folders and episode numbering.
use crate::{
    SEPARATORS,
    clean::{drop_group, normalize},
    clean_datetime, extension, leaf, parent, stem, video,
};
use chrono::NaiveDate;
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesStatus {
    Ended,
    Continuing,
    Unreleased,
}

pub fn series_status(status: &str) -> Option<SeriesStatus> {
    match status.trim().to_ascii_lowercase().as_str() {
        "ended" | "cancelled" => Some(SeriesStatus::Ended),
        "continuing" | "returning" | "returning series" => Some(SeriesStatus::Continuing),
        "unreleased" => Some(SeriesStatus::Unreleased),
        _ => None,
    }
}

/// Mixed libraries require an explicit season label to avoid treating collections as seasons.
pub fn parse_season(path: &str, series_path: &str, mixed: bool) -> Option<u16> {
    let raw = leaf(path).trim().trim_matches(['[', ']']);
    if !mixed {
        if raw.eq_ignore_ascii_case("extras") || raw.eq_ignore_ascii_case("specials") {
            return Some(0);
        }
        if raw.len() <= 4 && raw.bytes().all(|b| b.is_ascii_digit()) {
            return raw.parse().ok();
        }
    }
    let folder = normalize(raw);
    let series = normalize(leaf(series_path));
    let mut label = folder.as_str();
    if !series.is_empty()
        && folder
            .get(..series.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(&series))
        && let Some(rest) = folder.get(series.len()..)
        && rest.starts_with([' ', '[', '-'])
    {
        label = rest.trim_start_matches([' ', '[', '-']);
    }
    let re = pattern!(
        r"(?i)^(?:s|season|staffel|stagione|sæson|temporada|series|kausi|säsong|seizoen|seasong|sezon|sezona|sezóna|sezonul|시즌|シーズン|сезон) *([0-9]{1,4})(?:$|[ \]])"
    );
    re.captures(label)
        .or_else(|| pattern!(r"(?i)^([0-9]{1,4}) +staffel$").captures(label))?[1]
        .parse()
        .ok()
}

/// Return the unmodified series prefix of a season or episode path.
pub fn parse_series(path: &str) -> Option<&str> {
    let name = leaf(path);
    let marker =
        pattern!(r"(?i)(?:^|[ ._-])s(?:eason)?[ ._-]*[0-9]{1,4}(?:e[0-9]+|$|[ ._-])").find(name)?;
    let prefix = name[..marker.start()].trim_end_matches(SEPARATORS);
    let series = if prefix.is_empty() {
        leaf(parent(path))
    } else {
        prefix
    };
    (!series.is_empty()).then_some(series)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub name: String,
    pub year: Option<u16>,
}

pub fn resolve_series(path: &str) -> Series {
    let (name, year) = clean_datetime(parse_series(path).unwrap_or_else(|| leaf(path)));
    Series {
        name: normalize(name),
        year,
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Episode<'a> {
    pub path: &'a str,
    pub container: Option<&'a str>,
    pub series_name: &'a str,
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub ending_episode: Option<u16>,
    pub date: Option<NaiveDate>,
    pub format_3d: Option<&'static str>,
    pub is_stub: bool,
    pub stub_type: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub struct EpisodeExpression {
    pub regex: Regex,
    pub optimistic: bool,
}

impl EpisodeExpression {
    pub fn new(expression: &str) -> Result<Self, regex::Error> {
        Ok(Self {
            regex: Regex::new(expression)?,
            optimistic: false,
        })
    }

    /// Apply a custom expression to a normalized basename. A named "episode"
    /// capture may have a "season" and "end". Date patterns use a "date"
    /// capture or a first capture starting with YYYY-MM-DD.
    pub fn parse<'a>(&self, path: &'a str) -> Option<Episode<'a>> {
        let mut info = metadata(path, false);
        let name = if info.container.is_some() {
            stem(path)
        } else {
            leaf(path)
        };
        let normalized = name.replace(['_', '.'], "-");
        let captures = self.regex.captures(&normalized)?;
        info.series_name = name[..captures.get(0)?.start()].trim_end_matches(SEPARATORS);
        if let Some(n) = captures.name("episode") {
            info.episode = Some(n.as_str().parse().ok()?);
            info.season = captures
                .name("season")
                .and_then(|m| m.as_str().parse().ok());
            info.ending_episode = captures.name("end").and_then(|m| m.as_str().parse().ok());
        } else if let Some(date) = captures.name("date").or_else(|| captures.get(1))
            && let Some(day) = date.as_str().get(..10)
            && let Ok(parsed) = NaiveDate::parse_from_str(day, "%Y-%m-%d")
        {
            info.date = Some(parsed);
        } else if self.optimistic {
            info.episode = Some(captures.get(1)?.as_str().parse().ok()?);
        } else {
            return None;
        }
        Some(info)
    }
}

/// A file resolver validates the media type. A stub may have no episode number.
pub fn resolve(path: &str) -> Option<Episode<'_>> {
    if !(video::is_video(path) || video::is_stub(path)) || stem(path).is_empty() {
        return None;
    }
    parse_episode(path).or_else(|| video::is_stub(path).then(|| metadata(path, false)))
}

fn metadata(path: &str, directory: bool) -> Episode<'_> {
    Episode {
        path,
        container: (!directory && (video::is_video(path) || video::is_stub(path)))
            .then(|| extension(path)),
        format_3d: video::format_3d(path),
        is_stub: !directory && video::is_stub(path),
        stub_type: if directory {
            None
        } else {
            video::stub_type(path)
        },
        ..Default::default()
    }
}

pub fn parse_episode(path: &str) -> Option<Episode<'_>> {
    parse_path(path, false, false)
}

/// Parse filenames or directory names, including names without a media extension.
/// Absolute mode keeps e.g. 102 intact instead of decoding season 1, episode 02.
pub fn parse_path(path: &str, directory: bool, absolute: bool) -> Option<Episode<'_>> {
    let mut info = metadata(path, directory);
    let file = if info.container.is_some() {
        stem(path)
    } else {
        leaf(path)
    };
    let name = drop_group(file);

    if let Some(c) =
        pattern!(r"(?:^|[ ._(-])([12][0-9]{3})[ ._-]([0-9]{2})[ ._-]([0-9]{2})(?:$|[^0-9])")
            .captures(name)
        && let Some(date) =
            NaiveDate::from_ymd_opt(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?)
    {
        info.date = Some(date);
        info.series_name = name[..c.get(0)?.start()].trim_end_matches(SEPARATORS);
        return Some(info);
    }

    // Resolve explicit numbering before looking for bare numbers in the title.
    let explicit = pattern!(
        r"(?i)(?:^|[ ._-])(?:(s(?:eason)?)[ ._-]*)?([0-9]{1,4})[ ._-]*(xe?|e(?:pisode)?)[ ._-]*([0-9]{1,4})"
    );
    for c in explicit.captures_iter(name) {
        let season = c[2].parse().ok()?;
        let number = c[4].parse().ok()?;
        let tail = &name[c.get(4)?.end()..];
        if tail.starts_with(|ch: char| ch.is_ascii_digit()) {
            continue;
        }
        // An unprefixed pair must use x notation. Exclude frame dimensions,
        // including cropped resolutions such as 1920x800.
        if c.get(1).is_none() && (!c[3].starts_with(['x', 'X']) || (season >= 320 && number >= 240))
        {
            continue;
        }
        info.series_name = name[..c.get(0)?.start()].trim_end_matches(SEPARATORS);
        info.season = Some(season);
        info.episode = Some(number);
        info.ending_episode = range_end(tail, Some(season), number);
        return Some(info);
    }

    if !absolute && let Some(c) = pattern!(r"^([0-9])-([0-9]{2})(?:$|[ ._-])").captures(name) {
        info.season = c[1].parse().ok();
        info.episode = c[2].parse().ok();
        info.ending_episode = info.episode;
        return Some(info);
    }

    let marked = pattern!(r"(?i)(?:^|[ ._-])e(?:p(?:isode)?)?[ ._-]*([0-9]{1,4})(?:$|[ ._-])");
    let leading = pattern!(r"^([0-9]{1,4})(?:$|[ ._-])");
    let bracket = pattern!(r"\[([0-9]{1,4})\]");
    let dash = pattern!(r"\s+-\s*([0-9]{1,4})(?:$|[ ._\[-])");
    let trailing = pattern!(r"[ ._]([0-9]{1,4})(?:$| *[\[(])");
    let c = [marked, leading, bracket, dash, trailing]
        .iter()
        .find_map(|re| re.captures(name))?;
    let digits = c.get(1)?;
    let prefix = &name[..c.get(0)?.start()];
    info.series_name = prefix.trim_end_matches(SEPARATORS).trim_matches(['[', ']']);
    let mut value = digits.as_str();
    if !absolute
        && value.len() == 3
        && prefix.len() + 1 == digits.start()
        && name[..digits.start()].ends_with('_')
    {
        info.season = value[..1].parse().ok();
        value = &value[1..];
    }
    let number = value.parse().ok()?;
    info.episode = Some(number);
    info.ending_episode = range_end(&name[digits.end()..], info.season, number);
    Some(info)
}

// Only consume continuations immediately following the episode. A spaced hyphen
// followed by a bare number starts the title (e.g. "02x03 - 04 Ep Name").
fn range_end(mut tail: &str, season: Option<u16>, start: u16) -> Option<u16> {
    let next =
        pattern!(r"(?i)^(?:(?:\s*-\s*)?(?:s?([0-9]{1,4}))?[xe]|-)([0-9]{1,4})(?:$|[ex]|[^0-9a-z])");
    let mut end = start;
    while let Some(c) = next.captures(tail) {
        if let Some(s) = c.get(1)
            && s.as_str().parse().ok() != season
        {
            break;
        }
        let number = c[2].parse().ok()?;
        if number <= end {
            break;
        }
        end = number;
        tail = &tail[c.get(2)?.end()..];
    }
    (end != start).then_some(end)
}
