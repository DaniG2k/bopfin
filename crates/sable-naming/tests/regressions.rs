#[macro_use]
mod support;
use sable_naming::{external::ExternalPathParser, music, tv, video};

cases! {
    unicode_containers(ext: &str) {
        let movie = format!("Ranma ½ (1989).{ext}");
        let file = video::resolve(&movie).unwrap();
        assert_eq!(file.name, "Ranma ½");
        assert_eq!(file.year, Some(1989));
        assert_eq!(file.container, Some(ext));

        let path = format!(r"D:\Anime\Ranma ½ (1989)\Season 1\Ranma ½ (1989) - S01E02.{ext}");
        let episode = tv::resolve(&path).unwrap();
        assert_eq!(episode.series_name, "Ranma ½ (1989)");
        assert_eq!((episode.season, episode.episode), (Some(1), Some(2)));
        assert_eq!(episode.container, Some(ext));

        let sidecar = "Ranma ½ (1989).ja.default.ass";
        let track = ExternalPathParser::Subtitle.parse(sidecar, &movie).unwrap();
        assert_eq!(track.language.as_deref(), Some("jpn"));
        assert!(track.is_default);
    }
    avi("avi");
    ogm("ogm");
    mkv("mkv");
    mp4("mp4");
    uppercase("OGM");
}

#[test]
fn unicode_series_year() {
    let series = tv::resolve_series("/Anime/Ranma ½ (1989)/Season 1");
    assert_eq!(series.name, "Ranma ½");
    assert_eq!(series.year, Some(1989));
}

#[test]
fn episode_versions_stay_in_their_folder() {
    let paths = [
        "Ranma ½ (1989)/Season 1/S01E01.ogm",
        "Ranma ½ (2024)/Season 1/S01E01.mkv",
    ];
    let groups = video::resolve_files(
        paths.into_iter().filter_map(video::resolve),
        video::Collection::TvShows,
    );
    assert_eq!(groups.len(), 2);
}

#[test]
fn multibyte_suffix_boundary() {
    assert!(
        ExternalPathParser::Subtitle
            .parse("日本語.en.srt", "日a")
            .is_none()
    );
    assert_eq!(
        video::resolve_list(["日a/日本語.mkv", "日a/日a.mkv"]).len(),
        2
    );
}

#[test]
fn track_prefix_overrides_disc_directory() {
    let track = music::parse_track("Disc 3/2-01 らんま½.flac").unwrap();
    assert_eq!(
        (track.disc, track.track, track.title),
        (Some(2), Some(1), "らんま½")
    );
}

#[test]
fn stack_order_is_numeric() {
    let videos = video::resolve_list(["Movie part10.avi", "Movie part2.avi", "Movie part1.avi"]);
    assert_eq!(
        videos[0].files.iter().map(|f| f.path).collect::<Vec<_>>(),
        ["Movie part1.avi", "Movie part2.avi", "Movie part10.avi"]
    );
}

#[test]
fn adjacent_episode_markers() {
    let e = tv::resolve("Show.S02E01E02E03.mp4").unwrap();
    assert_eq!((e.episode, e.ending_episode), (Some(1), Some(3)));
}

#[test]
fn combined_resolution_and_episode() {
    let e = tv::resolve("Show.1920x800.S02E03.mp4").unwrap();
    assert_eq!((e.season, e.episode), (Some(2), Some(3)));
}
