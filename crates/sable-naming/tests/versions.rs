// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
use sable_naming::video::{self, Collection, ExtraType, Video};

// Check every part of every version by its position in the input fixture.
// The first slice is the primary version, followed by alternates in display order.
fn check_versions(video: &Video<'_>, input: &[&str], versions: &[&[usize]]) {
    assert_eq!(video.alternate_versions.len() + 1, versions.len());
    for (version, indices) in std::iter::once(video)
        .chain(&video.alternate_versions)
        .zip(versions)
    {
        let paths: Vec<_> = version.files.iter().map(|f| f.path).collect();
        let expected: Vec<_> = indices.iter().map(|&i| input[i]).collect();
        assert_eq!(paths, expected);
    }
}

fn tv<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<Video<'a>> {
    video::resolve_files(
        paths.into_iter().filter_map(video::resolve),
        Collection::TvShows,
    )
}

#[test]
fn multi_edition1() {
    let paths = [
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past - 1080p.mkv",
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past-trailer.mp4",
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past - [hsbs].mkv",
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past [hsbs].mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    check_versions(&result[0], &paths, &[&[0], &[2], &[3]]);
    check_versions(&result[1], &paths, &[&[1]]);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn multi_edition2() {
    let paths = [
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past - apple.mkv",
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past-trailer.mp4",
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past - banana.mkv",
        "/movies/X-Men Days of Future Past/X-Men Days of Future Past [banana].mp4",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 2);
    check_versions(&result[0], &paths, &[&[0], &[2], &[3]]);
    check_versions(&result[1], &paths, &[&[1]]);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn multi_edition3() {
    let paths = [
        "/movies/The Phantom of the Opera (1925)/The Phantom of the Opera (1925) - 1925 version.mkv",
        "/movies/The Phantom of the Opera (1925)/The Phantom of the Opera (1925) - 1929 version.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn letter_folders() {
    let paths = [
        "/movies/M/Movie 1.mkv",
        "/movies/M/Movie 2.mkv",
        "/movies/M/Movie 3.mkv",
        "/movies/M/Movie 4.mkv",
        "/movies/M/Movie 5.mkv",
        "/movies/M/Movie 6.mkv",
        "/movies/M/Movie 7.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version_limit() {
    let paths = [
        "/movies/Movie/Movie.mkv",
        "/movies/Movie/Movie-2.mkv",
        "/movies/Movie/Movie-3.mkv",
        "/movies/Movie/Movie-4.mkv",
        "/movies/Movie/Movie-5.mkv",
        "/movies/Movie/Movie-6.mkv",
        "/movies/Movie/Movie-7.mkv",
        "/movies/Movie/Movie-8.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(
        &result[0],
        &paths,
        &[&[0], &[1], &[2], &[3], &[4], &[5], &[6], &[7]],
    );
}

#[test]
fn multi_version_limit2() {
    let paths = [
        "/movies/Mo/Movie 1.mkv",
        "/movies/Mo/Movie 2.mkv",
        "/movies/Mo/Movie 3.mkv",
        "/movies/Mo/Movie 4.mkv",
        "/movies/Mo/Movie 5.mkv",
        "/movies/Mo/Movie 6.mkv",
        "/movies/Mo/Movie 7.mkv",
        "/movies/Mo/Movie 8.mkv",
        "/movies/Mo/Movie 9.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version3() {
    let paths = [
        "/movies/Movie/Movie 1.mkv",
        "/movies/Movie/Movie 2.mkv",
        "/movies/Movie/Movie 3.mkv",
        "/movies/Movie/Movie 4.mkv",
        "/movies/Movie/Movie 5.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version4() {
    let paths = [
        "/movies/Iron Man/Iron Man.mkv",
        "/movies/Iron Man/Iron Man (2008).mkv",
        "/movies/Iron Man/Iron Man (2009).mkv",
        "/movies/Iron Man/Iron Man (2010).mkv",
        "/movies/Iron Man/Iron Man (2011).mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version5() {
    let paths = [
        "/movies/Iron Man/Iron Man.mkv",
        "/movies/Iron Man/Iron Man-720p.mkv",
        "/movies/Iron Man/Iron Man-test.mkv",
        "/movies/Iron Man/Iron Man-bluray.mkv",
        "/movies/Iron Man/Iron Man-3d.mkv",
        "/movies/Iron Man/Iron Man-3d-hsbs.mkv",
        "/movies/Iron Man/Iron Man[test].mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(
        &result[0],
        &paths,
        &[&[0], &[1], &[4], &[5], &[3], &[2], &[6]],
    );
}

#[test]
fn multi_version6() {
    let paths = [
        "/movies/Iron Man/Iron Man.mkv",
        "/movies/Iron Man/Iron Man - 720p.mkv",
        "/movies/Iron Man/Iron Man - test.mkv",
        "/movies/Iron Man/Iron Man - bluray.mkv",
        "/movies/Iron Man/Iron Man - 3d.mkv",
        "/movies/Iron Man/Iron Man - 3d-hsbs.mkv",
        "/movies/Iron Man/Iron Man [test].mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(
        &result[0],
        &paths,
        &[&[0], &[1], &[4], &[5], &[3], &[2], &[6]],
    );
}

#[test]
fn multi_version7() {
    let paths = [
        "/movies/Iron Man/Iron Man - B (2006).mkv",
        "/movies/Iron Man/Iron Man - C (2007).mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version8() {
    let paths = [
        "/movies/Iron Man/Iron Man.mkv",
        "/movies/Iron Man/Iron Man_720p.mkv",
        "/movies/Iron Man/Iron Man_test.mkv",
        "/movies/Iron Man/Iron Man_bluray.mkv",
        "/movies/Iron Man/Iron Man_3d.mkv",
        "/movies/Iron Man/Iron Man_3d-hsbs.mkv",
        "/movies/Iron Man/Iron Man_3d.hsbs.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(
        &result[0],
        &paths,
        &[&[0], &[1], &[4], &[5], &[6], &[3], &[2]],
    );
    assert_eq!(
        result[0].alternate_versions[2].files[0].format_3d,
        Some("hsbs")
    );
}

#[test]
fn multi_version9() {
    let paths = [
        "/movies/Iron Man/Iron Man (2007).mkv",
        "/movies/Iron Man/Iron Man (2008).mkv",
        "/movies/Iron Man/Iron Man (2009).mkv",
        "/movies/Iron Man/Iron Man (2010).mkv",
        "/movies/Iron Man/Iron Man (2011).mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version10() {
    let paths = [
        "/movies/Blade Runner (1982)/Blade Runner (1982) [Final Cut] [1080p HEVC AAC].mkv",
        "/movies/Blade Runner (1982)/Blade Runner (1982) [EE by ADM] [480p HEVC AAC,AAC,AAC].mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn multi_version11() {
    let paths = [
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) [1080p] Blu-ray.x264.DTS.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) [2160p] Blu-ray.x265.AAC.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[1], &[0]]);
}

#[test]
fn multi_version12() {
    let paths = [
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - Theatrical Release.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - Directors Cut.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 1080p.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 2160p.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 720p.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016).mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[5], &[3], &[2], &[4], &[1], &[0]]);
}

#[test]
fn multi_version13() {
    let paths = [
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - Theatrical Release.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - Directors Cut.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 1080p.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 2160p.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 1080p Directors Cut.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 2160p Remux.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 1080p Theatrical Release.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 720p.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 1080p Remux.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 720p Directors Cut.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016) - 1080p High Bitrate.mkv",
        "/movies/X-Men Apocalypse (2016)/X-Men Apocalypse (2016).mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(
        &result[0],
        &paths,
        &[
            &[11],
            &[3],
            &[5],
            &[2],
            &[4],
            &[10],
            &[8],
            &[6],
            &[7],
            &[9],
            &[1],
            &[0],
        ],
    );
}

#[test]
fn resolve_given_folder_name_with_brackets_and_hyphens_groups_based_on_folder_name() {
    let paths = [
        "/movies/John Wick - Kapitel 3 (2019) [imdbid=tt6146586]/John Wick - Kapitel 3 (2019) [imdbid=tt6146586] - Version 1.mkv",
        "/movies/John Wick - Kapitel 3 (2019) [imdbid=tt6146586]/John Wick - Kapitel 3 (2019) [imdbid=tt6146586] - Version 2.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn resolve_given_unclosed_brackets_does_not_group() {
    let paths = [
        "/movies/John Wick - Chapter 3 (2019)/John Wick - Chapter 3 (2019) [Version 1].mkv",
        "/movies/John Wick - Chapter 3 (2019)/John Wick - Chapter 3 (2019) [Version 2.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn empty_list() {
    let paths = [];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn resolve_given_underscore_separator_groups_versions() {
    let paths = [
        "/movies/Movie (2020)/Movie (2020)_4K.mkv",
        "/movies/Movie (2020)/Movie (2020)_1080p.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn resolve_given_dot_separator_groups_versions() {
    let paths = [
        "/movies/Movie (2020)/Movie (2020).UHD.mkv",
        "/movies/Movie (2020)/Movie (2020).1080p.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn multi_version_episode_in_own_folder() {
    let paths = [
        "/TV/Dexter/Dexter - S01E01/Dexter - S01E01 - 1080p.mkv",
        "/TV/Dexter/Dexter - S01E01/Dexter - S01E01 - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn multi_version_episode_mixed_season_folder() {
    let paths = [
        "/TV/Dexter/Season 1/Dexter - S01E01 - 1080p.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E01 - 720p.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E02.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E03 - 1080p.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E03 - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 3);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
    check_versions(&result[1], &paths, &[&[2]]);
    check_versions(&result[2], &paths, &[&[3], &[4]]);
}

#[test]
fn multi_version_episode_dont_collapse() {
    let paths = [
        "/TV/Dexter/Season 1/Dexter - S01E01.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E02.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E03.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E04.mkv",
        "/TV/Dexter/Season 1/Dexter - S01E05.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version_episode_with_version_suffix() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Aired.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Uncensored.mkv",
        "/TV/Show/Season 1/Show - S01E02 - Aired.mkv",
        "/TV/Show/Season 1/Show - S01E02 - Uncensored.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 2);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
    check_versions(&result[1], &paths, &[&[2], &[3]]);
}

#[test]
fn multi_version_episode_four_versions() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - VersionA.mkv",
        "/TV/Show/Season 1/Show - S01E01 - VersionB.mkv",
        "/TV/Show/Season 1/Show - S01E01 - VersionC.mkv",
        "/TV/Show/Season 1/Show - S01E01 - VersionD.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1], &[2], &[3]]);
}

#[test]
fn multi_version_episode_with_resolutions() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 2160p.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[1], &[2], &[0]]);
}

#[test]
fn multi_version_episode_different_seasons() {
    let paths = ["/TV/Show/Show - S01E01.mkv", "/TV/Show/Show - S02E01.mkv"];
    let result = tv(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version_episode_disabled_by_default() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version_episode_same_number_different_title() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Pilot.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Completely Different Title.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[1], &[0]]);
}

#[test]
fn multi_version_episode_with_title() {
    let paths = [
        "/TV/Show/Show - S01E01/Show - S01E01 - Episode Title - 1080p.mkv",
        "/TV/Show/Show - S01E01/Show - S01E01 - Episode Title - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn multi_version_episode_with_title_mixed_folder() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 1080p.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 720p.mkv",
        "/TV/Show/Season 1/Show - S01E02 - Second Episode - 1080p.mkv",
        "/TV/Show/Season 1/Show - S01E02 - Second Episode - 720p.mkv",
        "/TV/Show/Season 1/Show - S01E03 - Third Episode.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 3);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
    check_versions(&result[1], &paths, &[&[2], &[3]]);
    check_versions(&result[2], &paths, &[&[4]]);
}

#[test]
fn multi_version_episode_in_season_subfolder() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01/Show - S01E01 - 1080p.mkv",
        "/TV/Show/Season 1/Show - S01E01/Show - S01E01 - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
}

#[test]
fn multi_version_episode_with_title_and_version_suffix() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Pilot - Aired.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot - Uncensored.mkv",
        "/TV/Show/Season 1/Show - S01E02 - The Getaway - Aired.mkv",
        "/TV/Show/Season 1/Show - S01E02 - The Getaway - Uncensored.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 2);
    check_versions(&result[0], &paths, &[&[0], &[1]]);
    check_versions(&result[1], &paths, &[&[2], &[3]]);
}

#[test]
fn multi_version_episode_with_additional_parts_cd() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p cd1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p cd2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn multi_version_episode_with_additional_parts_dash_part() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p - part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p - part2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn multi_version_episode_with_additional_parts_pt() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p.pt1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p.pt2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn multi_version_episode_with_additional_parts_and_title() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 1080p part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 1080p part2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn multi_version_episode_with_additional_parts_and_title_dash_separator() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 1080p - part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 1080p - part2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot - 720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn multi_version_episode_with_additional_parts_and_multiple_episodes() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p cd1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p cd2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
        "/TV/Show/Season 1/Show - S01E02 - Other.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 2);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
    check_versions(&result[1], &paths, &[&[3]]);
}

#[test]
fn multi_version_episode_part_stack_alongside_single_file_resolutions() {
    let paths = [
        "/TV/Show/Season 1/S01E01 - 720p.mkv",
        "/TV/Show/Season 1/S01E01 - 1080p.mkv",
        "/TV/Show/Season 1/S01E01 - Part 1.mkv",
        "/TV/Show/Season 1/S01E01 - Part 2.mkv",
        "/TV/Show/Season 1/S01E01 - Part 3.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[2, 3, 4], &[1], &[0]]);
}

#[test]
fn multi_version_episode_two_part_stacks() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p - part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p - part2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p - part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p - part2.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2, 3]]);
}

#[test]
fn multi_version_episode_part_stack_with_trailer() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - 1080p part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 1080p part2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - 720p.mkv",
        "/TV/Show/Season 1/Show - S01E01-trailer.mp4",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 2);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
    check_versions(&result[1], &paths, &[&[3]]);
    assert_eq!(result[0].extra_type, None);
    assert_eq!(result[1].extra_type, Some(ExtraType::Trailer));
}

#[test]
fn movie_stacking_with_part_naming() {
    let paths = [
        "/movies/Movie/Movie part1.mkv",
        "/movies/Movie/Movie part2.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1]]);
}

#[test]
fn movie_stacking_with_dash_part_naming() {
    let paths = [
        "/movies/Movie/Movie - part1.mkv",
        "/movies/Movie/Movie - part2.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1]]);
}

#[test]
fn movie_stacking_with_pt_naming() {
    let paths = ["/movies/Movie/Movie.pt1.mkv", "/movies/Movie/Movie.pt2.mkv"];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1]]);
}

#[test]
fn movie_stacking_with_hyphen_no_spaces() {
    let paths = [
        "/movies/Movie/Movie-part1.mkv",
        "/movies/Movie/Movie-part2.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1]]);
}

#[test]
fn movie_stacking_with_hyphen_no_spaces_and_version() {
    let paths = [
        "/movies/Movie/Movie-1080p-part1.mkv",
        "/movies/Movie/Movie-1080p-part2.mkv",
        "/movies/Movie/Movie-720p.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn movie_multi_version_with_stacked_alternate() {
    let paths = [
        "/movies/Inception (2010)/Inception (2010).mkv",
        "/movies/Inception (2010)/Inception (2010) - 4k part1.mkv",
        "/movies/Inception (2010)/Inception (2010) - 4k part2.mkv",
    ];
    let result = video::resolve_list(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0], &[1, 2]]);
}

#[test]
fn episode_stacking_with_hyphen_no_spaces() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01-1080p-cd1.mkv",
        "/TV/Show/Season 1/Show - S01E01-1080p-cd2.mkv",
        "/TV/Show/Season 1/Show - S01E01-720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn episode_stacking_with_hyphen_no_spaces_and_title() {
    let paths = [
        "/TV/Show/Season 1/Show - S01E01 - Pilot-1080p-part1.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot-1080p-part2.mkv",
        "/TV/Show/Season 1/Show - S01E01 - Pilot-720p.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), 1);
    check_versions(&result[0], &paths, &[&[0, 1], &[2]]);
}

#[test]
fn multi_version_episode_absolute_numbering_with_number_in_series_title() {
    let paths = [
        "/anime/IS Infinite Stratos 2/IS Infinite Stratos 2 - 01 - The Memory of a Summer (b6f40849).mkv",
        "/anime/IS Infinite Stratos 2/IS Infinite Stratos 2 - 02 - Heart Pain Killer (d8c0896c).mkv",
        "/anime/IS Infinite Stratos 2/IS Infinite Stratos 2 - 03 - Translucent Chord (4ecce3dd).mkv",
        "/anime/IS Infinite Stratos 2/IS Infinite Stratos 2 - 04 - The Mysterious Lady (837a1909).mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}

#[test]
fn multi_version_episode_absolute_numbering_dont_collapse() {
    let paths = [
        "/anime/Bleach/Bleach - 001 - The Day I Became a Shinigami.mkv",
        "/anime/Bleach/Bleach - 002 - The Shinigami's Work.mkv",
        "/anime/Bleach/Bleach - 003 - The Older Brother's Wish.mkv",
    ];
    let result = tv(paths);
    assert_eq!(result.len(), paths.len());
    assert!(result.iter().all(|v| v.alternate_versions.is_empty()));
}
