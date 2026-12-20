// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
#[macro_use]
mod support;
use sable_naming::{clean_datetime, try_clean_string, tv::EpisodeExpression};

cases! {
    dates(path: &str, name: &str, year: Option<u16>) {
        assert_eq!(clean_datetime(path), (name, year));
    }
    case_01("The Wolf of Wall Street (2013).mkv", "The Wolf of Wall Street", Some(2013));
    case_02("The Wolf of Wall Street 2 (2013).mkv", "The Wolf of Wall Street 2", Some(2013));
    case_03("The Wolf of Wall Street - 2 (2013).mkv", "The Wolf of Wall Street - 2", Some(2013));
    case_04("The Wolf of Wall Street 2001 (2013).mkv", "The Wolf of Wall Street 2001", Some(2013));
    case_05("300 (2006).mkv", "300", Some(2006));
    case_06("d:/movies/300 (2006).mkv", "300", Some(2006));
    case_07("300 2 (2006).mkv", "300 2", Some(2006));
    case_08("300 - 2 (2006).mkv", "300 - 2", Some(2006));
    case_09("300 2001 (2006).mkv", "300 2001", Some(2006));
    case_10("curse.of.chucky.2013.stv.unrated.multi.1080p.bluray.x264-rough", "curse.of.chucky", Some(2013));
    case_11("curse.of.chucky.2013.stv.unrated.multi.2160p.bluray.x264-rough", "curse.of.chucky", Some(2013));
    case_12("/server/Movies/300 (2007)/300 (2006).bluray.disc", "300", Some(2006));
    case_13("Arrival.2016.2160p.Blu-Ray.HEVC.mkv", "Arrival", Some(2016));
    case_14("The Wolf of Wall Street (2013)", "The Wolf of Wall Street", Some(2013));
    case_15("The Wolf of Wall Street 2 (2013)", "The Wolf of Wall Street 2", Some(2013));
    case_16("The Wolf of Wall Street - 2 (2013)", "The Wolf of Wall Street - 2", Some(2013));
    case_17("The Wolf of Wall Street 2001 (2013)", "The Wolf of Wall Street 2001", Some(2013));
    case_18("300 (2006)", "300", Some(2006));
    case_19("d:/movies/300 (2006)", "300", Some(2006));
    case_20("300 2 (2006)", "300 2", Some(2006));
    case_21("300 - 2 (2006)", "300 - 2", Some(2006));
    case_22("300 2001 (2006)", "300 2001", Some(2006));
    case_23("/server/Movies/300 (2007)/300 (2006)", "300", Some(2006));
    case_24("/server/Movies/300 (2007)/300 (2006).mkv", "300", Some(2006));
    case_25("American.Psycho.mkv", "American.Psycho.mkv", None);
    case_26("American Psycho.mkv", "American Psycho.mkv", None);
    case_27("[rec].mkv", "[rec].mkv", None);
    case_28("St. Vincent (2014)", "St. Vincent", Some(2014));
    case_29("Super movie(2009).mp4", "Super movie", Some(2009));
    case_30("Drug War 2013.mp4", "Drug War", Some(2013));
    case_31("My Movie (1997) - GreatestReleaseGroup 2019.mp4", "My Movie", Some(1997));
    case_32("First Man 2018 1080p.mkv", "First Man", Some(2018));
    case_33("First Man (2018) 1080p.mkv", "First Man", Some(2018));
    case_34("Maximum Ride - 2016 - WEBDL-1080p - x264 AC3.mkv", "Maximum Ride", Some(2016));
    case_35("3.Days.to.Kill.2014.720p.BluRay.x264.YIFY.mkv", "3.Days.to.Kill", Some(2014));
    case_36("3 days to kill (2005).mkv", "3 days to kill", Some(2005));
    case_37("Rain Man 1988 REMASTERED 1080p BluRay x264 AAC - Ozlem.mp4", "Rain Man", Some(1988));
    case_38("My Movie 2013.12.09", "My Movie 2013.12.09", None);
    case_39("My Movie 2013-12-09", "My Movie 2013-12-09", None);
    case_40("My Movie 20131209", "My Movie 20131209", None);
    case_41("My Movie 2013-12-09 2013", "My Movie 2013-12-09", Some(2013));
    case_42("", "", None);
}

cases! {
    release_metadata(input: Option<&str>, expected: Option<&str>) {
        assert_eq!(input.and_then(try_clean_string), expected);
    }
    case_01(Some("Super movie 480p.mp4"), Some("Super movie"));
    case_02(Some("Super movie Multi.mp4"), Some("Super movie"));
    case_03(Some("Super movie 480p 2001.mp4"), Some("Super movie"));
    case_04(Some("Super movie [480p].mp4"), Some("Super movie"));
    case_05(Some("480 Super movie [tmdbid=12345].mp4"), Some("480 Super movie"));
    case_06(Some("Crouching.Tiger.Hidden.Dragon.4k.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_07(Some("Crouching.Tiger.Hidden.Dragon.UltraHD.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_08(Some("Crouching.Tiger.Hidden.Dragon.UHD.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_09(Some("Crouching.Tiger.Hidden.Dragon.HDR.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_10(Some("Crouching.Tiger.Hidden.Dragon.HDC.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_11(Some("Crouching.Tiger.Hidden.Dragon-HDC.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_12(Some("Crouching.Tiger.Hidden.Dragon.BDrip.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_13(Some("Crouching.Tiger.Hidden.Dragon.BDrip-HDC.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_14(Some("Crouching.Tiger.Hidden.Dragon.4K.UltraHD.HDR.BDrip-HDC.mkv"), Some("Crouching.Tiger.Hidden.Dragon"));
    case_15(Some("Last.Call.for.Nowhere.WEB-DL.1080p"), Some("Last.Call.for.Nowhere"));
    case_16(Some("[HorribleSubs] Made in Abyss - 13 [720p].mkv"), Some("Made in Abyss"));
    case_17(Some("[Tsundere] Kore wa Zombie Desu ka of the Dead [BDRip h264 1920x1080 FLAC]"), Some("Kore wa Zombie Desu ka of the Dead"));
    case_18(Some("[Erai-raws] Jujutsu Kaisen - 03 [720p][Multiple Subtitle].mkv"), Some("Jujutsu Kaisen"));
    case_19(Some("[OCN] 애타는 로맨스 720p-NEXT"), Some("애타는 로맨스"));
    case_20(Some("[tvN] 혼술남녀.E01-E16.720p-NEXT"), Some("혼술남녀"));
    case_21(Some("[tvN] 연애말고 결혼 E01~E16 END HDTV.H264.720p-WITH"), Some("연애말고 결혼"));
    case_22(Some("2026年01月10日23時00分00秒-[新]TRIGUN　STARGAZE[字].mp4"), Some("2026年01月10日23時00分00秒-[新]TRIGUN　STARGAZE"));
    case_23(None, None);
    case_24(Some(""), None);
    case_25(Some("Super movie(2009).mp4"), None);
    case_26(Some("[rec].mkv"), None);
    case_27(Some("American.Psycho.mkv"), None);
    case_28(Some("American Psycho.mkv"), None);
    case_29(Some("Run lola run (lola rennt) (2009).mp4"), None);
    case_30(Some("2026年01月05日00時55分00秒-[新]違国日記【ＡＮｉＭｉＤＮｉＧＨＴ！！！】＃１.mp4"), None);
}

#[test]
fn default_patterns_compile() {
    assert_eq!(clean_datetime("Movie (2025)").1, Some(2025));
    assert_eq!(try_clean_string("Movie.1080p"), Some("Movie"));
}

#[test]
fn episode_expression() {
    let mut expr = EpisodeExpression::new("").unwrap();
    assert!(!expr.optimistic);
    assert_eq!(expr.regex.as_str(), "");
    expr.optimistic = true;
    expr.regex = regex::Regex::new("test").unwrap();
    assert!(expr.optimistic);
    assert_eq!(expr.regex.as_str(), "test");
}
