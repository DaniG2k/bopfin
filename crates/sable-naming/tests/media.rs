// Adapted from Jellyfin.Naming.Tests (Jellyfin contributors). See tests/LICENSE.
#[macro_use]
mod support;
use sable_naming::{
    book,
    external::ExternalPathParser::{Audio, Subtitle},
    music,
};

cases! {
    disc(path: &str, expected: bool) {
        assert_eq!(music::disc_number(path).is_some(), expected);
    }
    case_01("", false);
    case_02("C:/", false);
    case_03("/home/", false);
    case_04("blah blah", false);
    case_05("D:/music/weezer/03 Pinkerton", false);
    case_06("D:/music/michael jackson/Bad (2012 Remaster)", false);
    case_07("cd1", true);
    case_08("disc18", true);
    case_09("disk10", true);
    case_10("vol7", true);
    case_11("volume1", true);
    case_12("cd 1", true);
    case_13("disc 1", true);
    case_14("disk 1", true);
    case_15("disk", false);
    case_16("disk ·", false);
    case_17("disk a", false);
    case_18("disk volume", false);
    case_19("disc disc", false);
    case_20("disk disc 6", false);
    case_21("cd  - 1", true);
    case_22("disc- 1", true);
    case_23("disk - 1", true);
    case_24("Disc 01 (Hugo Wolf · 24 Lieder)", true);
    case_25("Disc 04 (Encores and Folk Songs)", true);
    case_26("Disc04 (Encores and Folk Songs)", true);
    case_27("Disc 04(Encores and Folk Songs)", true);
    case_28("Disc04(Encores and Folk Songs)", true);
    case_29("D:/Video/MBTestLibrary/VideoTest/music/.38 special/anth/Disc 2", true);
    case_30("[1985] Opportunities (Let's make lots of money) (1985)", false);
    case_31("Blah 04(Encores and Folk Songs)", false);
}

cases! {
    books_and_comics(input: &str, name: Option<&str>, series: Option<&str>, index: Option<u32>, volume: Option<u32>, year: Option<u16>) {
        assert_eq!(book::parse(input), book::Book { name, series, index, volume, year });
    }
    case_01("Sherlock Holmes (1887) #1 (of 4) (1887)", None, Some("Sherlock Holmes"), Some(1), None, Some(1887));
    case_02("Sherlock Holmes #2", None, Some("Sherlock Holmes"), Some(2), None, None);
    case_03("Sherlock Holmes (1887) #1", None, Some("Sherlock Holmes"), Some(1), None, None);
    case_04("Sherlock Holmes #2 (1890)", None, Some("Sherlock Holmes"), Some(2), None, Some(1890));
    case_05("A Study in Scarlet (Sherlock Holmes, #1) (1887)", Some("A Study in Scarlet"), Some("Sherlock Holmes"), Some(1), None, Some(1887));
    case_06("The Adventures of Sherlock Holmes (Sherlock Holmes, #5)", Some("The Adventures of Sherlock Holmes"), Some("Sherlock Holmes"), Some(5), None, None);
    case_07("The Sign of the Four (1890)", Some("The Sign of the Four"), None, None, None, Some(1890));
    case_08("The Valley of Fear (1915)", Some("The Valley of Fear"), None, None, None, Some(1915));
    case_09("2 - The Sign of the Four (1890)", Some("The Sign of the Four"), None, Some(2), None, Some(1890));
    case_10("4 - The Valley of Fear", Some("The Valley of Fear"), None, Some(4), None, None);
    case_11("A Study in Scarlet", Some("A Study in Scarlet"), None, None, None, None);
    case_12("The Adventures of Sherlock Holmes", Some("The Adventures of Sherlock Holmes"), None, None, None, None);
    case_13("00 - Dracula's Guest (1914)", Some("Dracula's Guest"), None, Some(0), None, Some(1914));
    case_14("01 - Dracula (1897)", Some("Dracula"), None, Some(1), None, Some(1897));
    case_15("2.0 - Twenty Thousand Leagues Under the Sea", Some("Twenty Thousand Leagues Under the Sea"), None, Some(2), None, None);
    case_16("2.1 - The Blockade Runners", Some("2.1 - The Blockade Runners"), None, None, None, None);
    case_17("Captain Marvel Adventures v01 (1941)", Some("Captain Marvel Adventures v01"), None, None, Some(1), Some(1941));
    case_18("Captain Marvel Adventures c120", Some("Captain Marvel Adventures c120"), None, Some(120), None, None);
    case_19("Captain Marvel Adventures v01 c120", Some("Captain Marvel Adventures v01 c120"), None, Some(120), Some(1), None);
}

cases! {
    non_audio(path: &str) {
        assert_eq!(Audio.parse_file(path, "").map(|t| t.path), None);
    }
    case_01("");
    case_02("MyVideo.ass");
    case_03("MyVideo.mks");
    case_04("MyVideo.sami");
    case_05("MyVideo.srt");
    case_06("MyVideo.m4v");
}

cases! {
    audio(path: &str) {
        assert_eq!(Audio.parse_file(path, "").map(|t| t.path), Some(path));
    }
    case_01("MyVideo.aa");
    case_02("MyVideo.aac");
    case_03("MyVideo.flac");
    case_04("MyVideo.m4a");
    case_05("MyVideo.mka");
    case_06("MyVideo.mp3");
}

cases! {
    non_subtitle(path: &str) {
        assert_eq!(Subtitle.parse_file(path, "").map(|t| t.path), None);
    }
    case_01("");
    case_02("MyVideo.aa");
    case_03("MyVideo.aac");
    case_04("MyVideo.flac");
    case_05("MyVideo.mka");
    case_06("MyVideo.m4v");
}

cases! {
    subtitles(path: &str) {
        assert_eq!(Subtitle.parse_file(path, "").map(|t| t.path), Some(path));
    }
    case_01("MyVideo.ass");
    case_02("MyVideo.mks");
    case_03("MyVideo.sami");
    case_04("MyVideo.srt");
    case_05("MyVideo.vtt");
}

cases! {
    tokens(suffix: &str, title: Option<&str>, language: Option<&str>, default: bool, forced: bool, hi: bool) {
        let path = format!("My.Video{suffix}.srt");
        let t = Subtitle.parse_file(&path, suffix).unwrap();
        assert_eq!(t.title.as_deref(), title);
        assert_eq!(t.language.as_deref(), language);
        assert_eq!((t.is_default, t.is_forced, t.is_hearing_impaired), (default, forced, hi));
        assert_eq!(Subtitle.parse(&path, "My.Video.mkv"), Some(t));
    }
    case_01("", None, None, false, false, false);
    case_02(".default", None, None, true, false, false);
    case_03(".forced", None, None, false, true, false);
    case_04(".foreign", None, None, false, true, false);
    case_05(".default.forced", None, None, true, true, false);
    case_06(".forced.default", None, None, true, true, false);
    case_07(".DEFAULT.FORCED", None, None, true, true, false);
    case_08(".en", None, Some("eng"), false, false, false);
    case_09(".EN", None, Some("eng"), false, false, false);
    case_10(".hi", None, Some("hin"), false, false, false);
    case_11(".fr.en", Some("fr"), Some("eng"), false, false, false);
    case_12(".en.fr", Some("en"), Some("fre"), false, false, false);
    case_13(".title.en.fr", Some("title.en"), Some("fre"), false, false, false);
    case_14(".Title Goes Here", Some("Title Goes Here"), None, false, false, false);
    case_15(".Title.with.Separator", Some("Title.with.Separator"), None, false, false, false);
    case_16(".title.en.default.forced", Some("title"), Some("eng"), true, true, false);
    case_17(".forced.default.en.title", Some("title"), Some("eng"), true, true, false);
    case_18(".sdh.en.title", Some("title"), Some("eng"), false, false, true);
    case_19(".en.cc.title", Some("title"), Some("eng"), false, false, true);
    case_20(".hi.en.title", Some("title"), Some("eng"), false, false, true);
    case_21(".en.hi.title", Some("title"), Some("eng"), false, false, true);
    case_22(".Subs for Chinese Audio.eng", Some("Subs for Chinese Audio"), Some("eng"), false, false, false);
}

cases! {
    language_codes(tag: &str, expected: &str) {
        let path = format!("My.Video.{tag}.srt");
        assert_eq!(Subtitle.parse(&path, "My.Video").unwrap().language.as_deref(), Some(expected));
    }
    case_01("ze", "zho");
    case_02("el", "ell");
    case_03("pt-br", "pt-br");
}
