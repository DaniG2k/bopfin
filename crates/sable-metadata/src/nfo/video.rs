//! Movie, series, season and episode documents.

use super::common::{Ctx, parse_u32, push_unique, read_common};
use crate::ids::ProviderKind;
use crate::model::{EpisodeNfo, MovieNfo, NamedSeason, SeasonNfo, SeriesNfo, SeriesStatus};
use crate::xml::Node;
use chrono::Weekday;

pub(super) fn movie(root: &Node) -> MovieNfo {
    let mut common = read_common(root, Ctx::Movie);
    let mut collection_name = None;
    if let Some(set) = root.child("set") {
        collection_name = set
            .child_text("name")
            .or_else(|| set.text())
            .map(str::to_owned);
        if let Some(id) = set.attr("tmdbcolid") {
            common
                .provider_ids
                .set_if_absent(ProviderKind::TmdbCollection, id);
        }
    }
    MovieNfo {
        common,
        collection_name,
        artists: root.texts("artist").map(str::to_owned).collect(),
        album: root.child_text("album").map(str::to_owned),
    }
}

fn weekday(name: &str) -> Option<Weekday> {
    Some(match name.trim().get(..3)?.to_ascii_lowercase().as_str() {
        "mon" => Weekday::Mon,
        "tue" => Weekday::Tue,
        "wed" => Weekday::Wed,
        "thu" => Weekday::Thu,
        "fri" => Weekday::Fri,
        "sat" => Weekday::Sat,
        "sun" => Weekday::Sun,
        _ => return None,
    })
}

pub(super) fn series(root: &Node) -> SeriesNfo {
    let status = root
        .child_text("status")
        .and_then(|s| match s.to_ascii_lowercase().as_str() {
            "ended" | "canceled" | "cancelled" => Some(SeriesStatus::Ended),
            "continuing" | "returning series" | "in production" | "running" => {
                Some(SeriesStatus::Continuing)
            }
            _ => None,
        });
    let mut air_days = Vec::new();
    for text in root.texts("airs_dayofweek") {
        for day in text.split([',', '/', '&']).filter_map(weekday) {
            if !air_days.contains(&day) {
                air_days.push(day);
            }
        }
    }
    SeriesNfo {
        common: read_common(root, Ctx::Series),
        status,
        air_time: root.child_text("airs_time").map(str::to_owned),
        air_days,
        named_seasons: root
            .children_named("namedseason")
            .filter_map(|n| {
                Some(NamedSeason {
                    number: n.attr("number")?.parse().ok()?,
                    name: n.text()?.to_owned(),
                })
            })
            .collect(),
    }
}

pub(super) fn season(root: &Node) -> SeasonNfo {
    SeasonNfo {
        common: read_common(root, Ctx::Season),
        season_number: root
            .first_text(&["seasonnumber", "season"])
            .and_then(parse_u32),
    }
}

pub(super) fn episode(root: &Node) -> EpisodeNfo {
    let number = |names: &[&str]| root.first_text(names).and_then(parse_u32);
    EpisodeNfo {
        common: read_common(root, Ctx::Episode),
        series_name: root.child_text("showtitle").map(str::to_owned),
        season_number: number(&["season"]),
        episode_number: number(&["episode"]),
        episode_number_end: number(&["episodenumberend"]),
        // Negative placeholders such as `<displayseason>-1` fail to parse and are ignored.
        airs_before_season: number(&["airsbefore_season", "displayseason"]),
        airs_after_season: number(&["airsafter_season"]),
        airs_before_episode: number(&["airsbefore_episode", "displayepisode"]),
    }
}

fn join(parts: impl Iterator<Item = String>) -> Option<String> {
    let joined = parts.collect::<Vec<_>>().join(" / ");
    (!joined.is_empty()).then_some(joined)
}

/// Fold the `<episodedetails>` blocks of a multi-episode file into one episode.
///
/// Blocks are ordered by episode number first (files list them in any order). Titles,
/// original titles and plots are joined with ` / ` from the blocks that have them; the
/// episode range spans the first to the last number; scalar fields come from the first
/// block that provides them; lists are unioned.
pub(super) fn merge_episodes(mut episodes: Vec<EpisodeNfo>) -> EpisodeNfo {
    if episodes.len() == 1 {
        return episodes.remove(0);
    }
    episodes.sort_by_key(|e| e.episode_number.unwrap_or(u32::MAX));

    let title = join(episodes.iter().filter_map(|e| e.title.clone()));
    let original_title = join(episodes.iter().filter_map(|e| e.original_title.clone()));
    let overview = join(episodes.iter().filter_map(|e| e.overview.clone()));
    let last = episodes
        .iter()
        .filter_map(|e| e.episode_number_end.or(e.episode_number))
        .max();

    let mut iter = episodes.into_iter();
    let mut merged = iter.next().unwrap_or_default();
    for ep in iter {
        macro_rules! fill {
            ($($field:ident).+) => {
                if merged.$($field).+.is_none() { merged.$($field).+ = ep.$($field).+; }
            };
        }
        fill!(series_name);
        fill!(season_number);
        fill!(airs_before_season);
        fill!(airs_after_season);
        fill!(airs_before_episode);
        fill!(common.premiere_date);
        fill!(common.production_year);
        fill!(common.official_rating);
        fill!(common.date_added);
        fill!(common.tagline);

        for genre in ep.common.genres {
            push_unique(&mut merged.common.genres, genre);
        }
        for tag in ep.common.tags {
            push_unique(&mut merged.common.tags, tag);
        }
        for studio in ep.common.studios {
            push_unique(&mut merged.common.studios, studio);
        }
        for country in ep.common.countries {
            push_unique(&mut merged.common.countries, country);
        }
        for person in ep.common.people {
            if !merged.common.people.contains(&person) {
                merged.common.people.push(person);
            }
        }
        for image in ep.common.remote_images {
            if !merged
                .common
                .remote_images
                .iter()
                .any(|i| i.kind == image.kind)
            {
                merged.common.remote_images.push(image);
            }
        }
    }
    merged.common.title = title;
    merged.common.original_title = original_title;
    merged.common.overview = overview;
    if let (Some(first), Some(last)) = (merged.episode_number, last)
        && last > first
    {
        merged.episode_number_end = Some(last);
    }
    merged
}
