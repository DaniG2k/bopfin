//! Series, season and episode NFO parsing. Ported behaviour of Jellyfin's
//! `SeriesNfoParserTests`, `SeasonNfoProviderTests` and `EpisodeNfoProviderTests`.

mod common;

use chrono::Weekday;
use common::{date, datetime, fixture, fixture_path};
use sable_metadata::model::{ImageKind, PersonKind, SeriesStatus};
use sable_metadata::{
    NfoError, ProviderKind, parse_episode_nfo, parse_episode_nfo_blocks, parse_episode_nfo_file,
    parse_season_nfo, parse_season_nfo_file, parse_series_nfo, parse_series_nfo_file,
};

// ------------------------------------------------------------------ series

fn series() -> sable_metadata::model::SeriesNfo {
    parse_series_nfo(fixture("series_full.nfo")).expect("series parses")
}

#[test]
fn series_valid_basic_fields() {
    let s = series();
    assert_eq!(s.title.as_deref(), Some("American Gods"));
    assert_eq!(s.original_title.as_deref(), Some("American Gods"));
    assert_eq!(s.sort_title.as_deref(), Some("American Gods"));
    assert_eq!(s.tagline, None, "an empty <tagline/> is no tagline");
    assert_eq!(s.runtime_seconds, Some(0));
    assert_eq!(s.official_rating.as_deref(), Some("Australia:MA"));
}

#[test]
fn series_valid_provider_ids_from_uniqueid_and_id_attributes() {
    let s = series();
    assert_eq!(s.provider_ids.get(ProviderKind::Tmdb), Some("46639"));
    assert_eq!(s.provider_ids.get(ProviderKind::Tvdb), Some("253573"));
    assert_eq!(s.provider_ids.get(ProviderKind::Imdb), Some("tt11111"));
}

#[test]
fn series_valid_lists_and_dates() {
    let s = series();
    assert_eq!(s.genres, ["Drama", "Mystery", "Sci-Fi & Fantasy"]);
    assert_eq!(s.studios, ["Starz"]);
    assert_eq!(s.premiere_date, Some(date(2017, 4, 30)));
    assert_eq!(s.date_added, Some(datetime(2017, 10, 7, 14, 25, 47)));
}

#[test]
fn series_air_schedule_and_status() {
    let s = series();
    assert_eq!(s.air_time.as_deref(), Some("9 PM"));
    assert_eq!(s.air_days, [Weekday::Fri]);
    assert_eq!(s.status, Some(SeriesStatus::Ended));
}

#[test]
fn series_named_seasons() {
    let s = series();
    assert_eq!(s.named_seasons.len(), 2);
    assert_eq!(
        (s.named_seasons[1].number, s.named_seasons[1].name.as_str()),
        (2, "Season 2")
    );
}

#[test]
fn series_people_are_all_actors() {
    let s = series();
    assert_eq!(s.people.len(), 6);
    assert!(s.people.iter().all(|p| p.kind == PersonKind::Actor));
    let sweeney = s
        .people
        .iter()
        .find(|p| p.role.as_deref() == Some("Mad Sweeney"))
        .expect("sweeney");
    assert_eq!(sweeney.name, "Pablo Schreiber");
    assert_eq!(sweeney.sort_order, Some(3));
    assert_eq!(
        sweeney.image.as_deref(),
        Some("https://images.example.org/people/sweeney.jpg")
    );
}

#[test]
fn series_tvdb_url_file() {
    let s = parse_series_nfo("https://www.thetvdb.com/?tab=series&id=121361").unwrap();
    assert_eq!(s.provider_ids.get(ProviderKind::Tvdb), Some("121361"));
}

#[test]
fn series_numeric_bare_id_is_the_tvdb_id() {
    let s = parse_series_nfo("<tvshow><id>81189</id></tvshow>").unwrap();
    assert_eq!(s.provider_ids.get(ProviderKind::Tvdb), Some("81189"));
}

#[test]
fn series_status_variants() {
    let status = |text: &str| {
        parse_series_nfo(format!("<tvshow><status>{text}</status></tvshow>"))
            .unwrap()
            .status
    };
    assert_eq!(status("Continuing"), Some(SeriesStatus::Continuing));
    assert_eq!(status("Returning Series"), Some(SeriesStatus::Continuing));
    assert_eq!(status("Canceled"), Some(SeriesStatus::Ended));
    assert_eq!(status("whatever"), None);
}

#[test]
fn series_multiple_air_days() {
    let s = parse_series_nfo(
        "<tvshow><airs_dayofweek>Monday, Wednesday / friday</airs_dayofweek></tvshow>",
    )
    .unwrap();
    assert_eq!(s.air_days, [Weekday::Mon, Weekday::Wed, Weekday::Fri]);
}

#[test]
fn series_empty_path_and_empty_input_are_errors() {
    assert!(matches!(
        parse_series_nfo_file(""),
        Err(NfoError::EmptyPath)
    ));
    assert!(matches!(parse_series_nfo(""), Err(NfoError::EmptyInput)));
}

#[test]
fn series_rejects_other_roots() {
    assert!(matches!(
        parse_series_nfo("<movie><title>x</title></movie>"),
        Err(NfoError::UnexpectedRoot { .. })
    ));
}

#[test]
fn series_from_file() {
    let s = parse_series_nfo_file(fixture_path("series_full.nfo")).unwrap();
    assert_eq!(s.title.as_deref(), Some("American Gods"));
}

// ------------------------------------------------------------------ season

fn season() -> sable_metadata::model::SeasonNfo {
    parse_season_nfo(fixture("season.nfo")).expect("season parses")
}

#[test]
fn season_valid() {
    let s = season();
    assert_eq!(s.title.as_deref(), Some("Season 1"));
    assert_eq!(s.season_number, Some(1));
    assert!(!s.locked);
    assert_eq!(s.production_year, Some(2019));
    assert_eq!(s.premiere_date, Some(date(2019, 11, 8)));
    assert_eq!(s.date_added, Some(datetime(2020, 6, 14, 17, 26, 51)));
    assert_eq!(s.provider_ids.get(ProviderKind::Tvdb), Some("359728"));
    assert_eq!(s.overview, None, "`<plot />` is empty");
}

#[test]
fn season_people_use_sortorder() {
    let s = season();
    assert_eq!(s.people.len(), 10);
    assert!(s.people.iter().all(|p| p.kind == PersonKind::Actor));
    let nini = s
        .people
        .iter()
        .find(|p| p.role.as_deref() == Some("Nini"))
        .expect("nini");
    assert_eq!(nini.name, "Olivia Rodrigo");
    assert_eq!(nini.sort_order, Some(0));
    assert_eq!(
        nini.image.as_deref(),
        Some("/config/metadata/People/O/Olivia Rodrigo/poster.jpg")
    );
}

#[test]
fn season_art_poster_is_a_local_image() {
    let s = season();
    assert_eq!(s.local_images.len(), 1);
    assert_eq!(s.local_images[0].kind, ImageKind::Primary);
    assert!(s.local_images[0].path.ends_with("Season 1.jpeg"));
}

#[test]
fn season_lockdata_true() {
    let s = parse_season_nfo(
        "<season><lockdata>true</lockdata><seasonnumber>2</seasonnumber></season>",
    )
    .unwrap();
    assert!(s.locked);
    assert_eq!(s.season_number, Some(2));
}

#[test]
fn season_number_falls_back_to_season_tag() {
    let s = parse_season_nfo("<season><season>4</season></season>").unwrap();
    assert_eq!(s.season_number, Some(4));
}

#[test]
fn season_empty_path_and_wrong_root_are_errors() {
    assert!(matches!(
        parse_season_nfo_file(""),
        Err(NfoError::EmptyPath)
    ));
    assert!(matches!(
        parse_season_nfo("<tvshow/>"),
        Err(NfoError::UnexpectedRoot { .. })
    ));
}

// ------------------------------------------------------------------ episode

fn episode() -> sable_metadata::model::EpisodeNfo {
    parse_episode_nfo(fixture("episode_single.nfo")).expect("episode parses")
}

#[test]
fn episode_valid_basic_fields() {
    let e = episode();
    assert_eq!(e.title.as_deref(), Some("The Bone Orchard"));
    assert_eq!(e.series_name.as_deref(), Some("American Gods"));
    assert_eq!(e.episode_number, Some(1));
    assert_eq!(e.season_number, Some(1));
    assert_eq!(
        e.overview.as_deref(),
        Some("A man leaves prison early and is recruited as a bodyguard.")
    );
    assert_eq!(e.runtime_seconds, Some(0));
    assert_eq!(e.official_rating.as_deref(), Some("16"));
    assert_eq!(e.genres, ["Drama", "Mystery", "Sci-Fi & Fantasy"]);
    assert_eq!(e.premiere_date, Some(date(2017, 4, 30)));
    assert_eq!(e.production_year, Some(2017));
    assert_eq!(e.studios, ["Starz"]);
    assert_eq!(e.date_added, Some(datetime(2017, 10, 7, 14, 25, 47)));
}

#[test]
fn episode_valid_numbering_extras() {
    let e = episode();
    assert_eq!(e.episode_number_end, Some(1));
    assert_eq!(e.airs_after_season, Some(2));
    assert_eq!(e.airs_before_season, Some(3));
    assert_eq!(e.airs_before_episode, Some(1));
}

#[test]
fn episode_valid_provider_ids() {
    let e = episode();
    assert_eq!(e.provider_ids.get(ProviderKind::Imdb), Some("tt5017734"));
    assert_eq!(e.provider_ids.get(ProviderKind::Tmdb), Some("1276153"));
    assert!(
        !e.provider_ids.contains(ProviderKind::Tvdb),
        "a bare numeric <id> is not guessed for episodes"
    );
}

#[test]
fn episode_valid_people() {
    let e = episode();
    let names = |kind| {
        e.people_of(&kind)
            .map(|p| p.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(PersonKind::Writer), ["Bryan Fuller", "Michael Green"]);
    assert_eq!(names(PersonKind::Director), ["David Slade"]);
    let actors: Vec<_> = e.people_of(&PersonKind::Actor).collect();
    assert_eq!(actors.len(), 2);
    let shadow = actors
        .iter()
        .find(|p| p.role.as_deref() == Some("Shadow Moon"))
        .expect("shadow");
    assert_eq!(shadow.name, "Ricky Whittle");
    assert_eq!(shadow.sort_order, Some(0));
    assert_eq!(
        shadow.image.as_deref(),
        Some("https://images.example.org/people/shadow.jpg")
    );
}

#[test]
fn episode_negative_display_numbers_are_ignored() {
    let e = parse_episode_nfo(
        "<episodedetails><displayseason>-1</displayseason><displayepisode>-1</displayepisode></episodedetails>",
    )
    .unwrap();
    assert_eq!((e.airs_before_season, e.airs_before_episode), (None, None));
}

#[test]
fn episode_display_numbers_place_specials_when_airsbefore_is_absent() {
    let e = parse_episode_nfo(
        "<episodedetails><displayseason>2</displayseason><displayepisode>5</displayepisode></episodedetails>",
    )
    .unwrap();
    assert_eq!(
        (e.airs_before_season, e.airs_before_episode),
        (Some(2), Some(5))
    );
}

#[test]
fn episode_multi_episode_is_merged() {
    let e = parse_episode_nfo(fixture("episode_multi.nfo")).unwrap();
    assert_eq!(e.title.as_deref(), Some("Rising (1) / Rising (2)"));
    assert_eq!(e.episode_number, Some(1));
    assert_eq!(e.episode_number_end, Some(2));
    assert_eq!(e.season_number, Some(1));
    assert_eq!(
        e.overview.as_deref(),
        Some(
            "A new team travels to a distant galaxy and finds a lost city. / A rescue mission is mounted to free the captured team."
        )
    );
    assert_eq!(e.premiere_date, Some(date(2004, 7, 16)));
    assert_eq!(
        e.production_year,
        Some(2004),
        "year comes from the air date when <year> is absent"
    );
}

#[test]
fn episode_multi_episode_cast_is_not_duplicated() {
    let e = parse_episode_nfo(fixture("episode_multi.nfo")).unwrap();
    assert_eq!(e.people.len(), 2);
}

#[test]
fn episode_multi_episode_unordered_blocks_are_sorted() {
    let e = parse_episode_nfo(fixture("episode_multi_reversed.nfo")).unwrap();
    assert_eq!(e.title.as_deref(), Some("Rising (1) / Rising (2)"));
    assert_eq!(e.episode_number, Some(1));
    assert_eq!(e.episode_number_end, Some(2));
    assert!(e.overview.as_deref().unwrap().starts_with("A new team"));
    assert_eq!(e.premiere_date, Some(date(2004, 7, 16)));
    assert_eq!(e.production_year, Some(2004));
}

#[test]
fn episode_multi_episode_with_missing_tags() {
    let e = parse_episode_nfo(fixture("episode_multi_missing_tags.nfo")).unwrap();
    // <title> exists for episodes 1, 3 and 4 only.
    assert_eq!(
        e.title.as_deref(),
        Some("Rising / Hide and Seek / Thirty-Eight Minutes")
    );
    // <originaltitle> exists for all four.
    assert_eq!(
        e.original_title.as_deref(),
        Some("Rising (1) / Rising (2) / Hide and Seek / Thirty-Eight Minutes")
    );
    assert_eq!(e.episode_number, Some(1));
    assert_eq!(e.episode_number_end, Some(4));
    assert_eq!(e.season_number, Some(1));
    // <plot> exists for episode 1 only.
    assert_eq!(
        e.overview.as_deref(),
        Some("A new team travels to a distant galaxy and finds a lost city.")
    );
    assert_eq!(e.premiere_date, Some(date(2004, 7, 16)));
    assert_eq!(e.production_year, Some(2004));
}

#[test]
fn episode_blocks_are_available_unmerged() {
    let blocks = parse_episode_nfo_blocks(fixture("episode_multi_missing_tags.nfo")).unwrap();
    assert_eq!(blocks.len(), 4);
    assert_eq!(blocks[1].title, None);
    assert_eq!(blocks[3].episode_number, Some(4));
}

#[test]
fn episode_thumb_without_aspect_is_the_primary_image() {
    let e = parse_episode_nfo(fixture("episode_thumb_no_aspect.nfo")).unwrap();
    let primaries: Vec<_> = e
        .remote_images
        .iter()
        .filter(|i| i.kind == ImageKind::Primary)
        .collect();
    assert_eq!(primaries.len(), 1);
    assert_eq!(
        primaries[0].url,
        "https://images.example.org/o/episode-still.jpg"
    );
}

#[test]
fn episode_unknown_unique_id_types_are_ignored() {
    let e = parse_episode_nfo(fixture("episode_thumb_no_aspect.nfo")).unwrap();
    assert!(e.provider_ids.is_empty());
    assert_eq!(e.stream.aspect_ratio.as_deref(), Some("1.77777779"));
    assert_eq!(e.runtime_seconds, Some(1421));
}

#[test]
fn episode_empty_path_empty_input_and_wrong_root_are_errors() {
    assert!(matches!(
        parse_episode_nfo_file(""),
        Err(NfoError::EmptyPath)
    ));
    assert!(matches!(parse_episode_nfo(""), Err(NfoError::EmptyInput)));
    assert!(matches!(
        parse_episode_nfo("<movie/>"),
        Err(NfoError::UnexpectedRoot { .. })
    ));
}

#[test]
fn episode_from_file() {
    let e = parse_episode_nfo_file(fixture_path("episode_multi.nfo")).unwrap();
    assert_eq!(e.episode_number_end, Some(2));
}

#[test]
fn episode_non_episode_blocks_between_episodes_are_skipped() {
    let e = parse_episode_nfo(
        "<episodedetails><title>A</title><episode>1</episode></episodedetails><movie><title>X</title></movie><episodedetails><title>B</title><episode>2</episode></episodedetails>",
    )
    .unwrap();
    assert_eq!(e.title.as_deref(), Some("A / B"));
}

#[test]
fn episode_blocks_without_numbers_keep_document_order() {
    let e = parse_episode_nfo(
        "<episodedetails><title>First</title></episodedetails><episodedetails><title>Second</title></episodedetails>",
    )
    .unwrap();
    assert_eq!(e.title.as_deref(), Some("First / Second"));
    assert_eq!(e.episode_number_end, None);
}

#[test]
fn episode_url_file_yields_ids() {
    let e = parse_episode_nfo("https://www.imdb.com/title/tt0959621/").unwrap();
    assert_eq!(e.provider_ids.get(ProviderKind::Imdb), Some("tt0959621"));
}
