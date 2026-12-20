//! Provider-id extraction from file names, folder names, URLs, and back to external URLs.
//! The URL half ports Jellyfin's `*ExternalUrlProviderTests` (IMDb, TMDB, MusicBrainz).

use sable_metadata::ids::{
    ProviderIds, ProviderKind, extract_ids_from_name, extract_ids_from_path, extract_ids_from_urls,
    urls,
};

const MBID: &str = "a1b2c3d4-e5f6-7890-abcd-ef1234567890";

fn name_ids(name: &str) -> Vec<(ProviderKind, String)> {
    extract_ids_from_name(name)
        .iter()
        .map(|(k, v)| (k, v.to_owned()))
        .collect()
}

// ------------------------------------------------------------------ file names

#[test]
fn imdb_tag_in_square_brackets() {
    let ids = extract_ids_from_name("Movie (2020) [imdbid-tt1234567]");
    assert_eq!(ids.get(ProviderKind::Imdb), Some("tt1234567"));
}

#[test]
fn tmdb_and_tvdb_tags() {
    let ids = extract_ids_from_name("Show (2010) [tvdbid-81189] [tmdbid-1396]");
    assert_eq!(ids.get(ProviderKind::Tvdb), Some("81189"));
    assert_eq!(ids.get(ProviderKind::Tmdb), Some("1396"));
}

#[test]
fn equals_and_colon_separators() {
    assert_eq!(
        extract_ids_from_name("A [tmdbid=603]").get(ProviderKind::Tmdb),
        Some("603")
    );
    assert_eq!(
        extract_ids_from_name("A [tmdbid:603]").get(ProviderKind::Tmdb),
        Some("603")
    );
}

#[test]
fn braces_and_parentheses() {
    assert_eq!(
        extract_ids_from_name("A {tmdb-603}").get(ProviderKind::Tmdb),
        Some("603")
    );
    assert_eq!(
        extract_ids_from_name("A (tvdbid-81189)").get(ProviderKind::Tvdb),
        Some("81189")
    );
}

#[test]
fn id_suffix_is_optional_and_case_is_ignored() {
    assert_eq!(
        extract_ids_from_name("A [IMDB-tt0133093]").get(ProviderKind::Imdb),
        Some("tt0133093")
    );
    assert_eq!(
        extract_ids_from_name("A [TmdbId-603]").get(ProviderKind::Tmdb),
        Some("603")
    );
}

#[test]
fn bare_imdb_id_in_brackets() {
    assert_eq!(
        extract_ids_from_name("A [tt0133093]").get(ProviderKind::Imdb),
        Some("tt0133093")
    );
}

#[test]
fn music_brainz_tags() {
    let ids = extract_ids_from_name(&format!(
        "Album [musicbrainzalbumid-{MBID}] [musicbrainzartistid-{MBID}]"
    ));
    assert_eq!(ids.get(ProviderKind::MusicBrainzAlbum), Some(MBID));
    assert_eq!(ids.get(ProviderKind::MusicBrainzArtist), Some(MBID));
    let ids = extract_ids_from_name(&format!("Album [musicbrainzreleasegroupid={MBID}]"));
    assert_eq!(ids.get(ProviderKind::MusicBrainzReleaseGroup), Some(MBID));
}

#[test]
fn anidb_and_tvmaze_tags() {
    assert_eq!(
        extract_ids_from_name("A [anidbid-69]").get(ProviderKind::AniDb),
        Some("69")
    );
    assert_eq!(
        extract_ids_from_name("A [tvmazeid-82]").get(ProviderKind::TvMaze),
        Some("82")
    );
}

#[test]
fn unknown_providers_and_malformed_tags_are_ignored() {
    assert!(name_ids("A [foobarid-123]").is_empty());
    assert!(name_ids("A [tmdbid-]").is_empty());
    assert!(name_ids("A [tmdbid-12x]").is_empty());
    assert!(
        name_ids("A [imdbid-12345]").is_empty(),
        "imdb ids start with tt"
    );
    assert!(name_ids("A [musicbrainzalbumid-1234]").is_empty());
    assert!(name_ids("A tmdbid-603 without brackets").is_empty());
    assert!(name_ids("Plain Movie (2020)").is_empty());
}

#[test]
fn the_first_occurrence_of_a_provider_wins() {
    let ids = extract_ids_from_name("A [tmdbid-1] [tmdbid-2]");
    assert_eq!(ids.get(ProviderKind::Tmdb), Some("1"));
}

#[test]
fn year_in_parentheses_is_not_an_id() {
    assert!(name_ids("Movie (2020)").is_empty());
}

// ------------------------------------------------------------------ paths

#[test]
fn leaf_most_component_wins_per_provider() {
    let ids = extract_ids_from_path(
        "/tv/Show [tvdbid-1] [imdbid-tt0000001]/Season 1/Show S01E01 [tvdbid-2].mkv",
    );
    assert_eq!(ids.get(ProviderKind::Tvdb), Some("2"));
    assert_eq!(
        ids.get(ProviderKind::Imdb),
        Some("tt0000001"),
        "inherited from the folder"
    );
}

#[test]
fn windows_separators_are_understood() {
    let ids = extract_ids_from_path(r"C:\Movies\Movie (2020) [tmdbid-603]\Movie (2020).mkv");
    assert_eq!(ids.get(ProviderKind::Tmdb), Some("603"));
}

#[test]
fn path_without_ids_is_empty() {
    assert!(extract_ids_from_path("/movies/Movie (2020)/Movie (2020).mkv").is_empty());
    assert!(extract_ids_from_path("").is_empty());
}

// ------------------------------------------------------------------ URL text

#[test]
fn imdb_urls() {
    let ids = extract_ids_from_urls("https://www.imdb.com/title/tt0944947/");
    assert_eq!(ids.get(ProviderKind::Imdb), Some("tt0944947"));
    let ids = extract_ids_from_urls("http://m.imdb.com/title/tt0944947/reference");
    assert_eq!(ids.get(ProviderKind::Imdb), Some("tt0944947"));
    let ids = extract_ids_from_urls("https://www.imdb.com/de/title/tt0944947/");
    assert_eq!(ids.get(ProviderKind::Imdb), Some("tt0944947"));
}

#[test]
fn tmdb_urls() {
    assert_eq!(
        extract_ids_from_urls("https://www.themoviedb.org/movie/30287-fallo")
            .get(ProviderKind::Tmdb),
        Some("30287")
    );
    assert_eq!(
        extract_ids_from_urls("https://www.themoviedb.org/tv/1399").get(ProviderKind::Tmdb),
        Some("1399")
    );
    let ids = extract_ids_from_urls(
        "https://www.themoviedb.org/collection/702342-justice-league-collection",
    );
    assert_eq!(ids.get(ProviderKind::TmdbCollection), Some("702342"));
    assert!(!ids.contains(ProviderKind::Tmdb));
}

#[test]
fn tvdb_urls() {
    assert_eq!(
        extract_ids_from_urls("https://www.thetvdb.com/?tab=series&id=121361")
            .get(ProviderKind::Tvdb),
        Some("121361")
    );
    assert_eq!(
        extract_ids_from_urls("https://thetvdb.com/?id=5&tab=series").get(ProviderKind::Tvdb),
        Some("5")
    );
    assert_eq!(
        extract_ids_from_urls("https://thetvdb.com/dereferrer/series/81189")
            .get(ProviderKind::Tvdb),
        Some("81189")
    );
}

#[test]
fn music_brainz_urls() {
    let url =
        |entity: &str| extract_ids_from_urls(&format!("https://musicbrainz.org/{entity}/{MBID}"));
    assert_eq!(
        url("artist").get(ProviderKind::MusicBrainzArtist),
        Some(MBID)
    );
    assert_eq!(
        url("release").get(ProviderKind::MusicBrainzAlbum),
        Some(MBID)
    );
    assert_eq!(
        url("release-group").get(ProviderKind::MusicBrainzReleaseGroup),
        Some(MBID)
    );
    assert_eq!(
        url("recording").get(ProviderKind::MusicBrainzTrack),
        Some(MBID)
    );
}

#[test]
fn several_urls_in_one_text() {
    let ids = extract_ids_from_urls(
        "https://www.themoviedb.org/movie/583689\nhttps://www.imdb.com/title/tt4154796\n",
    );
    assert_eq!(
        (ids.get(ProviderKind::Tmdb), ids.get(ProviderKind::Imdb)),
        (Some("583689"), Some("tt4154796"))
    );
}

#[test]
fn unrelated_text_yields_no_ids() {
    assert!(extract_ids_from_urls("https://example.org/movie/123 and tt1234567").is_empty());
    assert!(extract_ids_from_urls("").is_empty());
}

// ------------------------------------------------------------------ the typed map

#[test]
fn set_validates_and_normalises() {
    let mut ids = ProviderIds::new();
    assert!(ids.set(ProviderKind::Imdb, " TT0133093 "));
    assert_eq!(ids.get(ProviderKind::Imdb), Some("tt0133093"));
    assert!(!ids.set(ProviderKind::Imdb, "nonsense"));
    assert_eq!(
        ids.get(ProviderKind::Imdb),
        Some("tt0133093"),
        "a rejected id changes nothing"
    );
}

#[test]
fn set_if_absent_never_overwrites() {
    let mut ids = ProviderIds::new();
    assert!(ids.set_if_absent(ProviderKind::Tmdb, "1"));
    assert!(!ids.set_if_absent(ProviderKind::Tmdb, "2"));
    assert_eq!(ids.get(ProviderKind::Tmdb), Some("1"));
    assert_eq!((ids.len(), ids.is_empty()), (1, false));
}

#[test]
fn merge_missing_only_fills_gaps() {
    let mut a = ProviderIds::new();
    a.set(ProviderKind::Tmdb, "1");
    let mut b = ProviderIds::new();
    b.set(ProviderKind::Tmdb, "2");
    b.set(ProviderKind::Imdb, "tt1");
    a.merge_missing(&b);
    assert_eq!(
        (a.get(ProviderKind::Tmdb), a.get(ProviderKind::Imdb)),
        (Some("1"), Some("tt1"))
    );
}

#[test]
fn aliases_cover_the_spellings_seen_in_the_wild() {
    for (alias, kind) in [
        ("imdb", ProviderKind::Imdb),
        ("IMDbId", ProviderKind::Imdb),
        ("themoviedb", ProviderKind::Tmdb),
        ("tmdb", ProviderKind::Tmdb),
        ("tmdbcol", ProviderKind::TmdbCollection),
        ("tmdbcollection", ProviderKind::TmdbCollection),
        ("thetvdb", ProviderKind::Tvdb),
        ("tvdb_id", ProviderKind::Tvdb),
        ("musicBrainzArtistID", ProviderKind::MusicBrainzArtist),
        (
            "musicbrainzalbumartistid",
            ProviderKind::MusicBrainzAlbumArtist,
        ),
    ] {
        assert_eq!(ProviderKind::from_alias(alias), Some(kind), "{alias}");
    }
    for alias in ["", "id", "sonarr", "radarr", "unknown"] {
        assert_eq!(ProviderKind::from_alias(alias), None, "{alias}");
    }
}

#[test]
fn canonical_names_are_stable() {
    assert_eq!(ProviderKind::Imdb.as_str(), "Imdb");
    assert_eq!(ProviderKind::TmdbCollection.as_str(), "TmdbCollection");
    assert_eq!(
        ProviderKind::MusicBrainzReleaseGroup.as_str(),
        "MusicBrainzReleaseGroup"
    );
}

// ------------------------------------------------------------------ external URLs

#[test]
fn imdb_title_urls() {
    assert_eq!(
        urls::imdb_title("tt1234567").as_deref(),
        Some("https://www.imdb.com/title/tt1234567")
    );
    assert_eq!(urls::imdb_title("garbage"), None);
}

#[test]
fn imdb_season_url_needs_series_id_and_season_number() {
    assert_eq!(
        urls::imdb_season("tt1234567", Some(2)).as_deref(),
        Some("https://www.imdb.com/title/tt1234567/episodes/?season=2")
    );
    assert_eq!(urls::imdb_season("tt1234567", None), None);
    assert_eq!(urls::imdb_season("", Some(1)), None);
}

#[test]
fn tmdb_urls_for_every_level() {
    assert_eq!(
        urls::tmdb_movie("603").as_deref(),
        Some("https://www.themoviedb.org/movie/603")
    );
    assert_eq!(
        urls::tmdb_series("1399").as_deref(),
        Some("https://www.themoviedb.org/tv/1399")
    );
    assert_eq!(
        urls::tmdb_season("1399", Some(3)).as_deref(),
        Some("https://www.themoviedb.org/tv/1399/season/3")
    );
    assert_eq!(
        urls::tmdb_episode("1399", Some(2), Some(5)).as_deref(),
        Some("https://www.themoviedb.org/tv/1399/season/2/episode/5")
    );
    assert_eq!(
        urls::tmdb_collection("702342").as_deref(),
        Some("https://www.themoviedb.org/collection/702342")
    );
}

#[test]
fn tmdb_urls_without_the_pieces_are_none() {
    assert_eq!(urls::tmdb_series("not-a-number"), None);
    assert_eq!(urls::tmdb_season("1399", None), None);
    assert_eq!(urls::tmdb_episode("1399", Some(1), None), None);
    assert_eq!(urls::tmdb_episode("1399", None, Some(1)), None);
    assert_eq!(urls::tmdb_movie(""), None);
}

#[test]
fn music_brainz_urls_per_entity() {
    let url = |kind| urls::musicbrainz(kind, MBID);
    assert_eq!(
        url(ProviderKind::MusicBrainzAlbum).as_deref(),
        Some(&*format!("https://musicbrainz.org/release/{MBID}"))
    );
    assert_eq!(
        url(ProviderKind::MusicBrainzAlbumArtist).as_deref(),
        Some(&*format!("https://musicbrainz.org/artist/{MBID}"))
    );
    assert_eq!(
        url(ProviderKind::MusicBrainzArtist).as_deref(),
        Some(&*format!("https://musicbrainz.org/artist/{MBID}"))
    );
    assert_eq!(
        url(ProviderKind::MusicBrainzReleaseGroup).as_deref(),
        Some(&*format!("https://musicbrainz.org/release-group/{MBID}"))
    );
    assert_eq!(
        url(ProviderKind::MusicBrainzTrack).as_deref(),
        Some(&*format!("https://musicbrainz.org/track/{MBID}"))
    );
}

#[test]
fn music_brainz_urls_reject_bad_ids_and_other_providers() {
    assert_eq!(
        urls::musicbrainz(ProviderKind::MusicBrainzArtist, "nope"),
        None
    );
    assert_eq!(urls::musicbrainz(ProviderKind::Imdb, MBID), None);
}

#[test]
fn extracted_urls_round_trip() {
    let ids = extract_ids_from_urls(&urls::tmdb_series("1399").unwrap());
    assert_eq!(ids.get(ProviderKind::Tmdb), Some("1399"));
    let ids = extract_ids_from_urls(&urls::imdb_title("tt0944947").unwrap());
    assert_eq!(ids.get(ProviderKind::Imdb), Some("tt0944947"));
    let ids =
        extract_ids_from_urls(&urls::musicbrainz(ProviderKind::MusicBrainzArtist, MBID).unwrap());
    assert_eq!(ids.get(ProviderKind::MusicBrainzArtist), Some(MBID));
}
