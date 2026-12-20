use std::time::Duration;

use sable_encoding::{
    hls::{
        HlsError, KeyframeData, MasterPlaylist, MediaPlaylist, SegmentFormat, SubtitleRendition,
        Variant, compute_equal_length_segments, compute_segments, is_extraction_allowed,
    },
    media_stream::VideoRangeType,
};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn all_ms(values: &[u64]) -> Vec<Duration> {
    values.iter().copied().map(ms).collect()
}

#[test]
fn copied_segments_end_on_keyframes() {
    let cases: &[(u64, &[u64], u64, &[u64])] = &[
        (
            35_000,
            &[0, 10_427, 20_854, 31_240],
            6_000,
            &[10_427, 10_427, 10_386, 3_760],
        ),
        (
            10_000,
            &[0, 1_000, 2_000, 3_000, 4_000, 5_000],
            2_000,
            &[2_000, 2_000, 6_000],
        ),
        (10_000, &[0], 6_000, &[10_000]),
        (10_000, &[], 6_000, &[10_000]),
        // Durations that fall short of the last keyframe are extended to it.
        (0, &[10_000], 6_000, &[10_000]),
        (9_900, &[0, 5_000, 10_000], 6_000, &[10_000]),
        // Matches `ffmpeg -c copy -f hls -hls_time 6` on a file with these
        // keyframes: targets are multiples of 6s, not 6s after the last cut.
        (
            30_000,
            &[0, 10_000, 13_000, 17_000, 23_000],
            6_000,
            &[10_000, 3_000, 10_000, 7_000],
        ),
        // Repeated and out-of-order keyframes never yield empty segments.
        (
            9_000,
            &[0, 3_000, 3_000, 2_000, 6_000],
            3_000,
            &[3_000, 3_000, 3_000],
        ),
    ];
    for (duration, keyframes, target, expected) in cases {
        let data = KeyframeData {
            duration: ms(*duration),
            keyframes: all_ms(keyframes),
        };
        assert_eq!(
            compute_segments(&data, ms(*target)),
            Ok(all_ms(expected)),
            "{keyframes:?}"
        );
    }
}

#[test]
fn transcoded_segments_have_equal_length() {
    let cases: &[(u64, u64, &[u64])] = &[
        (6_000, 13_000, &[6_000, 6_000, 1_000]),
        (3_000, 15_000, &[3_000; 5]),
        (6_000, 25_000, &[6_000, 6_000, 6_000, 6_000, 1_000]),
        (6_000, 20_123, &[6_000, 6_000, 6_000, 2_123]),
        (6_000, 1_234, &[1_234]),
    ];
    for (target, duration, expected) in cases {
        assert_eq!(
            compute_equal_length_segments(ms(*target), ms(*duration)),
            Ok(all_ms(expected))
        );
    }
}

#[test]
fn impossible_segment_requests_are_errors() {
    assert_eq!(
        compute_equal_length_segments(ms(0), ms(100)),
        Err(HlsError::ZeroSegmentLength)
    );
    assert_eq!(
        compute_equal_length_segments(ms(1_000), ms(0)),
        Err(HlsError::ZeroDuration)
    );
    assert_eq!(
        compute_equal_length_segments(ms(6_000), Duration::from_secs(1 << 50)),
        Err(HlsError::TooManySegments)
    );
    assert_eq!(
        compute_segments(&KeyframeData::default(), ms(6_000)),
        Err(HlsError::ZeroDuration)
    );
    let data = KeyframeData {
        duration: ms(5),
        keyframes: vec![],
    };
    assert_eq!(
        compute_segments(&data, ms(0)),
        Err(HlsError::ZeroSegmentLength)
    );
}

#[test]
fn keyframe_extraction_is_limited_to_listed_extensions() {
    for (path, allowed, expected) in [
        ("film.mkv", &[][..], false),
        ("film.flv", &[".mp4", ".mkv", ".ts"], false),
        ("film.flv", &[".mp4", ".mkv", ".ts", ".flv"], true),
        ("/srv/media/some.dir/film.mkv", &["mkv"], true),
        ("film.MKV", &[".mkv"], true),
        ("film", &[".mp4"], false),
        ("mkv", &["mkv"], false),
        ("/srv/media.mkv/film", &["mkv"], false),
    ] {
        assert_eq!(
            is_extraction_allowed(path, allowed),
            expected,
            "{path} {allowed:?}"
        );
    }
}

#[test]
fn mpeg_ts_media_playlist() {
    let playlist = MediaPlaylist {
        segments: all_ms(&[10_427, 6_000, 1_250]),
        uri_prefix: "seg/".into(),
        query: "token=a&x=1".into(),
        ..Default::default()
    };
    assert_eq!(
        playlist.render().expect("valid playlist"),
        "#EXTM3U
#EXT-X-VERSION:3
#EXT-X-PLAYLIST-TYPE:VOD
#EXT-X-TARGETDURATION:11
#EXT-X-MEDIA-SEQUENCE:0
#EXTINF:10.427000,
seg/0.ts?token=a&x=1
#EXTINF:6.000000,
seg/1.ts?token=a&x=1
#EXTINF:1.250000,
seg/2.ts?token=a&x=1
#EXT-X-ENDLIST
"
    );
}

#[test]
fn fmp4_media_playlist_declares_its_init_segment() {
    let playlist = MediaPlaylist {
        segments: all_ms(&[6_000]),
        format: SegmentFormat::Fmp4,
        ..Default::default()
    };
    let text = playlist.render().expect("valid playlist");
    assert!(text.contains("#EXT-X-VERSION:7\n"));
    assert!(text.contains("#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:6.000000,\n0.m4s\n"));
    assert!(text.contains("#EXT-X-TARGETDURATION:6\n"));
}

#[test]
fn subtitle_media_playlist_uses_vtt_segments() {
    let playlist = MediaPlaylist {
        segments: all_ms(&[400]),
        format: SegmentFormat::WebVtt,
        ..Default::default()
    };
    let text = playlist.render().expect("valid playlist");
    assert!(text.contains("\n0.vtt\n"));
    // TARGETDURATION is an integer and must cover every segment.
    assert!(text.contains("#EXT-X-TARGETDURATION:1\n"));
}

#[test]
fn broken_playlists_are_refused() {
    assert_eq!(MediaPlaylist::default().render(), Err(HlsError::Empty));
    assert_eq!(MasterPlaylist::default().render(), Err(HlsError::Empty));
    let injected = MediaPlaylist {
        segments: all_ms(&[1]),
        query: "a\n#EXT-X-ENDLIST".into(),
        ..Default::default()
    };
    assert_eq!(injected.render(), Err(HlsError::InvalidUri));
}

#[test]
fn master_playlist_lists_variants_and_subtitles() {
    let subtitle = |name: &str, language: Option<&str>, is_default| SubtitleRendition {
        uri: "subs/3.m3u8".into(),
        name: name.into(),
        language: language.map(Into::into),
        is_default,
        is_forced: false,
    };
    let playlist = MasterPlaylist {
        variants: vec![
            Variant {
                uri: "1080.m3u8".into(),
                bandwidth: 5_128_000,
                resolution: Some((1920, 1080)),
                frame_rate: Some(23.976),
                codecs: vec!["avc1.640029".into(), "mp4a.40.2".into()],
                range: Some(VideoRangeType::Sdr),
            },
            Variant {
                uri: "audio.m3u8".into(),
                bandwidth: 128_000,
                ..Default::default()
            },
        ],
        subtitles: vec![
            subtitle("English", Some("en"), true),
            subtitle("English", Some("en"), true),
            subtitle("The \"Director\"", None, false),
        ],
    };
    assert_eq!(
        playlist.render().expect("valid playlist"),
        r#"#EXTM3U
#EXT-X-VERSION:6
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="English",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,FORCED=NO,URI="subs/3.m3u8"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="English (2)",LANGUAGE="en",DEFAULT=NO,AUTOSELECT=YES,FORCED=NO,URI="subs/3.m3u8"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="The 'Director'",DEFAULT=NO,AUTOSELECT=YES,FORCED=NO,URI="subs/3.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=5128000,RESOLUTION=1920x1080,FRAME-RATE=23.976,CODECS="avc1.640029,mp4a.40.2",VIDEO-RANGE=SDR,SUBTITLES="subs"
1080.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=128000,SUBTITLES="subs"
audio.m3u8
"#
    );
}

#[test]
fn master_playlist_signals_the_transfer_function() {
    use VideoRangeType as T;
    for (range, expected) in [
        (T::Sdr, Some("SDR")),
        (T::DoviWithSdr, Some("SDR")),
        (T::Hlg, Some("HLG")),
        (T::DoviWithHlg, Some("HLG")),
        (T::Hdr10, Some("PQ")),
        (T::Hdr10Plus, Some("PQ")),
        (T::Dovi, Some("PQ")),
        (T::DoviWithHdr10, Some("PQ")),
        (T::DoviInvalid, None),
    ] {
        let variant = Variant {
            uri: "v".into(),
            range: Some(range),
            ..Default::default()
        };
        let text = MasterPlaylist {
            variants: vec![variant],
            subtitles: vec![],
        }
        .render()
        .expect("valid");
        let found = text
            .split_once("VIDEO-RANGE=")
            .map(|(_, rest)| rest.lines().next().unwrap_or_default());
        assert_eq!(found, expected, "{range:?}");
    }
}
