//! Album and artist NFO parsing. Ported behaviour of Jellyfin's `MusicAlbumNfoProviderTests`
//! and `MusicArtistNfoParserTests`.

mod common;

use common::{fixture, fixture_path};
use sable_metadata::model::ImageKind;
use sable_metadata::{
    NfoError, ProviderKind, parse_album_nfo, parse_album_nfo_file, parse_artist_nfo,
    parse_artist_nfo_file,
};

#[test]
fn album_valid() {
    let a = parse_album_nfo(fixture("album.nfo")).unwrap();
    assert_eq!(a.title.as_deref(), Some("The Best of 1980-1990"));
    assert_eq!(a.production_year, Some(1989));
    assert_eq!(a.genres, ["Pop"]);
    assert!(
        a.tags.contains(&"Rock/Pop".to_owned()),
        "<style> becomes a tag, slash intact"
    );
    assert!(
        a.tags.contains(&"Political".to_owned()),
        "<mood> becomes a tag"
    );
}

#[test]
fn album_review_is_the_overview_and_keeps_newlines() {
    let a = parse_album_nfo(fixture("album.nfo")).unwrap();
    let overview = a.overview.as_deref().unwrap();
    assert!(overview.starts_with("First paragraph of the review.\nSecond paragraph"));
    assert!(overview.ends_with("Third paragraph of the review."));
    assert_eq!(overview.lines().count(), 3);
}

#[test]
fn album_music_brainz_ids() {
    let a = parse_album_nfo(fixture("album.nfo")).unwrap();
    assert_eq!(
        a.provider_ids.get(ProviderKind::MusicBrainzAlbum),
        Some("59b5a40b-e2fd-3f18-a218-e8c9aae12ab5")
    );
    assert_eq!(
        a.provider_ids.get(ProviderKind::MusicBrainzReleaseGroup),
        Some("6c301dbd-6ccb-3403-a6c4-6a22240a0297")
    );
    assert_eq!(
        a.provider_ids.get(ProviderKind::MusicBrainzAlbumArtist),
        Some("a3cb23fc-acd3-4ce0-8f36-1e5aa6a18432")
    );
}

#[test]
fn album_credits_label_and_flags() {
    let a = parse_album_nfo(fixture("album.nfo")).unwrap();
    assert_eq!(a.album_artists, ["U2"]);
    assert_eq!(a.artist_description.as_deref(), Some("U2"));
    assert_eq!(a.label.as_deref(), Some("Island"));
    assert_eq!(a.studios, ["Island"]);
    assert_eq!(a.release_type.as_deref(), Some("album"));
    assert!(a.compilation);
}

#[test]
fn album_cover_and_sentinel_rating() {
    let a = parse_album_nfo(fixture("album.nfo")).unwrap();
    assert_eq!(
        a.remote_image(ImageKind::Primary).unwrap().url,
        "https://images.example.org/o/cover.jpg"
    );
    // Kodi writes -1 for "unrated".
    assert_eq!(a.community_rating, None);
}

#[test]
fn album_invalid_music_brainz_id_is_dropped() {
    let a = parse_album_nfo("<album><musicbrainzalbumid>not-a-uuid</musicbrainzalbumid></album>")
        .unwrap();
    assert!(a.provider_ids.is_empty());
}

#[test]
fn album_music_brainz_ids_are_lower_cased() {
    let a = parse_album_nfo("<album><musicbrainzalbumid>59B5A40B-E2FD-3F18-A218-E8C9AAE12AB5</musicbrainzalbumid></album>")
        .unwrap();
    assert_eq!(
        a.provider_ids.get(ProviderKind::MusicBrainzAlbum),
        Some("59b5a40b-e2fd-3f18-a218-e8c9aae12ab5")
    );
}

#[test]
fn album_empty_path_and_wrong_root_are_errors() {
    assert!(matches!(parse_album_nfo_file(""), Err(NfoError::EmptyPath)));
    assert!(matches!(
        parse_album_nfo("<artist/>"),
        Err(NfoError::UnexpectedRoot { .. })
    ));
    assert!(matches!(parse_album_nfo(""), Err(NfoError::EmptyInput)));
}

#[test]
fn album_from_file() {
    let a = parse_album_nfo_file(fixture_path("album.nfo")).unwrap();
    assert_eq!(a.title.as_deref(), Some("The Best of 1980-1990"));
}

#[test]
fn artist_valid() {
    let a = parse_artist_nfo(fixture("artist.nfo")).unwrap();
    assert_eq!(a.title.as_deref(), Some("U2"));
    assert_eq!(a.sort_title.as_deref(), Some("U2"));
    assert_eq!(
        a.provider_ids.get(ProviderKind::MusicBrainzArtist),
        Some("a3cb23fc-acd3-4ce0-8f36-1e5aa6a18432")
    );
    assert_eq!(a.genres, ["Rock"]);
}

#[test]
fn artist_biography_and_dates() {
    let a = parse_artist_nfo(fixture("artist.nfo")).unwrap();
    assert_eq!(
        a.overview.as_deref(),
        Some("An Irish rock band from Dublin.")
    );
    assert_eq!(a.disambiguation.as_deref(), Some("Irish rock band"));
    assert_eq!(a.formed.as_deref(), Some("Dublin, Ireland (1976)"));
    assert_eq!(a.born, None);
    assert!(a.tags.contains(&"Rock/Pop".to_owned()));
}

#[test]
fn artist_discography() {
    let a = parse_artist_nfo(fixture("artist.nfo")).unwrap();
    assert_eq!(a.discography.len(), 2);
    assert_eq!(
        (a.discography[1].title.as_str(), a.discography[1].year),
        ("The Joshua Tree", Some(1987))
    );
}

#[test]
fn artist_empty_path_and_wrong_root_are_errors() {
    assert!(matches!(
        parse_artist_nfo_file(""),
        Err(NfoError::EmptyPath)
    ));
    assert!(matches!(
        parse_artist_nfo("<album/>"),
        Err(NfoError::UnexpectedRoot { .. })
    ));
}

#[test]
fn artist_from_file_and_url_file() {
    let a = parse_artist_nfo_file(fixture_path("artist.nfo")).unwrap();
    assert_eq!(a.title.as_deref(), Some("U2"));
    let a = parse_artist_nfo("https://musicbrainz.org/artist/a3cb23fc-acd3-4ce0-8f36-1e5aa6a18432")
        .unwrap();
    assert_eq!(
        a.provider_ids.get(ProviderKind::MusicBrainzArtist),
        Some("a3cb23fc-acd3-4ce0-8f36-1e5aa6a18432")
    );
}
