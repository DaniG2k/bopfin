// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
#[macro_use]
mod support;
use chrono::NaiveDate;
use sable_naming::tv::{self, SeriesStatus};

cases! {
    absolute_number(path: &str, expected: u16) {
        assert_eq!(tv::parse_path(path, false, true).unwrap().episode, Some(expected));
    }
    case_01("The Simpsons/12.avi", 12);
    case_02("The Simpsons/The Simpsons 12.avi", 12);
    case_03("The Simpsons/The Simpsons 82.avi", 82);
    case_04("The Simpsons/The Simpsons 112.avi", 112);
    case_05("The Simpsons/Foo_ep_02.avi", 2);
    case_06("The Simpsons/The Simpsons 889.avi", 889);
    case_07("The Simpsons/The Simpsons 101.avi", 101);
}

cases! {
    daily(path: &str, name: &str, year: i32, month: u32, day: u32) {
        let e = tv::resolve(path).unwrap();
        assert_eq!(e.series_name, name);
        assert_eq!(e.date, NaiveDate::from_ymd_opt(year, month, day));
        assert_eq!((e.season, e.episode), (None, None));
    }
    case_01("/server/anything_1996.11.14.mp4", "anything", 1996, 11, 14);
    case_02("/server/anything_1996-11-14.mp4", "anything", 1996, 11, 14);
    case_03("/server/james.corden.2017.04.20.anne.hathaway.720p.hdtv.x264-crooks.mkv", "james.corden", 2017, 4, 20);
    case_04("/server/ABC News 2018_03_24_19_00_00.mkv", "ABC News", 2018, 3, 24);
    case_05("/server/Jeopardy 2023 07 14 HDTV x264 AC3.mkv", "Jeopardy", 2023, 7, 14);
}

cases! {
    episode_number(path: &str, expected: u16) {
        assert_eq!(tv::parse_episode(path).unwrap().episode, Some(expected));
    }
    case_01("Season 21/One Piece 1001", 1001);
    case_02("Watchmen (2019)/Watchmen 1x03 [WEBDL-720p][EAC3 5.1][h264][-TBS] - She Was Killed by Space Junk.mkv", 3);
    case_03("The Daily Show/The Daily Show 25x22 - [WEBDL-720p][AAC 2.0][x264] Noah Baumbach-TBS.mkv", 22);
    case_04("Castle Rock 2x01 Que el rio siga su curso [WEB-DL HULU 1080p h264 Dual DD5.1 Subs].mkv", 1);
    case_05("After Life 1x06 Episodio 6 [WEB-DL NF 1080p h264 Dual DD 5.1 Sub].mkv", 6);
    case_06("Season 02/S02E03 blah.avi", 3);
    case_07("Season 2/02x03 - 02x04 - 02x15 - Ep Name.mp4", 3);
    case_08("Season 02/02x03 - x04 - x15 - Ep Name.mp4", 3);
    case_09("Season 1/01x02 blah.avi", 2);
    case_10("Season 1/S01x02 blah.avi", 2);
    case_11("Season 1/S01E02 blah.avi", 2);
    case_12("Season 2/Elementary - 02x03-04-15 - Ep Name.mp4", 3);
    case_13("Season 1/S01xE02 blah.avi", 2);
    case_14("Season 1/seriesname S01E02 blah.avi", 2);
    case_15("Season 2/Episode - 16.avi", 16);
    case_16("Season 2/Episode 16.avi", 16);
    case_17("Season 2/Episode 16 - Some Title.avi", 16);
    case_18("Season 2/16 Some Title.avi", 16);
    case_19("Season 2/16 - 12 Some Title.avi", 16);
    case_20("Season 2/7 - 12 Angry Men.avi", 7);
    case_21("Season 1/seriesname 01x02 blah.avi", 2);
    case_22("Season 25/The Simpsons.S25E09.Steal this episode.mp4", 9);
    case_23("Season 1/seriesname S01x02 blah.avi", 2);
    case_24("Season 2/Elementary - 02x03 - 02x04 - 02x15 - Ep Name.mp4", 3);
    case_25("Season 1/seriesname S01xE02 blah.avi", 2);
    case_26("Season 02/Elementary - 02x03 - x04 - x15 - Ep Name.mp4", 3);
    case_27("Season 02/Elementary - 02x03x04x15 - Ep Name.mp4", 3);
    case_28("Season 2/02x03-04-15 - Ep Name.mp4", 3);
    case_29("Season 02/02x03-E15 - Ep Name.mp4", 3);
    case_30("Season 02/Elementary - 02x03-E15 - Ep Name.mp4", 3);
    case_31("Season 1/Elementary - S01E23-E24-E26 - The Woman.mp4", 23);
    case_32("Season 2009/S2009E23-E24-E26 - The Woman.mp4", 23);
    case_33("Season 2009/2009x02 blah.avi", 2);
    case_34("Season 2009/S2009x02 blah.avi", 2);
    case_35("Season 2009/S2009E02 blah.avi", 2);
    case_36("Season 2009/seriesname 2009x02 blah.avi", 2);
    case_37("Season 2009/Elementary - 2009x03x04x15 - Ep Name.mp4", 3);
    case_38("Season 2009/2009x03x04x15 - Ep Name.mp4", 3);
    case_39("Season 2009/Elementary - 2009x03-E15 - Ep Name.mp4", 3);
    case_40("Season 2009/S2009xE02 blah.avi", 2);
    case_41("Season 2009/Elementary - S2009E23-E24-E26 - The Woman.mp4", 23);
    case_42("Season 2009/seriesname S2009xE02 blah.avi", 2);
    case_43("Season 2009/2009x03-E15 - Ep Name.mp4", 3);
    case_44("Season 2009/seriesname S2009E02 blah.avi", 2);
    case_45("Season 2009/2009x03 - 2009x04 - 2009x15 - Ep Name.mp4", 3);
    case_46("Season 2009/2009x03 - x04 - x15 - Ep Name.mp4", 3);
    case_47("Season 2009/seriesname S2009x02 blah.avi", 2);
    case_48("Season 2009/Elementary - 2009x03 - 2009x04 - 2009x15 - Ep Name.mp4", 3);
    case_49("Season 2009/Elementary - 2009x03-04-15 - Ep Name.mp4", 3);
    case_50("Season 2009/2009x03-04-15 - Ep Name.mp4", 3);
    case_51("Season 2009/Elementary - 2009x03 - x04 - x15 - Ep Name.mp4", 3);
    case_52("Season 1/02 - blah-02 a.avi", 2);
    case_53("Season 1/02 - blah.avi", 2);
    case_54("Season 2/02 - blah 14 blah.avi", 2);
    case_55("Season 2/02.avi", 2);
    case_56("Season 2/2. Infestation.avi", 2);
    case_57("The Wonder Years/The.Wonder.Years.S04.PDTV.x264-JCH/The Wonder Years s04e07 Christmas Party NTSC PDTV.avi", 7);
    case_58("Running Man/Running Man S2017E368.mkv", 368);
    case_59("Season 2/[HorribleSubs] Hunter X Hunter - 136 [720p].mkv", 136);
    case_60("Log Horizon 2/[HorribleSubs] Log Horizon 2 - 03 [720p].mkv", 3);
    case_61("Season 1/seriesname 05.mkv", 5);
    case_62("[BBT-RMX] Ranma ½ - 154 [50AC421A].mkv", 154);
    case_63("Season 2/Episode 21 - 94 Meetings.mp4", 21);
    case_64("/The.Legend.of.Condor.Heroes.2017.V2.web-dl.1080p.h264.aac-hdctv/The.Legend.of.Condor.Heroes.2017.E07.V2.web-dl.1080p.h264.aac-hdctv.mkv", 7);
    case_65("Season 3/The Series Season 3 Episode 9 - The title.avi", 9);
    case_66("Season 3/The Series S3 E9 - The title.avi", 9);
    case_67("Season 3/S003 E009.avi", 9);
    case_68("Season 3/Season 3 Episode 9.avi", 9);
    case_69("[VCB-Studio] Re Zero kara Hajimeru Isekai Seikatsu [21][Ma10p_1080p][x265_flac].mkv", 21);
    case_70("[CASO&Sumisora][Oda_Nobuna_no_Yabou][04][BDRIP][1920x1080][x264_AAC][7620E503].mp4", 4);
    case_71("Case Closed (1996-2007)/Case Closed - 317.mkv", 317);
    case_72("Season 2/Hunter X Hunter - 101.mkv", 101);
    case_73("Season 1/Show Name - 1234 [720p].mkv", 1234);
}

cases! {
    without_season(expected: u16, path: &str) {
        assert_eq!(tv::resolve(path).unwrap().episode, Some(expected));
    }
    case_01(8, "The Simpsons/The Simpsons.S25E08.Steal this episode.mp4");
    case_02(2, "The Simpsons/The Simpsons - 02 - Ep Name.avi");
    case_03(2, "The Simpsons/02.avi");
    case_04(2, "The Simpsons/02 - Ep Name.avi");
    case_05(2, "The Simpsons/02-Ep Name.avi");
    case_06(2, "The Simpsons/02.EpName.avi");
    case_07(2, "The Simpsons/The Simpsons - 02.avi");
    case_08(2, "The Simpsons/The Simpsons - 02 Ep Name.avi");
    case_09(7, "GJ Club (2013)/GJ Club - 07.mkv");
    case_10(317, "Case Closed (1996-2007)/Case Closed - 317.mkv");
}

cases! {
    episode_path(path: &str, directory: bool, name: &str, season: u16, episode: u16) {
        let e = tv::parse_path(path, directory, false).unwrap();
        assert_eq!(e.series_name, name);
        assert_eq!((e.season, e.episode), (Some(season), Some(episode)));
    }
    case_01("/media/Foo/Foo-S01E01", true, "Foo", 1, 1);
    case_02("/media/Foo - S04E011", true, "Foo", 4, 11);
    case_03("/media/Foo/Foo s01x01", true, "Foo", 1, 1);
    case_04("/media/Foo (2019)/Season 4/Foo (2019).S04E03", true, "Foo (2019)", 4, 3);
    case_05("D:\\media\\Foo\\Foo-S01E01", true, "Foo", 1, 1);
    case_06("D:\\media\\Foo - S04E011", true, "Foo", 4, 11);
    case_07("D:\\media\\Foo\\Foo s01x01", true, "Foo", 1, 1);
    case_08("D:\\media\\Foo (2019)\\Season 4\\Foo (2019).S04E03", true, "Foo (2019)", 4, 3);
    case_09("/Season 2/Elementary - 02x03-04-15 - Ep Name.mp4", false, "Elementary", 2, 3);
    case_10("/Season 1/seriesname S01E02 blah.avi", false, "seriesname", 1, 2);
    case_11("/Running Man/Running Man S2017E368.mkv", false, "Running Man", 2017, 368);
    case_12("/Season 1/seriesname 01x02 blah.avi", false, "seriesname", 1, 2);
    case_13("/Season 25/The Simpsons.S25E09.Steal this episode.mp4", false, "The Simpsons", 25, 9);
    case_14("/Season 1/seriesname S01x02 blah.avi", false, "seriesname", 1, 2);
    case_15("/Season 2/Elementary - 02x03 - 02x04 - 02x15 - Ep Name.mp4", false, "Elementary", 2, 3);
    case_16("/Season 1/seriesname S01xE02 blah.avi", false, "seriesname", 1, 2);
    case_17("/Season 02/Elementary - 02x03 - x04 - x15 - Ep Name.mp4", false, "Elementary", 2, 3);
    case_18("/Season 02/Elementary - 02x03x04x15 - Ep Name.mp4", false, "Elementary", 2, 3);
    case_19("/Season 02/Elementary - 02x03-E15 - Ep Name.mp4", false, "Elementary", 2, 3);
    case_20("/Season 1/Elementary - S01E23-E24-E26 - The Woman.mp4", false, "Elementary", 1, 23);
    case_21("/The Wonder Years/The.Wonder.Years.S04.PDTV.x264-JCH/The Wonder Years s04e07 Christmas Party NTSC PDTV.avi", false, "The Wonder Years", 4, 7);
    case_22("/The.Sopranos/Season 3/The Sopranos Season 3 Episode 09 - The Telltale Moozadell.avi", false, "The Sopranos", 3, 9);
}

cases! {
    multi_episode(path: &str, expected: Option<u16>) {
        assert_eq!(tv::parse_episode(path).unwrap().ending_episode, expected);
    }
    case_01("Season 1/4x01 – 20 Hours in America (1).mkv", None);
    case_02("Season 1/01x02 blah.avi", None);
    case_03("Season 1/S01x02 blah.avi", None);
    case_04("Season 1/S01E02 blah.avi", None);
    case_05("Season 1/S01xE02 blah.avi", None);
    case_06("Season 1/seriesname 01x02 blah.avi", None);
    case_07("Season 1/seriesname S01x02 blah.avi", None);
    case_08("Season 1/seriesname S01E02 blah.avi", None);
    case_09("Season 1/seriesname S01xE02 blah.avi", None);
    case_10("Season 2/02x03 - 04 Ep Name.mp4", None);
    case_11("Season 2/My show name 02x03 - 04 Ep Name.mp4", None);
    case_12("Season 2/Elementary - 02x03 - 02x04 - 02x15 - Ep Name.mp4", Some(15));
    case_13("Season 2/02x03 - 02x04 - 02x15 - Ep Name.mp4", Some(15));
    case_14("Season 2/02x03-04-15 - Ep Name.mp4", Some(15));
    case_15("Season 2/Elementary - 02x03-04-15 - Ep Name.mp4", Some(15));
    case_16("Season 02/02x03-E15 - Ep Name.mp4", Some(15));
    case_17("Season 02/Elementary - 02x03-E15 - Ep Name.mp4", Some(15));
    case_18("Season 02/02x03 - x04 - x15 - Ep Name.mp4", Some(15));
    case_19("Season 02/Elementary - 02x03 - x04 - x15 - Ep Name.mp4", Some(15));
    case_20("Season 02/02x03x04x15 - Ep Name.mp4", Some(15));
    case_21("Season 02/Elementary - 02x03x04x15 - Ep Name.mp4", Some(15));
    case_22("Season 1/Elementary - S01E23-E24-E26 - The Woman.mp4", Some(26));
    case_23("Season 1/S01E23-E24-E26 - The Woman.mp4", Some(26));
    case_24("Season 2009/2009x02 blah.avi", None);
    case_25("Season 2009/S2009x02 blah.avi", None);
    case_26("Season 2009/S2009E02 blah.avi", None);
    case_27("Season 2009/S2009xE02 blah.avi", None);
    case_28("Season 2009/seriesname 2009x02 blah.avi", None);
    case_29("Season 2009/seriesname S2009x02 blah.avi", None);
    case_30("Season 2009/seriesname S2009E02 blah.avi", None);
    case_31("Season 2009/seriesname S2009xE02 blah.avi", None);
    case_32("Season 2009/Elementary - 2009x03 - 2009x04 - 2009x15 - Ep Name.mp4", Some(15));
    case_33("Season 2009/2009x03 - 2009x04 - 2009x15 - Ep Name.mp4", Some(15));
    case_34("Season 2009/2009x03-04-15 - Ep Name.mp4", Some(15));
    case_35("Season 2009/Elementary - 2009x03-04-15 - Ep Name.mp4", Some(15));
    case_36("Season 2009/2009x03-E15 - Ep Name.mp4", Some(15));
    case_37("Season 2009/Elementary - 2009x03-E15 - Ep Name.mp4", Some(15));
    case_38("Season 2009/2009x03 - x04 - x15 - Ep Name.mp4", Some(15));
    case_39("Season 2009/Elementary - 2009x03 - x04 - x15 - Ep Name.mp4", Some(15));
    case_40("Season 2009/2009x03x04x15 - Ep Name.mp4", Some(15));
    case_41("Season 2009/Elementary - 2009x03x04x15 - Ep Name.mp4", Some(15));
    case_42("Season 2009/Elementary - S2009E23-E24-E26 - The Woman.mp4", Some(26));
    case_43("Season 2009/S2009E23-E24-E26 - The Woman.mp4", Some(26));
    case_44("Season 1/02 - blah.avi", None);
    case_45("Season 2/02 - blah 14 blah.avi", None);
    case_46("Season 1/02 - blah-02 a.avi", None);
    case_47("Season 2/02.avi", None);
    case_48("Season 1/02-03 - blah.avi", Some(3));
    case_49("Season 2/02-04 - blah 14 blah.avi", Some(4));
    case_50("Season 1/02-05 - blah-02 a.avi", Some(5));
    case_51("Season 2/02-04.avi", Some(4));
    case_52("Season 2 /[HorribleSubs] Hunter X Hunter - 136[720p].mkv", None);
    case_53("Season 1/series-s09e14-1080p.mkv", None);
    case_54("Season 1/series-s09e14-720p.mkv", None);
    case_55("Season 1/series-s09e14-720i.mkv", None);
    case_56("Season 1/MOONLIGHTING_s01e01-e04.mkv", Some(4));
    case_57("Season 1/MOONLIGHTING_s01e01-e04", Some(4));
    case_58("Season 1/S01E01 The 6-10 to Lubbock [WEBRip-1080p][AV1 Opus].mkv", None);
    case_59("Season 5/S05E23 11-59 [HDTV-1080p][x265 AC3].mkv", None);
    case_60("Season 5/S05E23 11-59 [HDTV-1080p][HEVC AC3].mkv", None);
    case_61("Season 1/S01E01 1-23-45 [Bluray-1080p][AV1 Opus].mkv", None);
    case_62("Season 03/Star Trek Enterprise (2001) - S03E21 - E2 (1080p BluRay x265).mkv", None);
    case_63("Season 02/Series Name (2001) - S02E10 - E5 [WEBRip-1080p].mkv", None);
}

cases! {
    season_number(path: &str, expected: Option<u16>) {
        assert_eq!(tv::resolve(path).unwrap().season, expected);
    }
    case_01("The Daily Show/The Daily Show 25x22 - [WEBDL-720p][AAC 2.0][x264] Noah Baumbach-TBS.mkv", Some(25));
    case_02("/Show/Season 02/S02E03 blah.avi", Some(2));
    case_03("Season 1/seriesname S01x02 blah.avi", Some(1));
    case_04("Season 1/S01x02 blah.avi", Some(1));
    case_05("Season 1/seriesname S01xE02 blah.avi", Some(1));
    case_06("Season 1/01x02 blah.avi", Some(1));
    case_07("Season 1/S01E02 blah.avi", Some(1));
    case_08("Season 1/S01xE02 blah.avi", Some(1));
    case_09("Season 1/seriesname 01x02 blah.avi", Some(1));
    case_10("Season 1/seriesname S01E02 blah.avi", Some(1));
    case_11("Season 2/Elementary - 02x03 - 02x04 - 02x15 - Ep Name.mp4", Some(2));
    case_12("Season 2/02x03 - 02x04 - 02x15 - Ep Name.mp4", Some(2));
    case_13("Season 2/02x03-04-15 - Ep Name.mp4", Some(2));
    case_14("Season 2/Elementary - 02x03-04-15 - Ep Name.mp4", Some(2));
    case_15("Season 02/02x03-E15 - Ep Name.mp4", Some(2));
    case_16("Season 02/Elementary - 02x03-E15 - Ep Name.mp4", Some(2));
    case_17("Season 02/02x03 - x04 - x15 - Ep Name.mp4", Some(2));
    case_18("Season 02/Elementary - 02x03 - x04 - x15 - Ep Name.mp4", Some(2));
    case_19("Season 02/02x03x04x15 - Ep Name.mp4", Some(2));
    case_20("Season 02/Elementary - 02x03x04x15 - Ep Name.mp4", Some(2));
    case_21("Season 1/Elementary - S01E23-E24-E26 - The Woman.mp4", Some(1));
    case_22("Season 1/S01E23-E24-E26 - The Woman.mp4", Some(1));
    case_23("Season 25/The Simpsons.S25E09.Steal this episode.mp4", Some(25));
    case_24("The Simpsons/The Simpsons.S25E09.Steal this episode.mp4", Some(25));
    case_25("2016/Season s2016e1.mp4", Some(2016));
    case_26("2016/Season 2016x1.mp4", Some(2016));
    case_27("Season 2009/2009x02 blah.avi", Some(2009));
    case_28("Season 2009/S2009x02 blah.avi", Some(2009));
    case_29("Season 2009/S2009E02 blah.avi", Some(2009));
    case_30("Season 2009/S2009xE02 blah.avi", Some(2009));
    case_31("Season 2009/seriesname 2009x02 blah.avi", Some(2009));
    case_32("Season 2009/seriesname S2009x02 blah.avi", Some(2009));
    case_33("Season 2009/seriesname S2009E02 blah.avi", Some(2009));
    case_34("Season 2009/Elementary - 2009x03 - 2009x04 - 2009x15 - Ep Name.mp4", Some(2009));
    case_35("Season 2009/2009x03 - 2009x04 - 2009x15 - Ep Name.mp4", Some(2009));
    case_36("Season 2009/2009x03-04-15 - Ep Name.mp4", Some(2009));
    case_37("Season 2009/Elementary - 2009x03 - x04 - x15 - Ep Name.mp4", Some(2009));
    case_38("Season 2009/2009x03x04x15 - Ep Name.mp4", Some(2009));
    case_39("Season 2009/Elementary - 2009x03x04x15 - Ep Name.mp4", Some(2009));
    case_40("Season 2009/Elementary - S2009E23-E24-E26 - The Woman.mp4", Some(2009));
    case_41("Season 2009/S2009E23-E24-E26 - The Woman.mp4", Some(2009));
    case_42("Series/1-12 - The Woman.mp4", Some(1));
    case_43("Running Man/Running Man S2017E368.mkv", Some(2017));
    case_44("Case Closed (1996-2007)/Case Closed - 317.mkv", None);
}

cases! {
    season_directory(path: &str, parent: &str, expected: Option<u16>, folder: bool) {
        let season = tv::parse_season(path, parent, false);
        assert_eq!(season, expected);
        assert_eq!(season.is_some(), folder);
    }
    case_01("/Drive/Season 1", "/Drive", Some(1), true);
    case_02("/Drive/SEASON 1", "/Drive", Some(1), true);
    case_03("/Drive/Staffel 1", "/Drive", Some(1), true);
    case_04("/Drive/STAFFEL 1", "/Drive", Some(1), true);
    case_05("/Drive/Stagione 1", "/Drive", Some(1), true);
    case_06("/Drive/STAGIONE 1", "/Drive", Some(1), true);
    case_07("/Drive/sæson 1", "/Drive", Some(1), true);
    case_08("/Drive/SÆSON 1", "/Drive", Some(1), true);
    case_09("/Drive/Temporada 1", "/Drive", Some(1), true);
    case_10("/Drive/TEMPORADA 1", "/Drive", Some(1), true);
    case_11("/Drive/series 1", "/Drive", Some(1), true);
    case_12("/Drive/SERIES 1", "/Drive", Some(1), true);
    case_13("/Drive/Kausi 1", "/Drive", Some(1), true);
    case_14("/Drive/KAUSI 1", "/Drive", Some(1), true);
    case_15("/Drive/Säsong 1", "/Drive", Some(1), true);
    case_16("/Drive/SÄSONG 1", "/Drive", Some(1), true);
    case_17("/Drive/Seizoen 1", "/Drive", Some(1), true);
    case_18("/Drive/SEIZOEN 1", "/Drive", Some(1), true);
    case_19("/Drive/Seasong 1", "/Drive", Some(1), true);
    case_20("/Drive/SEASONG 1", "/Drive", Some(1), true);
    case_21("/Drive/Sezon 1", "/Drive", Some(1), true);
    case_22("/Drive/SEZON 1", "/Drive", Some(1), true);
    case_23("/Drive/sezona 1", "/Drive", Some(1), true);
    case_24("/Drive/SEZONA 1", "/Drive", Some(1), true);
    case_25("/Drive/sezóna 1", "/Drive", Some(1), true);
    case_26("/Drive/SEZÓNA 1", "/Drive", Some(1), true);
    case_27("/Drive/Sezonul 1", "/Drive", Some(1), true);
    case_28("/Drive/SEZONUL 1", "/Drive", Some(1), true);
    case_29("/Drive/시즌 1", "/Drive", Some(1), true);
    case_30("/Drive/シーズン 1", "/Drive", Some(1), true);
    case_31("/Drive/сезон 1", "/Drive", Some(1), true);
    case_32("/Drive/Сезон 1", "/Drive", Some(1), true);
    case_33("/Drive/СЕЗОН 1", "/Drive", Some(1), true);
    case_34("/Drive/Season 10", "/Drive", Some(10), true);
    case_35("/Drive/Season 100", "/Drive", Some(100), true);
    case_36("/Drive/s1", "/Drive", Some(1), true);
    case_37("/Drive/S1", "/Drive", Some(1), true);
    case_38("/Drive/Season 2", "/Drive", Some(2), true);
    case_39("/Drive/Season 02", "/Drive", Some(2), true);
    case_40("/Drive/Seinfeld/S02", "/Seinfeld", Some(2), true);
    case_41("/Drive/Seinfeld/2", "/Seinfeld", Some(2), true);
    case_42("/Drive/Seinfeld Season 2", "/Drive", None, false);
    case_43("/Drive/Season 2009", "/Drive", Some(2009), true);
    case_44("/Drive/Season1", "/Drive", Some(1), true);
    case_45("The Wonder Years/The.Wonder.Years.S04.PDTV.x264-JCH", "/The Wonder Years", Some(4), true);
    case_46("/Drive/Season 7 (2016)", "/Drive", Some(7), true);
    case_47("/Drive/Staffel 7 (2016)", "/Drive", Some(7), true);
    case_48("/Drive/Stagione 7 (2016)", "/Drive", Some(7), true);
    case_49("/Drive/Stargate SG-1/Season 1", "/Drive/Stargate SG-1", Some(1), true);
    case_50("/Drive/Stargate SG-1/Stargate SG-1 Season 1", "/Drive/Stargate SG-1", Some(1), true);
    case_51("/Drive/Season (8)", "/Drive", None, false);
    case_52("/Drive/3.Staffel", "/Drive", Some(3), true);
    case_53("/Drive/s06e05", "/Drive", None, false);
    case_54("/Drive/The.Legend.of.Condor.Heroes.2017.V2.web-dl.1080p.h264.aac-hdctv", "/Drive", None, false);
    case_55("/Drive/extras", "/Drive", Some(0), true);
    case_56("/Drive/EXTRAS", "/Drive", Some(0), true);
    case_57("/Drive/specials", "/Drive", Some(0), true);
    case_58("/Drive/SPECIALS", "/Drive", Some(0), true);
    case_59("/Drive/Episode 1 Season 2", "/Drive", None, false);
    case_60("/Drive/Episode 1 SEASON 2", "/Drive", None, false);
    case_61("/media/YouTube/Devyn Johnston/2024-01-24 4070 Ti SUPER in under 7 minutes", "/media/YouTube/Devyn Johnston", None, false);
    case_62("/media/YouTube/Devyn Johnston/2025-01-28 5090 vs 2 SFF Cases", "/media/YouTube/Devyn Johnston", None, false);
    case_63("/Drive/202401244070", "/Drive", None, false);
    case_64("/Drive/Drive.S01.2160p.WEB-DL.DDP5.1.H.265-XXXX", "/Drive", Some(1), true);
    case_65("The Wonder Years/The.Wonder.Years.S04.1080p.PDTV.x264-JCH", "/The Wonder Years", Some(4), true);
    case_66("The Wonder Years/[The.Wonder.Years.S04.1080p.PDTV.x264-JCH]", "/The Wonder Years", Some(4), true);
    case_67("The Wonder Years/The.Wonder.Years [S04][1080p.PDTV.x264-JCH]", "/The Wonder Years", Some(4), true);
    case_68("The Wonder Years/The Wonder Years Season 01 1080p", "/The Wonder Years", Some(1), true);
    case_69("/Drive/My Collection/Video A_BV1ERCpY2Es4", "/Drive/My Collection", None, false);
    case_70("/Drive/My Collection/Video B_BV1xoEq6eEq5", "/Drive/My Collection", None, false);
}

cases! {
    mixed_library(path: &str, parent: &str, expected: Option<u16>, folder: bool) {
        let season = tv::parse_season(path, parent, true);
        assert_eq!(season, expected);
        assert_eq!(season.is_some(), folder);
    }
    case_01("/Drive/300 Collection/300 (2006)", "/Drive/300 Collection", None, false);
    case_02("/Drive/300 Collection/300 Rise of an Empire", "/Drive/300 Collection", None, false);
    case_03("/Drive/300 Collection/1", "/Drive/300 Collection", None, false);
    case_04("/Drive/300 Collection/300 Disc 1", "/Drive/300 Collection", None, false);
    case_05("/Drive/28 Years Later Collection/28 Days Later", "/Drive/28 Years Later Collection", None, false);
    case_06("/Drive/28 Years Later Collection/28 Weeks Later (2007)", "/Drive/28 Years Later Collection", None, false);
    case_07("/Drive/28 Years Later Collection/28 Years Later 2025", "/Drive/28 Years Later Collection", None, false);
    case_08("/Drive/300 Collection/Season 1", "/Drive/300 Collection", Some(1), true);
    case_09("/Drive/28 Years Later Collection/Season 01", "/Drive/28 Years Later Collection", Some(1), true);
    case_10("/Drive/300 Collection/S01", "/Drive/300 Collection", Some(1), true);
    case_11("/Drive/300 Collection/S1", "/Drive/300 Collection", Some(1), true);
    case_12("/Drive/My Collection/Video A_BV1ERCpY2Es4", "/Drive/My Collection", None, false);
    case_13("/Drive/My Collection/Video B_BV1xoEq6eEq5", "/Drive/My Collection", None, false);
    case_14("/Drive/My Collection/Season 1", "/Drive/My Collection", Some(1), true);
    case_15("/Drive/My Collection/S04", "/Drive/My Collection", Some(4), true);
}

cases! {
    series_path(path: &str, expected: Option<&str>) {
        assert_eq!(tv::parse_series(path), expected);
    }
    case_01("The.Show.S01", Some("The.Show"));
    case_02("/The.Show.S01", Some("The.Show"));
    case_03("/some/place/The.Show.S01", Some("The.Show"));
    case_04("/something/The.Show.S01", Some("The.Show"));
    case_05("The Show Season 10", Some("The Show"));
    case_06("The Show S01E01", Some("The Show"));
    case_07("The Show S01E01 Episode", Some("The Show"));
    case_08("/something/The Show/Season 1", Some("The Show"));
    case_09("/something/The Show/S01", Some("The Show"));
    case_10("/media/Jujutsu Kaisen (BD_1280x720)", None);
    case_11("/media/Show.1920x1080.BluRay", None);
}

cases! {
    series(path: &str, name: &str) {
        assert_eq!(tv::resolve_series(path).name, name);
    }
    case_01("The.Show.S01", "The Show");
    case_02("The.Show.S01.COMPLETE", "The Show");
    case_03("S.H.O.W.S01", "S.H.O.W");
    case_04("The.Show.P.I.S01", "The Show P.I");
    case_05("The_Show_Season_1", "The Show");
    case_06("/something/The_Show/Season 10", "The Show");
    case_07("The Show", "The Show");
    case_08("/some/path/The Show", "The Show");
    case_09("/some/path/The Show s02e10 720p hdtv", "The Show");
    case_10("/some/path/The Show s02e10 the episode 720p hdtv", "The Show");
    case_11("/some/path/1923 (2022)", "1923");
    case_12("/some/path/Marvel's Agents of S.H.I.E.L.D.", "Marvel's Agents of S.H.I.E.L.D.");
    case_13("Marvel's.Agents.of.S.H.I.E.L.D.", "Marvel's Agents of S.H.I.E.L.D.");
    case_14("The.Show.S.H.O.W", "The Show S.H.O.W");
    case_15("/some/path/Dawson's Creek", "Dawson's Creek");
    case_16("/media/Bunker.S03.1080p.PULSAR.WEB-DL.DDP5.1.Atmos.H.264-showWEB", "Bunker");
    case_17("/media/Outer.Colony.S01.1080p.NOVA.WEB-DL.DDP5.1.H.264.HUN.ENG-QUASAR", "Outer Colony");
}

cases! {
    simple_episode(path: &str, name: &str, season: Option<u16>, number: Option<u16>, end: Option<u16>) {
        let e = tv::resolve(path).unwrap();
        assert!(e.series_name.eq_ignore_ascii_case(name));
        assert_eq!((e.season, e.episode, e.ending_episode), (season, number, end));
        assert_eq!(e.path, path);
        assert_eq!(e.container, path.rsplit_once('.').map(|(_, ext)| ext));
        assert_eq!((e.format_3d, e.stub_type, e.date), (None, None, None));
        assert!(!e.is_stub);
    }
    case_01("/server/anything_s01e02.mp4", "anything", Some(1), Some(2), None);
    case_02("/server/anything_s1e2.mp4", "anything", Some(1), Some(2), None);
    case_03("/server/anything_s01.e02.mp4", "anything", Some(1), Some(2), None);
    case_04("/server/anything_102.mp4", "anything", Some(1), Some(2), None);
    case_05("/server/anything_1x02.mp4", "anything", Some(1), Some(2), None);
    case_06("/server/The Walking Dead 4x01.mp4", "The Walking Dead", Some(4), Some(1), None);
    case_07("/server/the_simpsons-s02e01_18536.mp4", "the_simpsons", Some(2), Some(1), None);
    case_08("/server/Temp/S01E02 foo.mp4", "", Some(1), Some(2), None);
    case_09("Series/4x12 - The Woman.mp4", "", Some(4), Some(12), None);
    case_10("Series/LA X, Pt. 1_s06e32.mp4", "LA X, Pt. 1", Some(6), Some(32), None);
    case_11("[Baz-Bar]Foo - [1080p][Multiple Subtitle]/[Baz-Bar] Foo - 05 [1080p][Multiple Subtitle].mkv", "Foo", None, Some(5), None);
    case_12("/Foo/The.Series.Name.S01E04.WEBRip.x264-Baz[Bar]/the.series.name.s01e04.webrip.x264-Baz[Bar].mkv", "The.Series.Name", Some(1), Some(4), None);
    case_13("Love.Death.and.Robots.S01.1080p.NF.WEB-DL.DDP5.1.x264-NTG/Love.Death.and.Robots.S01E01.Sonnies.Edge.1080p.NF.WEB-DL.DDP5.1.x264-NTG.mkv", "Love.Death.and.Robots", Some(1), Some(1), None);
    case_14("[YuiSubs] Tensura Nikki - Tensei Shitara Slime Datta Ken/[YuiSubs] Tensura Nikki - Tensei Shitara Slime Datta Ken - 12 (NVENC H.265 1080p).mkv", "Tensura Nikki - Tensei Shitara Slime Datta Ken", None, Some(12), None);
    case_15("[Baz-Bar]Foo - 01 - 12[1080p][Multiple Subtitle]/[Baz-Bar] Foo - 05 [1080p][Multiple Subtitle].mkv", "Foo", None, Some(5), None);
    case_16("Series/4-12 - The Woman.mp4", "", Some(4), Some(12), Some(12));
}

cases! {
    status(status: &str, expected: Option<SeriesStatus>) {
        assert_eq!(tv::series_status(status), expected);
    }
    case_01("Ended", Some(SeriesStatus::Ended));
    case_02("Cancelled", Some(SeriesStatus::Ended));
    case_03("Continuing", Some(SeriesStatus::Continuing));
    case_04("Returning", Some(SeriesStatus::Continuing));
    case_05("Returning Series", Some(SeriesStatus::Continuing));
    case_06("Unreleased", Some(SeriesStatus::Unreleased));
    case_07("XXX", None);
}

#[test]
fn named_optimistic_range() {
    assert_eq!(
        tv::EpisodeExpression {
            regex: regex::Regex::new(r"^(?P<episode>[0-9]+)-(?P<end>[0-9]+)$").unwrap(),
            optimistic: true,
        }
        .parse("/test/01-03.avi")
        .unwrap()
        .ending_episode,
        Some(3)
    );
}

#[test]
fn pixel_rate_is_not_an_episode() {
    assert!(tv::parse_episode("Series Special (1920x1080).mkv").is_none());
}

#[test]
fn wrong_extension() {
    assert!(tv::resolve("test.mp3").is_none());
}

#[test]
fn stub_without_number() {
    assert!(tv::resolve("dvd.disc").unwrap().is_stub);
}

#[test]
fn timestamp_without_media_extension() {
    assert_eq!(
        tv::EpisodeExpression::new(
            r"(([0-9]{4})-([0-9]{2})-([0-9]{2}) [0-9]{2}:[0-9]{2}:[0-9]{2})"
        )
        .unwrap()
        .parse("ABC_2019_10_21 11:00:00")
        .unwrap()
        .date,
        NaiveDate::from_ymd_opt(2019, 10, 21)
    );
}

fn check_tag_run(path: &str) {
    let (done, finished) = std::sync::mpsc::channel();
    let path = path.to_owned();
    std::thread::spawn(move || {
        let _ = tv::parse_episode(&path);
        let _ = done.send(());
    });
    finished
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("tag parsing did not complete within ten seconds");
}

#[test]
fn twenty_quality_tags() {
    let tags =
        "[1080p][HEVC][10bit][FLAC][Dual-Audio][BD][v2][REPACK][Multi-Subs][Uncensored]".repeat(2);
    check_tag_run(&format!("/media/tv/[Group] Series Name {tags}.mkv"));
}

#[test]
fn forty_empty_tags() {
    check_tag_run(&format!("/media/tv/{}.mkv", "[]".repeat(40)));
}
