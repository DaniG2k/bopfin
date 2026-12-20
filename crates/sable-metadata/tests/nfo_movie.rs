//! Movie NFO parsing. Ported behaviour of Jellyfin's `MovieNfoParserTests`, plus the
//! music-video root and URL-file flavours.

mod common;

use common::{date, datetime, fixture, fixture_path};
use sable_metadata::model::{ImageKind, PersonKind, Video3DFormat};
use sable_metadata::{NfoError, ProviderKind, parse_movie_nfo, parse_movie_nfo_file};
use std::path::Path;

fn full() -> sable_metadata::model::MovieNfo {
    parse_movie_nfo(fixture("movie_full.nfo")).expect("full movie parses")
}

#[test]
fn fetch_valid_basic_fields() {
    let m = full();
    assert_eq!(m.title.as_deref(), Some("Justice League"));
    assert_eq!(m.original_title.as_deref(), Some("Justice League"));
    assert_eq!(m.tagline.as_deref(), Some("Justice for all."));
    assert_eq!(m.outline.as_deref(), Some("A short summary."));
    assert_eq!(
        m.overview.as_deref(),
        Some("A longer plot synopsis written for this test.")
    );
    assert_eq!(m.official_rating.as_deref(), Some("Australia:M"));
    assert_eq!(m.custom_rating.as_deref(), Some("8.7"));
    assert_eq!(m.critic_rating, Some(7.6));
    assert_eq!(m.language.as_deref(), Some("en"));
    assert_eq!(m.country_code.as_deref(), Some("us"));
}

#[test]
fn fetch_valid_provider_ids() {
    let m = full();
    assert_eq!(m.provider_ids.get(ProviderKind::Imdb), Some("tt0974015"));
    assert_eq!(m.provider_ids.get(ProviderKind::Tmdb), Some("141052"));
    // `<uniqueid type="sonarr">` is not a provider we know; it is ignored.
    assert_eq!(m.provider_ids.len(), 3);
}

#[test]
fn fetch_valid_lists() {
    let m = full();
    assert_eq!(m.genres, ["Action", "Adventure", "Fantasy", "Sci-Fi"]);
    assert_eq!(m.studios, ["DC Comics"]);
    assert_eq!(m.countries, ["USA", "Canada"]);
}

#[test]
fn fetch_valid_dates() {
    let m = full();
    assert_eq!(m.premiere_date, Some(date(2017, 11, 15)));
    assert_eq!(m.end_date, Some(date(2017, 11, 16)));
    assert_eq!(m.production_year, Some(2017));
    assert_eq!(m.date_added, Some(datetime(2019, 8, 6, 9, 1, 18)));
}

#[test]
fn fetch_valid_stream_details() {
    let m = full();
    assert_eq!(m.stream.aspect_ratio.as_deref(), Some("1.777778"));
    assert_eq!(m.stream.video_3d, Some(Video3DFormat::HalfSideBySide));
    assert_eq!(m.stream.width, Some(1920));
    assert_eq!(m.stream.height, Some(1080));
    assert!(m.stream.has_subtitles);
}

#[test]
fn stream_duration_beats_runtime_minutes() {
    // <runtime>120</runtime> would be 7200s; <durationinseconds>6268 wins.
    assert_eq!(full().runtime_seconds, Some(6268));
}

#[test]
fn runtime_minutes_used_without_stream_details() {
    let m = parse_movie_nfo("<movie><title>T</title><runtime>95</runtime></movie>").unwrap();
    assert_eq!(m.runtime_seconds, Some(95 * 60));
}

#[test]
fn fetch_valid_trailer_and_ratings() {
    let m = full();
    assert_eq!(
        m.remote_trailers,
        ["https://www.youtube.com/watch?v=dQw4w9WgXcQ"]
    );
    assert_eq!(m.ratings.len(), 2);
    assert_eq!(m.ratings[0].source, "imdb");
    assert_eq!(m.ratings[0].votes, Some(335_583));
    assert!(m.ratings[0].is_default);
    // No <communityrating>: the default <ratings> entry is used.
    assert_eq!(m.community_rating, Some(6.4));
}

#[test]
fn fetch_valid_people() {
    let m = full();
    assert_eq!(m.people.len(), 20);

    let writers: Vec<_> = m
        .people_of(&PersonKind::Writer)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(writers.len(), 3);
    for name in ["Jerry Siegel", "Joe Shuster", "Test"] {
        assert!(writers.contains(&name), "missing writer {name}");
    }

    // `<director>Zack Snyder,</director>`: the stray comma is dropped.
    let directors: Vec<_> = m.people_of(&PersonKind::Director).collect();
    assert_eq!(directors.len(), 1);
    assert_eq!(directors[0].name, "Zack Snyder");

    let actors: Vec<_> = m.people_of(&PersonKind::Actor).collect();
    assert_eq!(actors.len(), 15);
    let aquaman = actors
        .iter()
        .find(|p| p.role.as_deref() == Some("Aquaman"))
        .expect("aquaman");
    assert_eq!(aquaman.name, "Jason Momoa");
    assert_eq!(aquaman.sort_order, Some(5));
    assert_eq!(
        aquaman.image.as_deref(),
        Some("https://images.example.org/people/5.jpg")
    );

    let lyricist = m.people_of(&PersonKind::Lyricist).next().expect("lyricist");
    assert_eq!(lyricist.name, "Test Lyricist");
}

#[test]
fn fetch_valid_user_data() {
    let data = full().user_data.clone().expect("user data");
    assert_eq!(data.play_count, Some(2));
    assert_eq!(data.played, Some(true));
    assert_eq!(data.last_played, Some(datetime(2021, 2, 11, 7, 47, 23)));
}

#[test]
fn fetch_valid_movie_set() {
    let m = full();
    assert_eq!(
        m.provider_ids.get(ProviderKind::TmdbCollection),
        Some("702342")
    );
    assert_eq!(
        m.collection_name.as_deref(),
        Some("Justice League Collection")
    );
}

#[test]
fn fetch_valid_remote_images_one_per_kind() {
    let m = full();
    // set.* aspects are for the collection, not the movie; extras of a kind are dropped.
    assert_eq!(m.remote_images.len(), 7);
    let url = |kind| m.remote_image(kind).map(|i| i.url.as_str());
    assert_eq!(
        url(ImageKind::Primary),
        Some("https://images.example.org/o/poster-1.jpg")
    );
    assert_eq!(
        url(ImageKind::Logo),
        Some("https://images.example.org/o/logo-1.png")
    );
    assert_eq!(
        url(ImageKind::Banner),
        Some("https://images.example.org/o/banner-1.jpg")
    );
    assert_eq!(
        url(ImageKind::Thumb),
        Some("https://images.example.org/o/landscape-1.jpg")
    );
    assert_eq!(
        url(ImageKind::Art),
        Some("https://images.example.org/o/clearart-1.png")
    );
    assert_eq!(
        url(ImageKind::Disc),
        Some("https://images.example.org/o/disc-1.png")
    );
    // First backdrop in document order: the aspect="fanart" thumb precedes the <fanart> block.
    assert_eq!(
        url(ImageKind::Backdrop),
        Some("https://images.example.org/o/aspect-fanart.jpg")
    );
}

#[test]
fn image_preview_url_is_kept() {
    let poster = full()
        .remote_image(ImageKind::Primary)
        .cloned()
        .expect("poster");
    assert_eq!(
        poster.preview.as_deref(),
        Some("https://images.example.org/p/poster-1.jpg")
    );
}

#[test]
fn local_image_paths_are_kept_and_platform_filterable() {
    let m = full();
    // Both the Windows and the Unix path are reported as written...
    assert_eq!(m.local_images.len(), 2);
    assert!(m.local_images.iter().all(|i| i.kind == ImageKind::Primary));
    // ...and exactly one is absolute on the current platform.
    let native = m
        .local_images
        .iter()
        .filter(|i| Path::new(&i.path).is_absolute())
        .count();
    assert_eq!(native, 1);
}

#[test]
fn fanart_tag_block_gives_backdrop_and_ignores_non_url_aspect_fanart() {
    let m = parse_movie_nfo(fixture("movie_fanart_only.nfo")).unwrap();
    let backdrops: Vec<_> = m
        .remote_images
        .iter()
        .filter(|i| i.kind == ImageKind::Backdrop)
        .collect();
    assert_eq!(backdrops.len(), 1);
    assert_eq!(
        backdrops[0].url,
        "https://images.example.org/o/fanart-one.jpg"
    );
    assert_eq!(
        backdrops[0].preview.as_deref(),
        Some("https://images.example.org/p/one.jpg")
    );
    assert!(
        m.local_images.is_empty(),
        "relative file names are not local images"
    );
}

#[test]
fn url_file_imdb() {
    let m = parse_movie_nfo("https://www.imdb.com/title/tt0944947/\n").unwrap();
    assert_eq!(m.provider_ids.get(ProviderKind::Imdb), Some("tt0944947"));
    assert!(m.title.is_none());
}

#[test]
fn url_file_tmdb_with_slug() {
    let m = parse_movie_nfo("https://www.themoviedb.org/movie/30287-fallo").unwrap();
    assert_eq!(m.provider_ids.get(ProviderKind::Tmdb), Some("30287"));
}

#[test]
fn url_file_radarr_has_tmdb_and_imdb() {
    let m = parse_movie_nfo(
        "https://www.themoviedb.org/movie/583689\nhttps://www.imdb.com/title/tt4154796\n",
    )
    .unwrap();
    assert_eq!(m.provider_ids.get(ProviderKind::Tmdb), Some("583689"));
    assert_eq!(m.provider_ids.get(ProviderKind::Imdb), Some("tt4154796"));
}

#[test]
fn xml_followed_by_url_lines_merges_ids() {
    let m =
        parse_movie_nfo("<movie><title>X</title></movie>\nhttps://www.themoviedb.org/movie/42\n")
            .unwrap();
    assert_eq!(m.title.as_deref(), Some("X"));
    assert_eq!(m.provider_ids.get(ProviderKind::Tmdb), Some("42"));
}

#[test]
fn xml_ids_win_over_trailing_urls() {
    let m = parse_movie_nfo(
        "<movie><uniqueid type=\"tmdb\">1</uniqueid></movie>\nhttps://www.themoviedb.org/movie/2\n",
    )
    .unwrap();
    assert_eq!(m.provider_ids.get(ProviderKind::Tmdb), Some("1"));
}

#[test]
fn empty_path_is_an_error() {
    assert!(matches!(parse_movie_nfo_file(""), Err(NfoError::EmptyPath)));
}

#[test]
fn empty_input_is_an_error() {
    assert!(matches!(parse_movie_nfo(""), Err(NfoError::EmptyInput)));
    assert!(matches!(
        parse_movie_nfo("  \n\t "),
        Err(NfoError::EmptyInput)
    ));
}

#[test]
fn wrong_root_is_an_error() {
    let err = parse_movie_nfo("<tvshow><title>Show</title></tvshow>").unwrap_err();
    assert!(matches!(err, NfoError::UnexpectedRoot { ref found, .. } if found == "tvshow"));
}

#[test]
fn no_root_and_no_urls_is_an_error() {
    assert!(matches!(
        parse_movie_nfo("just some text"),
        Err(NfoError::UnexpectedRoot { .. })
    ));
}

#[test]
fn missing_file_reports_io_error_with_path() {
    let err = parse_movie_nfo_file("/definitely/not/here.nfo").unwrap_err();
    assert!(
        matches!(err, NfoError::Io { ref path, .. } if path == Path::new("/definitely/not/here.nfo"))
    );
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn parses_from_file_path() {
    let m = parse_movie_nfo_file(fixture_path("movie_full.nfo")).unwrap();
    assert_eq!(m.title.as_deref(), Some("Justice League"));
}

#[test]
fn escaped_xml_special_characters() {
    let m = parse_movie_nfo(fixture("movie_escaped.nfo")).unwrap();
    assert_eq!(m.title.as_deref(), Some("Lilo & Stitch"));
    assert_eq!(m.original_title.as_deref(), Some("Lilo & Stitch"));
    assert_eq!(
        m.collection_name.as_deref(),
        Some("Lilo & Stitch Collection")
    );
    let plot = m.overview.clone().expect("plot");
    assert!(plot.starts_with(">>"));
    assert!(plot.ends_with("<<"));
    assert!(plot.contains("\"quotes\""));
    assert!(plot.contains("apostrophe's"));
    assert!(plot.contains("café"), "numeric character reference &#233;");
    assert!(
        plot.contains('\u{2603}'),
        "hex character reference &#x2603;"
    );
}

#[test]
fn tmdbcol_unique_id_is_normalised_to_tmdb_collection() {
    let m = parse_movie_nfo(fixture("movie_escaped.nfo")).unwrap();
    assert_eq!(
        m.provider_ids.get(ProviderKind::TmdbCollection),
        Some("97020")
    );
    assert_eq!(m.provider_ids.len(), 1, "no raw `tmdbcol` entry");
    assert_eq!(
        ProviderKind::from_alias("tmdbcol"),
        Some(ProviderKind::TmdbCollection)
    );
}

fn rating_doc(tags: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<movie><title>Test Movie</title>{tags}</movie>"
    )
}

#[test]
fn community_rating_valid() {
    let m = parse_movie_nfo(rating_doc("<communityrating>7.5</communityrating>")).unwrap();
    assert_eq!(m.community_rating, Some(7.5));
}

#[test]
fn community_rating_out_of_range_is_ignored() {
    let m = parse_movie_nfo(rating_doc("<communityrating>15.5</communityrating>")).unwrap();
    assert_eq!(m.community_rating, None);
    let m = parse_movie_nfo(rating_doc("<communityrating>-1</communityrating>")).unwrap();
    assert_eq!(m.community_rating, None);
}

#[test]
fn community_rating_accepts_decimal_comma() {
    let m = parse_movie_nfo(rating_doc("<communityrating>7,5</communityrating>")).unwrap();
    assert_eq!(m.community_rating, Some(7.5));
}

#[test]
fn ratings_that_are_not_finite_are_ignored() {
    let m = parse_movie_nfo(rating_doc(
        "<rating>NaN</rating><criticrating>Infinity</criticrating>",
    ))
    .unwrap();
    assert_eq!(m.community_rating, None);
    assert_eq!(m.critic_rating, None);
}

#[test]
fn legacy_plain_rating_is_the_community_rating() {
    let m = parse_movie_nfo(rating_doc("<rating>8.25</rating>")).unwrap();
    assert_eq!(m.community_rating, Some(8.25));
}

#[test]
fn critic_rating_uses_a_hundred_point_scale() {
    let m = parse_movie_nfo(rating_doc("<criticrating>87</criticrating>")).unwrap();
    assert_eq!(m.critic_rating, Some(87.0));
    let m = parse_movie_nfo(rating_doc("<criticrating>101</criticrating>")).unwrap();
    assert_eq!(m.critic_rating, None);
}

#[test]
fn default_rating_is_rescaled_to_ten() {
    let m = parse_movie_nfo(rating_doc(
        "<ratings><rating name=\"a\" max=\"100\" default=\"true\"><value>64</value></rating></ratings>",
    ))
    .unwrap();
    assert_eq!(m.community_rating, Some(6.4));
}

#[test]
fn music_video_root_is_accepted() {
    let m = parse_movie_nfo(fixture("musicvideo.nfo")).unwrap();
    assert_eq!(m.title.as_deref(), Some("Dancing Queen"));
    assert_eq!(m.artists, ["ABBA"]);
    assert_eq!(m.album.as_deref(), Some("Arrival"));
    assert_eq!(m.genres, ["Pop"]);
    assert_eq!(m.runtime_seconds, Some(120));
}

#[test]
fn trailers_other_than_youtube_plugin_or_http_are_dropped() {
    let m = parse_movie_nfo(
        "<movie><trailer>plugin://plugin.video.vimeo/?x=1</trailer><trailer>https://example.org/t.mp4</trailer><trailer>/local/trailer.mkv</trailer></movie>",
    )
    .unwrap();
    assert_eq!(m.remote_trailers, ["https://example.org/t.mp4"]);
}

#[test]
fn bare_id_tag_is_an_imdb_id_only_when_it_looks_like_one() {
    let m = parse_movie_nfo("<movie><id>tt1234567</id></movie>").unwrap();
    assert_eq!(m.provider_ids.get(ProviderKind::Imdb), Some("tt1234567"));
    // For movies a numeric <id> is ambiguous, so it is not guessed at.
    let m = parse_movie_nfo("<movie><id>12345</id></movie>").unwrap();
    assert!(m.provider_ids.is_empty());
}

#[test]
fn invalid_provider_ids_are_dropped() {
    let m = parse_movie_nfo("<movie><uniqueid type=\"imdb\">not-an-id</uniqueid><uniqueid type=\"tmdb\">12x</uniqueid></movie>")
        .unwrap();
    assert!(m.provider_ids.is_empty());
}

#[test]
fn tag_style_ids_are_read_case_insensitively() {
    let m =
        parse_movie_nfo("<movie><IMDBID>tt7654321</IMDBID><tmdbId>603</tmdbId></movie>").unwrap();
    assert_eq!(m.provider_ids.get(ProviderKind::Imdb), Some("tt7654321"));
    assert_eq!(m.provider_ids.get(ProviderKind::Tmdb), Some("603"));
}

#[test]
fn year_falls_back_to_premiere_date() {
    let m = parse_movie_nfo("<movie><premiered>1999-03-31</premiered></movie>").unwrap();
    assert_eq!(m.production_year, Some(1999));
    assert_eq!(m.premiere_date, Some(date(1999, 3, 31)));
}

#[test]
fn explicit_year_beats_premiere_year() {
    let m = parse_movie_nfo("<movie><year>2000</year><premiered>1999-03-31</premiered></movie>")
        .unwrap();
    assert_eq!(m.production_year, Some(2000));
}

#[test]
fn lockdata_flag() {
    assert!(
        parse_movie_nfo("<movie><lockdata>true</lockdata></movie>")
            .unwrap()
            .locked
    );
    assert!(
        !parse_movie_nfo("<movie><lockdata>false</lockdata></movie>")
            .unwrap()
            .locked
    );
    assert!(!parse_movie_nfo("<movie/>").unwrap().locked);
}

#[test]
fn empty_elements_yield_none_not_empty_strings() {
    let m = parse_movie_nfo(
        "<movie><title>T</title><tagline></tagline><plot/><outline>  </outline></movie>",
    )
    .unwrap();
    assert_eq!(m.tagline, None);
    assert_eq!(m.overview, None);
    assert_eq!(m.outline, None);
}

#[test]
fn tag_names_are_case_insensitive() {
    let m =
        parse_movie_nfo("<Movie><Title>Cased</Title><OriginalTitle>Orig</OriginalTitle></Movie>")
            .unwrap();
    assert_eq!(m.title.as_deref(), Some("Cased"));
    assert_eq!(m.original_title.as_deref(), Some("Orig"));
}

#[test]
fn legacy_slash_separated_lists_are_split_but_names_with_slashes_survive() {
    let m = parse_movie_nfo("<movie><genre>Action / Adventure</genre><genre>Rock/Pop</genre><studio>A / B</studio></movie>")
        .unwrap();
    assert_eq!(m.genres, ["Action", "Adventure", "Rock/Pop"]);
    assert_eq!(m.studios, ["A", "B"]);
}

#[test]
fn duplicate_genres_and_people_are_collapsed() {
    let m = parse_movie_nfo(
        "<movie><genre>Drama</genre><genre>Drama</genre><director>A</director><director>A</director></movie>",
    )
    .unwrap();
    assert_eq!(m.genres, ["Drama"]);
    assert_eq!(m.people.len(), 1);
}

#[test]
fn dates_accept_iso_timestamps_and_alternate_separators() {
    let m = parse_movie_nfo("<movie><premiered>2001/02/03</premiered><dateadded>2020-01-02T03:04:05</dateadded></movie>")
        .unwrap();
    assert_eq!(m.premiere_date, Some(date(2001, 2, 3)));
    assert_eq!(m.date_added, Some(datetime(2020, 1, 2, 3, 4, 5)));
    let m = parse_movie_nfo(
        "<movie><premiered>not a date</premiered><dateadded>2020-13-40</dateadded></movie>",
    )
    .unwrap();
    assert_eq!(m.premiere_date, None);
    assert_eq!(m.date_added, None);
}

#[test]
fn parsed_model_survives_a_serde_round_trip() {
    let original = full();
    let json = serde_json::to_string(&original).expect("serialize");
    let back: sable_metadata::model::MovieNfo = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, original);
}
