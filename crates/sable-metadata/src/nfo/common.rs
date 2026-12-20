//! Extraction of the fields every NFO kind shares, plus the small value parsers.

use crate::ids::{ProviderIds, ProviderKind};
use crate::model::{
    ImageKind, LocalImage, NfoCommon, NfoRating, Person, PersonKind, RemoteImage, StreamInfo,
    UserData, Video3DFormat,
};
use crate::xml::Node;
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};

/// Which kind of document is being read; it only changes a few tag choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ctx {
    Movie,
    Series,
    Season,
    Episode,
    Album,
    Artist,
}

// ---------------------------------------------------------------- value parsers

/// A finite number; accepts a decimal comma (`7,5`).
pub(super) fn parse_f32(s: &str) -> Option<f32> {
    let s = s.trim();
    let normalized = if s.contains('.') {
        s.to_owned()
    } else {
        s.replace(',', ".")
    };
    normalized.parse::<f32>().ok().filter(|v| v.is_finite())
}

pub(super) fn parse_u32(s: &str) -> Option<u32> {
    s.trim().parse().ok()
}

pub(super) fn parse_date(s: &str) -> Option<NaiveDate> {
    let head = s.trim().split(['T', ' ']).next()?;
    let mut parts = head.split(['-', '/', '.']);
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

pub(super) fn parse_datetime(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    let date = parse_date(s)?;
    let time = s
        .split_once(['T', ' '])
        .map(|(_, t)| t.trim().trim_end_matches('Z'))
        .and_then(|t| {
            let mut parts = t.split(':');
            let h = parts.next()?.parse().ok()?;
            let m = parts.next()?.parse().ok()?;
            let sec = parts
                .next()
                .map_or(Some(0), |p| p.split('.').next()?.parse().ok())?;
            NaiveTime::from_hms_opt(h, m, sec)
        })
        .unwrap_or(NaiveTime::MIN);
    Some(date.and_time(time))
}

/// Split Kodi's legacy `A / B` lists. A slash without surrounding spaces is part of the
/// name (`Rock/Pop`). Stray commas around a name are trimmed (`Zack Snyder,`).
pub(super) fn split_list(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(" / ")
        .map(|part| part.trim().trim_matches(',').trim())
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
}

pub(super) fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

fn collect_list(root: &Node, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for text in root.texts(name) {
        for item in split_list(text) {
            push_unique(&mut out, item);
        }
    }
    out
}

fn is_remote_url(value: &str) -> bool {
    let lower = value.get(..8).unwrap_or(value).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Unix absolute, Windows drive (`C:\`, `C:/`) or UNC path.
fn is_absolute_path_text(value: &str) -> bool {
    let bytes = value.as_bytes();
    value.starts_with('/')
        || value.starts_with("\\\\")
        || (bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
}

fn youtube_trailer(value: &str) -> Option<String> {
    if is_remote_url(value) {
        return Some(value.to_owned());
    }
    if !value.starts_with("plugin://plugin.video.youtube") {
        return None;
    }
    let after = ["videoid=", "video_id="]
        .iter()
        .find_map(|key| value.find(key).map(|at| &value[at + key.len()..]))?;
    let id: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    (!id.is_empty()).then(|| format!("https://www.youtube.com/watch?v={id}"))
}

// ---------------------------------------------------------------- images

fn image_kind(aspect: &str) -> Option<ImageKind> {
    Some(match aspect.trim().to_ascii_lowercase().as_str() {
        "" | "poster" | "cover" | "folder" => ImageKind::Primary,
        "banner" => ImageKind::Banner,
        "landscape" | "thumb" => ImageKind::Thumb,
        "clearlogo" | "logo" => ImageKind::Logo,
        "clearart" => ImageKind::Art,
        "discart" | "disc" => ImageKind::Disc,
        "fanart" | "backdrop" => ImageKind::Backdrop,
        _ => return None,
    })
}

fn add_image(common: &mut NfoCommon, kind: ImageKind, value: &str, preview: Option<&str>) {
    if is_remote_url(value) {
        if !common.remote_images.iter().any(|i| i.kind == kind) {
            common.remote_images.push(RemoteImage {
                kind,
                url: value.to_owned(),
                preview: preview.filter(|p| is_remote_url(p)).map(str::to_owned),
            });
        }
    } else if is_absolute_path_text(value) && !common.local_images.iter().any(|i| i.path == value) {
        common.local_images.push(LocalImage {
            kind,
            path: value.to_owned(),
        });
    }
}

fn read_images(root: &Node, common: &mut NfoCommon) {
    for child in &root.children {
        match child.name.as_str() {
            "thumb" => {
                // Aspects like `set.poster` or `season01-banner` belong to other items.
                if let (Some(kind), Some(value)) =
                    (image_kind(child.attr("aspect").unwrap_or("")), child.text())
                {
                    add_image(common, kind, value, child.attr("preview"));
                }
            }
            "fanart" => {
                for thumb in child.children_named("thumb") {
                    if let Some(value) = thumb.text() {
                        add_image(common, ImageKind::Backdrop, value, thumb.attr("preview"));
                    }
                }
            }
            "art" => {
                for art in &child.children {
                    if let (Some(kind), Some(value)) = (image_kind(&art.name), art.text()) {
                        add_image(common, kind, value, None);
                    }
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- people

fn read_actor(node: &Node) -> Option<Person> {
    Some(Person {
        name: node.child_text("name")?.to_owned(),
        kind: PersonKind::from_label(node.child_text("type").unwrap_or("")),
        role: node.child_text("role").map(str::to_owned),
        sort_order: node
            .first_text(&["order", "sortorder"])
            .and_then(|s| s.parse().ok()),
        image: node.child_text("thumb").map(str::to_owned),
    })
}

fn push_person(people: &mut Vec<Person>, person: Person) {
    if !people.contains(&person) {
        people.push(person);
    }
}

fn read_people(root: &Node, common: &mut NfoCommon) {
    let credit = |name: &str, kind: PersonKind, people: &mut Vec<Person>| {
        for text in root.texts(name) {
            for person in split_list(text) {
                push_person(
                    people,
                    Person {
                        name: person,
                        kind: kind.clone(),
                        role: None,
                        sort_order: None,
                        image: None,
                    },
                );
            }
        }
    };
    credit("director", PersonKind::Director, &mut common.people);
    credit("credits", PersonKind::Writer, &mut common.people);
    credit("writer", PersonKind::Writer, &mut common.people);
    for actor in root.children_named("actor").filter_map(read_actor) {
        push_person(&mut common.people, actor);
    }
}

// ---------------------------------------------------------------- ratings

fn read_ratings(root: &Node, common: &mut NfoCommon) {
    if let Some(block) = root.child("ratings") {
        for node in block.children_named("rating") {
            let Some(value) = node.child_text("value").and_then(parse_f32) else {
                continue;
            };
            common.ratings.push(NfoRating {
                source: node.attr("name").unwrap_or_default().to_owned(),
                value,
                max: node.attr("max").and_then(parse_f32).unwrap_or(10.0),
                votes: node
                    .child_text("votes")
                    .and_then(|v| v.replace(',', "").parse().ok()),
                is_default: node
                    .attr("default")
                    .is_some_and(|d| d.eq_ignore_ascii_case("true")),
            });
        }
    }

    let in_range = |v: f32, max: f32| (0.0..=max).contains(&v).then_some(v);
    common.community_rating = root
        .child_text("communityrating")
        .and_then(parse_f32)
        .and_then(|v| in_range(v, 10.0))
        .or_else(|| {
            // The default (else first) entry of <ratings>, rescaled to 0..=10.
            let pick = common
                .ratings
                .iter()
                .find(|r| r.is_default)
                .or_else(|| common.ratings.first())?;
            (pick.max > 0.0)
                .then(|| pick.value * 10.0 / pick.max)
                .and_then(|v| in_range(v, 10.0))
        })
        .or_else(|| {
            // Legacy plain <rating>7.5</rating>.
            root.children_named("rating")
                .find(|r| r.children.is_empty())
                .and_then(Node::text)
                .and_then(parse_f32)
                .and_then(|v| in_range(v, 10.0))
        });
    common.critic_rating = root
        .child_text("criticrating")
        .and_then(parse_f32)
        .and_then(|v| in_range(v, 100.0));
}

// ---------------------------------------------------------------- ids

fn read_provider_ids(root: &Node, ctx: Ctx) -> ProviderIds {
    let mut ids = ProviderIds::new();
    for node in root.children_named("uniqueid") {
        let Some(value) = node.text() else { continue };
        match node.attr("type").and_then(ProviderKind::from_alias) {
            Some(kind) => {
                ids.set_if_absent(kind, value);
            }
            None if node.attr("type").is_none() => {
                ids.set_if_absent(ProviderKind::Imdb, value);
            }
            None => {}
        }
    }
    // Kodi's `<id IMDB="tt1" TMDB="2" TVDB="3">`.
    if let Some(id) = root.child("id") {
        for (key, value) in &id.attrs {
            if let Some(kind) = ProviderKind::from_alias(key) {
                ids.set_if_absent(kind, value);
            }
        }
    }
    // Per-provider tags: `<imdbid>`, `<tmdbId>`, `<musicBrainzArtistID>`, ...
    for child in &root.children {
        if let (Some(kind), Some(value)) = (ProviderKind::from_alias(&child.name), child.text()) {
            ids.set_if_absent(kind, value);
        }
    }
    // The bare `<id>`: an IMDb id, or (Kodi convention) the TVDB id of a series.
    if let Some(value) = root.child_text("id") {
        if value.to_ascii_lowercase().starts_with("tt") {
            ids.set_if_absent(ProviderKind::Imdb, value);
        } else if ctx == Ctx::Series {
            ids.set_if_absent(ProviderKind::Tvdb, value);
        }
    }
    ids
}

// ---------------------------------------------------------------- stream details

fn read_stream(root: &Node) -> StreamInfo {
    let mut stream = StreamInfo::default();
    let details = root
        .child("fileinfo")
        .and_then(|f| f.child("streamdetails"));
    if let Some(details) = details {
        if let Some(video) = details.child("video") {
            stream.aspect_ratio = video.child_text("aspect").map(str::to_owned);
            stream.width = video.child_text("width").and_then(parse_u32);
            stream.height = video.child_text("height").and_then(parse_u32);
            stream.duration_seconds = video
                .child_text("durationinseconds")
                .and_then(|s| s.trim().parse().ok());
            stream.video_3d =
                video
                    .child_text("format3d")
                    .and_then(|f| match f.to_ascii_uppercase().as_str() {
                        "HSBS" => Some(Video3DFormat::HalfSideBySide),
                        "FSBS" => Some(Video3DFormat::FullSideBySide),
                        "HTAB" => Some(Video3DFormat::HalfTopAndBottom),
                        "FTAB" => Some(Video3DFormat::FullTopAndBottom),
                        "MVC" => Some(Video3DFormat::Mvc),
                        _ => None,
                    });
        }
        stream.has_subtitles = details.child("subtitle").is_some();
    }
    if let Some(aspect) = root.child_text("aspectratio") {
        stream.aspect_ratio = Some(aspect.to_owned());
    }
    stream
}

// ---------------------------------------------------------------- entry point

/// Read everything that is not specific to one document kind.
pub(super) fn read_common(root: &Node, ctx: Ctx) -> NfoCommon {
    let text = |names: &[&str]| root.first_text(names).map(str::to_owned);
    let mut common = NfoCommon {
        title: text(&["title", "name"]),
        original_title: text(&["originaltitle"]),
        sort_title: text(&["sorttitle", "sortname"]),
        tagline: text(&["tagline"]),
        overview: text(&["plot", "review", "biography"]),
        outline: text(&["outline"]),
        official_rating: text(&["mpaa"]),
        custom_rating: text(&["customrating"]),
        genres: collect_list(root, "genre"),
        tags: collect_list(root, "tag"),
        studios: collect_list(root, "studio"),
        countries: collect_list(root, "country"),
        provider_ids: read_provider_ids(root, ctx),
        locked: root
            .child_text("lockdata")
            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        language: text(&["language"]),
        country_code: text(&["countrycode"]),
        stream: read_stream(root),
        date_added: root.child_text("dateadded").and_then(parse_datetime),
        end_date: root.child_text("enddate").and_then(parse_date),
        remote_trailers: root.texts("trailer").filter_map(youtube_trailer).collect(),
        ..NfoCommon::default()
    };

    let date_tags: &[&str] = if ctx == Ctx::Episode {
        &["aired", "premiered", "releasedate", "release"]
    } else {
        &["premiered", "releasedate", "aired", "release"]
    };
    common.premiere_date = date_tags
        .iter()
        .find_map(|t| root.child_text(t).and_then(parse_date));
    common.production_year = root
        .child_text("year")
        .and_then(|y| y.parse().ok())
        .or_else(|| common.premiere_date.map(|d| d.year()));

    common.runtime_seconds = common.stream.duration_seconds.or_else(|| {
        root.child_text("runtime")
            .and_then(|m| m.parse::<u64>().ok())
            .map(|m| m * 60)
    });

    let (play_count, played, last_played) = (
        root.child_text("playcount").and_then(|p| p.parse().ok()),
        root.first_text(&["watched", "played"])
            .map(|w| w.eq_ignore_ascii_case("true")),
        root.child_text("lastplayed").and_then(parse_datetime),
    );
    if play_count.is_some() || played.is_some() || last_played.is_some() {
        common.user_data = Some(UserData {
            play_count,
            played,
            last_played,
        });
    }

    read_ratings(root, &mut common);
    read_people(root, &mut common);
    read_images(root, &mut common);
    common
}
