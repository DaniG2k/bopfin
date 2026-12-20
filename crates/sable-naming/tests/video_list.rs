// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
use sable_naming::video::{self, Collection, ExtraType, Video};

#[test]
fn stack_and_extras() {
    let paths = [
        "Harry Potter and the Deathly Hallows-trailer.mkv",
        "Harry Potter and the Deathly Hallows.trailer.mkv",
        "Harry Potter and the Deathly Hallows part1.mkv",
        "Harry Potter and the Deathly Hallows part2.mkv",
        "Harry Potter and the Deathly Hallows part3.mkv",
        "Harry Potter and the Deathly Hallows part4.mkv",
        "Batman-deleted.mkv",
        "Batman-sample.mkv",
        "Batman-trailer.mkv",
        "Batman part1.mkv",
        "Batman part2.mkv",
        "Batman part3.mkv",
        "Avengers.mkv",
        "Avengers-trailer.mkv",
        "trailer.mkv",
        "WillyWonka-trailer.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 11);
    assert_eq!(
        result
            .iter()
            .find(|v| v.name == "Batman")
            .unwrap()
            .files
            .len(),
        3
    );
    assert_eq!(
        result
            .iter()
            .find(|v| v.name == "Harry Potter and the Deathly Hallows")
            .unwrap()
            .files
            .len(),
        4
    );
    assert_eq!(result[2].extra_type, None);
    assert_eq!(result[3].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[4].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[5].extra_type, Some(ExtraType::DeletedScene));
    assert_eq!(result[6].extra_type, Some(ExtraType::Sample));
    assert_eq!(result[7].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[8].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[9].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[10].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn with_metadata() {
    let paths = ["300.mkv", "300.nfo"];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
}

#[test]
fn with_extra() {
    let paths = ["300.mkv", "300 - trailer.mkv"];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn variation_with_folder_name() {
    let paths = [
        "X-Men Days of Future Past - 1080p.mkv",
        "X-Men Days of Future Past-trailer.mp4",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn trailer2() {
    let paths = [
        "X-Men Days of Future Past - 1080p.mkv",
        "X-Men Days of Future Past-trailer.mp4",
        "X-Men Days of Future Past-trailer2.mp4",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[2].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn resolve_same_name_and_year_returns_single_item() {
    let paths = [
        "Looper (2012)-trailer.mkv",
        "Looper 2012-trailer.mkv",
        "Looper.2012.bluray.720p.x264.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[2].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn resolve_trailer_matches_folder_name_returns_single_item() {
    let paths = [
        "/movies/Looper (2012)/Looper (2012)-trailer.mkv",
        "/movies/Looper (2012)/Looper.bluray.720p.x264.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn separate_files() {
    let paths = [
        "My video 1.mkv",
        "My video 2.mkv",
        "My video 3.mkv",
        "My video 4.mkv",
        "My video 5.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 5);
}

#[test]
fn multi_disc() {
    let paths = [
        "M:/Movies (DVD)/Movies (Musical)/Sound of Music (1965)/Sound of Music Disc 1",
        "M:/Movies (DVD)/Movies (Musical)/Sound of Music (1965)/Sound of Music Disc 2",
    ];
    let result = video::resolve_files(
        paths.into_iter().filter_map(video::resolve_directory),
        Collection::Movies,
    );
    assert_eq!(result.len(), 1);
}

#[test]
fn pound_sign() {
    let paths = ["My movie #1.mp4", "My movie #2.mp4"];
    let result = video::resolve_files(
        paths.into_iter().filter_map(video::resolve_directory),
        Collection::Movies,
    );
    assert_eq!(result.len(), 2);
}

#[test]
fn stacked_with_trailer() {
    let paths = [
        "No (2012) part1.mp4",
        "No (2012) part2.mp4",
        "No (2012) part1-trailer.mp4",
        "No (2012)-trailer.mp4",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[2].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn extras_by_folder_name() {
    let paths = [
        "/Movies/Top Gun (1984)/movie.mp4",
        "/Movies/Top Gun (1984)/Top Gun (1984)-trailer.mp4",
        "/Movies/Top Gun (1984)/Top Gun (1984)-trailer2.mp4",
        "/Movies/trailer.mp4",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[2].extra_type, Some(ExtraType::Trailer));
    assert_eq!(result[3].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn double_tags() {
    let paths = [
        "/MCFAMILY-PC/Private3$/Heterosexual/Breast In Class 2 Counterfeit Racks (2011)/Breast In Class 2 Counterfeit Racks (2011) Disc 1 cd1.avi",
        "/MCFAMILY-PC/Private3$/Heterosexual/Breast In Class 2 Counterfeit Racks (2011)/Breast In Class 2 Counterfeit Racks (2011) Disc 1 cd2.avi",
        "/MCFAMILY-PC/Private3$/Heterosexual/Breast In Class 2 Counterfeit Racks (2011)/Breast In Class 2 Disc 2 cd1.avi",
        "/MCFAMILY-PC/Private3$/Heterosexual/Breast In Class 2 Counterfeit Racks (2011)/Breast In Class 2 Disc 2 cd2.avi",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
}

#[test]
fn argument_out_of_range_exception() {
    let paths =
        ["/nas-markrobbo78/Videos/INDEX HTPC/Movies/Watched/3 - ACTION/Argo (2012)/movie.mkv"];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
}

#[test]
fn colony() {
    let paths = ["The Colony.mkv"];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
}

#[test]
fn four_sisters() {
    let paths = [
        "Four Sisters and a Wedding - A.avi",
        "Four Sisters and a Wedding - B.avi",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
}

#[test]
fn four_rooms() {
    let paths = ["Four Rooms - A.avi", "Four Rooms - A.mp4"];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
}

#[test]
fn movie_trailer() {
    let paths = [
        "/Server/Despicable Me/Despicable Me (2010).mkv",
        "/Server/Despicable Me/trailer.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn resolve_trailer_in_trailers_folder_returns_correct_extra_type() {
    let paths = [
        "/Server/Despicable Me/Despicable Me (2010).mkv",
        "/Server/Despicable Me/trailers/some title.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn subfolders() {
    let paths = [
        "/Movies/Despicable Me/Despicable Me.mkv",
        "/Movies/Despicable Me/trailers/trailer.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn directory_stack() {
    let stack = Video {
        name: "",
        files: vec![],
        alternate_versions: vec![],
        extra_type: None,
    };
    assert!(!stack.contains_file("XX", true));
}
