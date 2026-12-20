// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
#[macro_use]
mod support;
use sable_naming::video::{self, ExtraType, VideoFile};

cases! {
    extra_folder(kind: ExtraType, dir: &str) {
        let (ext, other) = if kind == ExtraType::ThemeSong { ("mp3","mp3") } else { ("mp4","mkv") };
        for path in [format!("{dir}/300.{ext}"),format!("300/{dir}/something.{other}"),format!("/data/something/Movies/300/{dir}/whoknows.{ext}")] {
            assert_eq!(video::extra_type(&path,None), Some(kind));
        }
    }
    case_01(ExtraType::ThemeSong, "theme-music");
    case_02(ExtraType::BehindTheScenes, "behind the scenes");
    case_03(ExtraType::DeletedScene, "deleted scenes");
    case_04(ExtraType::Interview, "interviews");
    case_05(ExtraType::Scene, "scenes");
    case_06(ExtraType::Sample, "samples");
    case_07(ExtraType::Short, "shorts");
    case_08(ExtraType::Trailer, "trailers");
    case_09(ExtraType::Featurette, "featurettes");
    case_10(ExtraType::Clip, "clips");
    case_11(ExtraType::ThemeVideo, "backdrops");
    case_12(ExtraType::Unknown, "extra");
    case_13(ExtraType::Unknown, "extras");
    case_14(ExtraType::Unknown, "other");
}

cases! {
    non_extra_folder(dir: &str) {
        for path in [format!("{dir}/300.mp4"),format!("300/{dir}/something.mkv"),format!("/data/something/Movies/300/{dir}/whoknows.mp4"),format!("/data/something/Movies/{dir}/{dir}.mp4")] {
            assert_eq!(video::extra_type(&path,None), None);
        }
    }
    case_01("gibberish");
    case_02("not a scene");
    case_03("The Big Short");
}

cases! {
    library_root(kind: ExtraType, dir: &str) {
        let (ext, other) = if kind == ExtraType::ThemeSong { ("mp3","mp3") } else { ("mp4","mkv") };
        let root = format!("/data/something/{dir}");
        assert_eq!(video::extra_type(&format!("{root}/300.{ext}"), Some(&root)), None);
        assert_eq!(video::extra_type(&format!("{root}/300/{dir}/something.{other}"), Some(&root)), Some(kind));
    }
    case_01(ExtraType::ThemeSong, "theme-music");
    case_02(ExtraType::Trailer, "trailers");
    case_03(ExtraType::ThemeVideo, "backdrops");
    case_04(ExtraType::BehindTheScenes, "behind the scenes");
    case_05(ExtraType::DeletedScene, "deleted scenes");
    case_06(ExtraType::Interview, "interviews");
    case_07(ExtraType::Scene, "scenes");
    case_08(ExtraType::Sample, "samples");
    case_09(ExtraType::Short, "shorts");
    case_10(ExtraType::Featurette, "featurettes");
    case_11(ExtraType::Unknown, "extras");
    case_12(ExtraType::Unknown, "extra");
    case_13(ExtraType::Unknown, "other");
    case_14(ExtraType::Clip, "clips");
}

#[test]
fn kodi_extras() {
    assert_eq!(
        video::extra_type("trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(
        video::extra_type("300-trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(
        video::extra_type("300.trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(
        video::extra_type("300_trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(
        video::extra_type("300 - trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(
        video::extra_type("theme.mp3", None),
        Some(ExtraType::ThemeSong)
    );
}

#[test]
fn expanded_extras() {
    assert_eq!(
        video::extra_type("trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(
        video::extra_type("trailer2.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(video::extra_type("trailer.mp3", None), None);
    assert_eq!(
        video::extra_type("300-trailer.mp4", None),
        Some(ExtraType::Trailer)
    );
    assert_eq!(video::extra_type("stuff trailerthings.mkv", None), None);
    assert_eq!(
        video::extra_type("theme.mp3", None),
        Some(ExtraType::ThemeSong)
    );
    assert_eq!(video::extra_type("theme.mkv", None), None);
    assert_eq!(
        video::extra_type("300-scene.mp4", None),
        Some(ExtraType::Scene)
    );
    assert_eq!(
        video::extra_type("300-scene2.mp4", None),
        Some(ExtraType::Scene)
    );
    assert_eq!(
        video::extra_type("300-clip.mp4", None),
        Some(ExtraType::Clip)
    );
    assert_eq!(
        video::extra_type("300-deleted.mp4", None),
        Some(ExtraType::DeletedScene)
    );
    assert_eq!(
        video::extra_type("300-deletedscene.mp4", None),
        Some(ExtraType::DeletedScene)
    );
    assert_eq!(
        video::extra_type("300-interview.mp4", None),
        Some(ExtraType::Interview)
    );
    assert_eq!(
        video::extra_type("300-behindthescenes.mp4", None),
        Some(ExtraType::BehindTheScenes)
    );
    assert_eq!(
        video::extra_type("300-featurette.mp4", None),
        Some(ExtraType::Featurette)
    );
    assert_eq!(
        video::extra_type("300-short.mp4", None),
        Some(ExtraType::Short)
    );
    assert_eq!(
        video::extra_type("300-extra.mp4", None),
        Some(ExtraType::Unknown)
    );
    assert_eq!(
        video::extra_type("300-other.mp4", None),
        Some(ExtraType::Unknown)
    );
}

#[test]
fn sample() {
    assert_eq!(
        video::extra_type("sample.mp4", None),
        Some(ExtraType::Sample)
    );
    assert_eq!(
        video::extra_type("300-sample.mp4", None),
        Some(ExtraType::Sample)
    );
    assert_eq!(
        video::extra_type("300.sample.mp4", None),
        Some(ExtraType::Sample)
    );
    assert_eq!(
        video::extra_type("300_sample.mp4", None),
        Some(ExtraType::Sample)
    );
    assert_eq!(
        video::extra_type("300 - sample.mp4", None),
        Some(ExtraType::Sample)
    );
    assert_eq!(
        video::extra_type("sample1.mp4", None),
        Some(ExtraType::Sample)
    );
    assert_eq!(
        video::extra_type("Sample2.mkv", None),
        Some(ExtraType::Sample)
    );
}

#[test]
fn suffix_part_of_title() {
    assert_eq!(video::extra_type("I Live In A Trailer.mp4", None), None);
    assert_eq!(video::extra_type("The DNA Sample.mp4", None), None);
}

#[test]
fn extra_info_invalid_rule_type() {
    let rule = video::ExtraRule {
        kind: ExtraType::Unknown,
        regex: regex::Regex::new(r"([eE]x(tra)?\.\w+)").unwrap(),
    };
    assert_eq!(rule.classify("extra.mp4"), Some(ExtraType::Unknown));
}

#[test]
fn kodi_format3d() {
    assert_eq!(video::format_3d("Super movie.3d.mp4"), None);
    assert_eq!(video::format_3d("Super movie.3d.hsbs.mp4"), Some("hsbs"));
    assert_eq!(video::format_3d("Super movie.3d.sbs.mp4"), Some("sbs"));
    assert_eq!(video::format_3d("Super movie.3d.htab.mp4"), Some("htab"));
    assert_eq!(video::format_3d("Super movie.3d.tab.mp4"), Some("tab"));
    assert_eq!(video::format_3d("Super movie 3d hsbs.mp4"), Some("hsbs"));
}

#[test]
fn format3d_at_end_of_path() {
    assert_eq!(video::format_3d("Super movie (2009) 3d hsbs"), Some("hsbs"));
    assert_eq!(video::format_3d("Super movie (2009).3d.sbs"), Some("sbs"));
    assert_eq!(video::format_3d("Super movie (2009) 3d htab"), Some("htab"));
    assert_eq!(video::format_3d("Super movie (2009).hsbs"), Some("hsbs"));
    assert_eq!(video::format_3d("Super movie (2009) 3d"), None);
}

#[test]
fn resolve_directory3d() {
    assert_eq!(
        video::resolve_directory("/movies/Oblivion (2013) 3d hsbs")
            .unwrap()
            .format_3d,
        Some("hsbs")
    );
}

#[test]
fn format3d_name() {
    let v =
        video::resolve("C:/Users/media/Desktop/Video Test/Movies/Oblivion/Oblivion.3d.hsbs.mkv")
            .unwrap();
    assert_eq!((v.format_3d, v.name), (Some("hsbs"), "Oblivion"));
}

#[test]
fn expanded_format3d() {
    assert_eq!(video::format_3d("Super movie.3d.mp4"), None);
    assert_eq!(video::format_3d("Super movie.3d.hsbs.mp4"), Some("hsbs"));
    assert_eq!(video::format_3d("Super movie.3d.sbs.mp4"), Some("sbs"));
    assert_eq!(video::format_3d("Super movie.3d.htab.mp4"), Some("htab"));
    assert_eq!(video::format_3d("Super movie.3d.tab.mp4"), Some("tab"));
    assert_eq!(video::format_3d("Super movie.hsbs.mp4"), Some("hsbs"));
    assert_eq!(video::format_3d("Super movie.sbs.mp4"), Some("sbs"));
    assert_eq!(video::format_3d("Super movie.htab.mp4"), Some("htab"));
    assert_eq!(video::format_3d("Super movie.tab.mp4"), Some("tab"));
    assert_eq!(video::format_3d("Super movie.sbs3d.mp4"), Some("sbs3d"));
    assert_eq!(video::format_3d("Super movie.3d.mvc.mp4"), Some("mvc"));
    assert_eq!(video::format_3d("Super movie [3d].mp4"), None);
    assert_eq!(video::format_3d("Super movie [hsbs].mp4"), Some("hsbs"));
    assert_eq!(video::format_3d("Super movie [fsbs].mp4"), Some("fsbs"));
    assert_eq!(video::format_3d("Super movie [ftab].mp4"), Some("ftab"));
    assert_eq!(video::format_3d("Super movie [htab].mp4"), Some("htab"));
    assert_eq!(video::format_3d("Super movie [sbs3d].mp4"), Some("sbs3d"));
}

#[test]
fn stubs() {
    assert_eq!(video::stub_type("video.mkv"), None);
    assert!(!video::is_stub("video.mkv"));
    assert_eq!(video::stub_type("video.disc"), None);
    assert!(video::is_stub("video.disc"));
    assert_eq!(video::stub_type("video.dvd.disc"), Some("dvd"));
    assert!(video::is_stub("video.dvd.disc"));
    assert_eq!(video::stub_type("video.hddvd.disc"), Some("hddvd"));
    assert!(video::is_stub("video.hddvd.disc"));
    assert_eq!(video::stub_type("video.bluray.disc"), Some("bluray"));
    assert!(video::is_stub("video.bluray.disc"));
    assert_eq!(video::stub_type("video.brrip.disc"), Some("bluray"));
    assert!(video::is_stub("video.brrip.disc"));
    assert_eq!(video::stub_type("video.bd25.disc"), Some("bluray"));
    assert!(video::is_stub("video.bd25.disc"));
    assert_eq!(video::stub_type("video.bd50.disc"), Some("bluray"));
    assert!(video::is_stub("video.bd50.disc"));
    assert_eq!(video::stub_type("video.vhs.disc"), Some("vhs"));
    assert!(video::is_stub("video.vhs.disc"));
    assert_eq!(video::stub_type("video.hdtv.disc"), Some("tv"));
    assert!(video::is_stub("video.hdtv.disc"));
    assert_eq!(video::stub_type("video.pdtv.disc"), Some("tv"));
    assert!(video::is_stub("video.pdtv.disc"));
    assert_eq!(video::stub_type("video.dsr.disc"), Some("tv"));
    assert!(video::is_stub("video.dsr.disc"));
    assert_eq!(video::stub_type(""), None);
    assert!(!video::is_stub(""));
}

#[test]
fn stub_name() {
    assert_eq!(
        video::resolve("C:/Users/media/Desktop/Video Test/Movies/Oblivion/Oblivion.dvd.disc")
            .unwrap()
            .name,
        "Oblivion"
    );
}

cases! {
    resolve_file(path: &str, container: &str, name: &str, year: Option<u16>, extra_type: Option<ExtraType>, format_3d: Option<&'static str>, stub_type: Option<&'static str>) {
        let v = video::resolve(path).unwrap();
        assert_eq!(v.file_name(), path.rsplit('/').next().unwrap().rsplit_once('.').unwrap().0);
        assert_eq!(v, VideoFile {path, container:Some(container), name, year, extra_type, format_3d, is_stub:stub_type.is_some(), stub_type, is_directory:false});
    }
    case_01("/server/Movies/7 Psychos.mkv/7 Psychos.mkv", "mkv", "7 Psychos", None, None, None, None);
    case_02("/server/Movies/3 days to kill (2005)/3 days to kill (2005).mkv", "mkv", "3 days to kill", Some(2005), None, None, None);
    case_03("/server/Movies/American Psycho/American.Psycho.mkv", "mkv", "American.Psycho", None, None, None, None);
    case_04("/server/Movies/brave (2007)/brave (2006).3d.sbs.mkv", "mkv", "brave", Some(2006), None, Some("sbs"), None);
    case_05("/server/Movies/300 (2007)/300 (2006).3d1.sbas.mkv", "mkv", "300", Some(2006), None, None, None);
    case_06("/server/Movies/300 (2007)/300 (2006).3d.sbs.mkv", "mkv", "300", Some(2006), None, Some("sbs"), None);
    case_07("/server/Movies/brave (2007)/brave (2006)-trailer.bluray.disc", "disc", "brave", Some(2006), None, None, Some("bluray"));
    case_08("/server/Movies/300 (2007)/300 (2006)-trailer.bluray.disc", "disc", "300", Some(2006), None, None, Some("bluray"));
    case_09("/server/Movies/Brave (2007)/Brave (2006).bluray.disc", "disc", "Brave", Some(2006), None, None, Some("bluray"));
    case_10("/server/Movies/300 (2007)/300 (2006).bluray.disc", "disc", "300", Some(2006), None, None, Some("bluray"));
    case_11("/server/Movies/300 (2007)/300 (2006)-trailer.mkv", "mkv", "300", Some(2006), Some(ExtraType::Trailer), None, None);
    case_12("/server/Movies/Brave (2007)/Brave (2006)-trailer.mkv", "mkv", "Brave", Some(2006), Some(ExtraType::Trailer), None, None);
    case_13("/server/Movies/300 (2007)/300 (2006).mkv", "mkv", "300", Some(2006), None, None, None);
    case_14("/server/Movies/Bad Boys (1995)/Bad Boys (1995).mkv", "mkv", "Bad Boys", Some(1995), None, None, None);
    case_15("/server/Movies/Brave (2007)/Brave (2006).mkv", "mkv", "Brave", Some(2006), None, None, None);
    case_16("/server/Movies/Rain Man 1988 REMASTERED 1080p BluRay x264 AAC - JEFF/Rain Man 1988 REMASTERED 1080p BluRay x264 AAC - JEFF.mp4", "mp4", "Rain Man", Some(1988), None, None, None);
}

#[test]
fn empty_path() {
    assert!(video::resolve("").is_none());
}

#[test]
fn directories() {
    for path in ["/Server/Iron Man", "Batman"] {
        let dir = video::resolve_directory(path).unwrap();
        assert!(dir.is_directory);
        assert_eq!(dir.container, None);
    }
    assert!(video::resolve_directory("").is_none());
}
