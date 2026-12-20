use std::time::Duration;

use chrono::{DateTime, NaiveDate};
use sable_encoding::{
    media_stream::{SpatialFormat, StreamKind, VideoRange, VideoRangeType},
    probe::{
        MediaInfo, PersonKind, estimated_audio_bitrate, frame_rate, is_near_square_pixel_sar,
        normalize,
    },
};
use serde_json::{Value, json};

fn probe(path: &str, value: Value) -> MediaInfo {
    normalize(&value.to_string(), path).expect("valid JSON")
}

// ----------------------------------------------------------------- helpers

#[test]
fn frame_rates() {
    for (value, expected) in [
        ("2997/125", Some(23.976_f32)),
        ("24000/1001", Some(23.976_025)),
        ("1/50", Some(0.02)),
        ("25/1", Some(25.0)),
        ("120/1", Some(120.0)),
        ("1704753000/71073479", Some(23.985_783)),
        ("1/1000", Some(0.001)),
        ("1/90000", Some(1.111_111_1e-5)),
        ("1/48000", Some(2.083_333_3e-5)),
        ("0/0", None),
        ("25/0", None),
        ("0/1", None),
        ("25", None),
        ("a/b", None),
    ] {
        assert_eq!(frame_rate(value), expected, "{value}");
    }
}

#[test]
fn near_square_pixels() {
    for sar in ["1:1", "3201:3200", "1215:1216", "1001:1000"] {
        assert!(is_near_square_pixel_sar(Some(sar)), "{sar}");
    }
    for sar in [
        "16:15", "8:9", "32:27", "10:11", "64:45", "4:3", "0:1", "1:0", "", "1", "x:y",
    ] {
        assert!(!is_near_square_pixel_sar(Some(sar)), "{sar}");
    }
    assert!(!is_near_square_pixel_sar(None));
}

#[test]
fn audio_bitrate_estimates() {
    for (codec, profile, channels, expected) in [
        ("aac", None, Some(2), Some(192_000)),
        ("mp3", None, Some(2), Some(192_000)),
        ("mp2", None, Some(2), Some(192_000)),
        ("aac", None, Some(6), Some(320_000)),
        ("ac3", None, Some(2), Some(192_000)),
        ("eac3", None, Some(6), Some(640_000)),
        ("opus", None, Some(2), Some(128_000)),
        ("vorbis", None, Some(6), Some(320_000)),
        ("wmav2", None, Some(2), Some(192_000)),
        ("dts", None, Some(2), Some(768_000)),
        ("dts", Some("DTS"), Some(6), Some(1_509_000)),
        ("dts", Some("DTS-HD HRA"), Some(8), Some(1_509_000)),
        ("dts", Some("DTS-HD MA"), Some(6), Some(4_200_000)),
        ("dts", Some("DTS-HD MA + DTS:X"), Some(8), Some(5_600_000)),
        ("flac", None, Some(2), Some(960_000)),
        ("flac", None, Some(6), Some(2_880_000)),
        ("flac", None, Some(8), Some(3_840_000)),
        ("alac", None, Some(6), Some(2_880_000)),
        ("truehd", None, Some(2), Some(1_400_000)),
        ("truehd", None, Some(6), Some(4_200_000)),
        (
            "truehd",
            Some("Dolby TrueHD + Dolby Atmos"),
            Some(8),
            Some(5_600_000),
        ),
        ("aac", None, Some(3), Some(320_000)),
        ("ac3", None, Some(4), Some(640_000)),
        ("AAC", None, Some(2), Some(192_000)),
        ("pcm_s16le", None, Some(2), None),
        ("aac", None, None, None),
        ("aac", None, Some(0), None),
    ] {
        assert_eq!(
            estimated_audio_bitrate(codec, profile, channels),
            expected,
            "{codec} {profile:?} {channels:?}"
        );
    }
}

// ------------------------------------------------------------------- video

#[test]
fn every_video_field_is_read() {
    let info = probe(
        "/media/pattern.mkv",
        json!({
            "streams": [
                {
                    "index": 0, "codec_type": "video", "codec_name": "h264", "profile": "High 4:4:4 Predictive",
                    "codec_time_base": "1/60", "codec_tag_string": "[0][0][0][0]", "mime_codec_string": "avc1.f4000d",
                    "width": 640, "height": 480, "sample_aspect_ratio": "1:1", "display_aspect_ratio": "4:3",
                    "pix_fmt": "yuv444p", "level": 13, "field_order": "progressive", "refs": 2, "is_avc": "true",
                    "nal_length_size": "4", "r_frame_rate": "30/1", "avg_frame_rate": "30/1", "time_base": "1/1000",
                    "bits_per_raw_sample": "8", "disposition": {"default": 1, "forced": 0},
                    "side_data_list": [
                        {"side_data_type": "DOVI configuration record", "dv_version_major": 1, "dv_version_minor": 0,
                         "dv_profile": 5, "dv_level": 6, "rpu_present_flag": 1, "el_present_flag": 0,
                         "bl_present_flag": 1, "dv_bl_signal_compatibility_id": 0},
                        {"side_data_type": "Display Matrix", "rotation": -90}
                    ]
                },
                {"index": 1, "codec_type": "audio", "codec_name": "eac3", "channels": 6, "channel_layout": "5.1(side)",
                 "profile": "Dolby Digital Plus + Dolby Atmos", "bit_rate": "768000", "sample_rate": "48000",
                 "disposition": {"default": 1, "original": 1}, "tags": {"language": "ita"}},
                {"index": 2, "codec_type": "audio", "codec_name": "dts", "channels": 8, "bits_per_raw_sample": "24",
                 "profile": "DTS-HD MA + DTS:X", "disposition": {"forced": 1}, "tags": {"LANGUAGE": "eng"}}
            ],
            "format": {"format_name": "matroska,webm", "duration": "2.500000", "size": "20000", "bit_rate": "64000",
                       "tags": {"DESCRIPTION": "A test pattern"}}
        }),
    );
    assert_eq!(info.container.as_deref(), Some("mkv"));
    assert_eq!(info.duration, Some(Duration::from_millis(2_500)));
    assert_eq!((info.size, info.bitrate), (Some(20_000), Some(64_000)));
    assert_eq!(info.metadata.overview.as_deref(), Some("A test pattern"));
    assert!(info.chapters.is_empty());
    assert_eq!(info.streams.len(), 3);

    let video = info.video().expect("video stream");
    assert_eq!((video.index, video.kind), (0, StreamKind::Video));
    assert_eq!(video.codec.as_deref(), Some("h264"));
    assert_eq!(video.codec_tag, None);
    assert_eq!(video.mime_codec.as_deref(), Some("avc1.f4000d"));
    assert_eq!(video.profile.as_deref(), Some("High 4:4:4 Predictive"));
    assert_eq!((video.width, video.height), (Some(640), Some(480)));
    assert_eq!(video.aspect_ratio.as_deref(), Some("4:3"));
    assert_eq!(
        (video.average_frame_rate, video.real_frame_rate),
        (Some(30.0), Some(30.0))
    );
    assert_eq!(
        (video.level, video.bit_depth, video.ref_frames),
        (Some(13), Some(8), Some(2))
    );
    assert_eq!(video.pixel_format.as_deref(), Some("yuv444p"));
    assert_eq!(video.nal_length_size.as_deref(), Some("4"));
    assert_eq!(video.time_base.as_deref(), Some("1/1000"));
    assert_eq!(video.codec_time_base.as_deref(), Some("1/60"));
    assert_eq!((video.is_avc, video.rotation), (Some(true), Some(-90)));
    assert!(video.is_default);
    assert!(!video.is_forced && !video.is_interlaced && !video.is_anamorphic && !video.is_external);
    // Audio alone exceeds the container bitrate, so nothing can be inferred.
    assert_eq!(video.bitrate, None);

    let record = video.dovi.expect("Dolby Vision record");
    assert_eq!(
        (
            record.version_major,
            record.version_minor,
            record.profile,
            record.level
        ),
        (1, 0, 5, 6)
    );
    assert!(record.rpu_present && record.bl_present && !record.el_present);
    assert_eq!(
        video.video_color_range(),
        (VideoRange::Hdr, VideoRangeType::Dovi)
    );

    let (first, second) = (&info.streams[1], &info.streams[2]);
    assert_eq!(first.spatial_format, SpatialFormat::DolbyAtmos);
    assert_eq!(
        (first.channels, first.sample_rate, first.bitrate),
        (Some(6), Some(48_000), Some(768_000))
    );
    assert!(first.is_original && first.is_default);
    assert_eq!(first.language.as_deref(), Some("ita"));
    assert_eq!(second.spatial_format, SpatialFormat::DtsX);
    assert!(!second.is_original && !second.is_default && second.is_forced);
    assert_eq!(
        (second.bit_depth, second.bitrate),
        (Some(24), Some(5_600_000))
    );
    assert_eq!(second.language.as_deref(), Some("eng"));
}

fn single_video(stream: Value) -> MediaInfo {
    let mut stream = stream;
    stream["codec_type"] = "video".into();
    probe(
        "a.mp4",
        json!({"streams": [stream], "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2"}}),
    )
}

#[test]
fn aspect_ratios_are_snapped_to_familiar_names() {
    for (width, height, sar, dar, expected, anamorphic) in [
        (1920, 1080, Some("1:1"), Some("16:9"), "16:9", false),
        (1280, 720, None, None, "16:9", false),
        (854, 480, None, None, "16:9", false),
        (540, 360, Some("1:1"), Some("3:2"), "3:2", false),
        (640, 480, None, None, "4:3", false),
        // Widescreen NTSC DVD.
        (720, 358, Some("32:27"), Some("1280:537"), "2.40:1", true),
        (720, 576, Some("64:45"), None, "16:9", true),
        (1920, 800, Some("1:1"), None, "2.40:1", false),
        (1920, 816, None, None, "2.35:1", false),
        (1920, 1038, None, None, "1.85:1", false),
        (1000, 1000, Some("1001:1000"), None, "1:1", false),
        (600, 1000, Some("1:1"), Some("3:5"), "3:5", false),
        (600, 1000, None, None, "0.60:1", false),
        (1280, 720, Some("0:1"), Some("0:1"), "16:9", false),
    ] {
        let info = single_video(json!({
            "codec_name": "h264", "width": width, "height": height,
            "sample_aspect_ratio": sar, "display_aspect_ratio": dar
        }));
        let video = &info.streams[0];
        assert_eq!(
            video.aspect_ratio.as_deref(),
            Some(expected),
            "{width}x{height} {sar:?} {dar:?}"
        );
        assert_eq!(video.is_anamorphic, anamorphic, "{width}x{height} {sar:?}");
    }
}

#[test]
fn broadcast_streams_may_lack_dimensions() {
    for (ratio, expected) in [(None, None), (Some("0:1"), Some("0:1"))] {
        let info = probe(
            "http://tuner.example/auto/v4",
            json!({
                "streams": [
                    {"index": 0, "codec_type": "video", "codec_name": "mpeg2video", "avg_frame_rate": "0/0",
                     "sample_aspect_ratio": ratio, "display_aspect_ratio": ratio},
                    {"index": 1, "codec_type": "audio", "codec_name": "mp2", "channels": 2, "bit_rate": "256000"}
                ],
                "format": {"format_name": "mpegts"}
            }),
        );
        assert_eq!(info.container.as_deref(), Some("ts"));
        assert_eq!(info.streams.len(), 2);
        let video = info.video().expect("video stream");
        assert_eq!(
            (video.width, video.height, video.average_frame_rate),
            (None, None, None)
        );
        assert_eq!(video.aspect_ratio.as_deref(), expected);
        assert!(!video.is_anamorphic);
        assert_eq!(video.is_avc, None);
        assert_eq!(info.duration, None);
    }
}

#[test]
fn only_explicit_field_orders_mean_interlaced() {
    for (order, expected) in [
        (None, false),
        (Some("progressive"), false),
        (Some("unknown"), false),
        (Some("tt"), true),
        (Some("bb"), true),
        (Some("tb"), true),
        (Some("bt"), true),
    ] {
        let info = single_video(json!({"codec_name": "h264", "field_order": order}));
        assert_eq!(info.streams[0].is_interlaced, expected, "{order:?}");
    }
}

#[test]
fn annex_b_h264_and_unknown_levels() {
    let info = single_video(
        json!({"codec_name": "h264", "is_avc": "false", "level": -99, "profile": "unknown"}),
    );
    let video = &info.streams[0];
    assert_eq!(
        (video.is_avc, video.level, video.profile.as_deref()),
        (Some(false), None, None)
    );
}

#[test]
fn bit_depth_falls_back_to_the_pixel_format() {
    for (format, expected) in [
        ("yuv420p", Some(8)),
        ("yuvj420p", Some(8)),
        ("nv12", Some(8)),
        ("yuv420p10le", Some(10)),
        ("yuv422p12be", Some(12)),
        ("p010le", Some(10)),
        ("mystery", None),
    ] {
        let info = single_video(json!({"codec_name": "hevc", "pix_fmt": format}));
        assert_eq!(info.streams[0].bit_depth, expected, "{format}");
    }
}

#[test]
fn hdr_signalling() {
    let pq = json!({"index": 0, "codec_type": "video", "codec_name": "hevc", "color_transfer": "smpte2084",
                    "color_space": "bt2020nc", "color_primaries": "bt2020"});
    let range = |value| probe("a.mkv", value).streams[0].video_range_type();

    assert_eq!(range(json!({"streams": [pq]})), VideoRangeType::Hdr10);
    // HDR10+ is only visible in frame side data.
    let plus = json!([{"side_data_type": "HDR Dynamic Metadata SMPTE2094-40 (HDR10+)"}]);
    assert_eq!(
        range(json!({"streams": [pq], "frames": [{"stream_index": 0, "side_data_list": plus}]})),
        VideoRangeType::Hdr10Plus
    );
    assert_eq!(
        range(json!({"streams": [pq], "frames": [{"stream_index": 3, "side_data_list": plus}]})),
        VideoRangeType::Hdr10
    );
    let mut hlg = pq.clone();
    hlg["color_transfer"] = "arib-std-b67".into();
    assert_eq!(range(json!({"streams": [hlg]})), VideoRangeType::Hlg);
    let mut dovi = pq.clone();
    dovi["side_data_list"] = json!([{"dv_profile": 8, "rpu_present_flag": 1, "bl_present_flag": 1,
                                     "dv_bl_signal_compatibility_id": 1}]);
    assert_eq!(
        range(json!({"streams": [dovi]})),
        VideoRangeType::DoviWithHdr10
    );
}

// -------------------------------------------------------------- containers

#[test]
fn matroska_is_webm_only_with_webm_codecs() {
    for (codecs, expected) in [
        (&["vp8", "vorbis"][..], "mkv,webm"),
        (&["av1", "opus"], "mkv,webm"),
        (&["vp8", "vorbis", "subrip"], "mkv"),
        (&["h264", "aac"], "mkv"),
        (&["vp9", "aac"], "mkv"),
        (&[], "mkv"),
    ] {
        let streams: Vec<Value> = codecs
            .iter()
            .map(|codec| json!({"codec_name": codec}))
            .collect();
        let info = probe(
            "a.mkv",
            json!({"streams": streams, "format": {"format_name": "matroska,webm"}}),
        );
        assert_eq!(info.container.as_deref(), Some(expected), "{codecs:?}");
    }
}

#[test]
fn other_container_names() {
    for (path, name, expected) in [
        ("a.avi", "avi", "avi"),
        ("a.ogm", "ogg", "ogm"),
        ("a.ogv", "ogg", "ogg"),
        ("a.ts", "mpegts", "ts"),
        (
            "a.mp4",
            "mov,mp4,m4a,3gp,3g2,mj2",
            "mov,mp4,m4a,3gp,3g2,mj2",
        ),
    ] {
        let info = probe(path, json!({"format": {"format_name": name}}));
        assert_eq!(info.container.as_deref(), Some(expected), "{path}");
    }
}

// ------------------------------------------------------------------ tracks

#[test]
fn track_names_languages_and_flags() {
    let info = probe(
        "a.mp4",
        json!({"streams": [
            {"index": 0, "codec_type": "video", "codec_name": "h264",
             "tags": {"language": "und", "handler_name": "VideoHandler"}},
            {"index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 7, "disposition": {"default": 1},
             "tags": {"language": "eng", "handler_name": "SoundHandler", "name": "Theatrical mix"}},
            {"index": 2, "codec_type": "audio", "codec_name": "aac", "channels": 2,
             "tags": {"language": "eng", "handler_name": "Director"}},
            {"index": 3, "codec_type": "subtitle", "codec_name": "dvd_subtitle",
             "tags": {"language": "spa", "handler_name": "SubtitleHandler"}},
            {"index": 4, "codec_type": "subtitle", "codec_name": "mov_text",
             "disposition": {"default": 1, "hearing_impaired": 1}, "tags": {"language": "eng", "name": "SDH"}},
            {"index": 5, "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "disposition": {"forced": 1},
             "tags": {"title": "Signs"}},
            {"index": 6, "codec_type": "data", "codec_name": "bin_data"}
        ]}),
    );
    let row = |index: usize| {
        let s = &info.streams[index];
        (
            s.codec.as_deref(),
            s.language.as_deref(),
            s.title.as_deref(),
        )
    };
    assert_eq!(row(0), (Some("h264"), Some("und"), None));
    assert_eq!(row(1), (Some("aac"), Some("eng"), Some("Theatrical mix")));
    assert_eq!(row(2), (Some("aac"), Some("eng"), Some("Director")));
    assert_eq!(row(3), (Some("DVDSUB"), Some("spa"), None));
    assert_eq!(row(4), (Some("mov_text"), Some("eng"), Some("SDH")));
    assert_eq!(row(5), (Some("PGSSUB"), None, Some("Signs")));
    assert_eq!(
        (info.streams[1].channels, info.streams[2].channels),
        (Some(7), Some(2))
    );
    assert!(info.streams[1].is_default && !info.streams[2].is_default);
    assert!(info.streams[4].is_hearing_impaired && !info.streams[3].is_hearing_impaired);
    assert!(info.streams[5].is_forced && !info.streams[4].is_forced);
    assert_eq!(info.of_kind(StreamKind::Subtitle).count(), 3);
    assert_eq!(info.streams[6].kind, StreamKind::Data);
    // ffprobe omits "format" when only streams were requested.
    assert_eq!((info.container, info.bitrate), (None, None));
}

#[test]
fn cover_art_is_not_the_video_stream() {
    let cover = json!({"index": 0, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}});
    // Some taggers lose the flag and leave a one-frame "video".
    let frame = json!({"index": 0, "codec_type": "video", "codec_name": "mjpeg",
                       "tags": {"NUMBER_OF_FRAMES": "1", "NUMBER_OF_BYTES": "155000", "DURATION": "00:00:00.000011111"}});
    for art in [cover, frame] {
        let movie = json!({"index": 1, "codec_type": "video", "codec_name": "h264"});
        let info = probe(
            "a.mkv",
            json!({"streams": [art, movie], "format": {"bit_rate": "4000000"}}),
        );
        assert_eq!(info.streams.len(), 2);
        assert_eq!(info.streams[0].kind, StreamKind::EmbeddedImage);
        assert_eq!(info.streams[0].bitrate, None);
        assert_eq!(
            info.video().map(|v| (v.index, v.bitrate)),
            Some((1, Some(4_000_000)))
        );

        let song = probe("a.flac", json!({"streams": [art]}));
        assert!(song.video().is_none());
    }
    // Real motion JPEG stays video.
    let camera = single_video(json!({"codec_name": "mjpeg", "nb_frames": "900"}));
    assert!(camera.video().is_some());
}

// ---------------------------------------------------------------- bitrates

fn movie_bitrates(audio: Value) -> (Option<u64>, Option<u64>, Option<u64>) {
    let info = probe(
        "a.mp4",
        json!({"streams": [{"index": 0, "codec_type": "video", "codec_name": "h264"}, audio],
               "format": {"bit_rate": "6192000"}}),
    );
    (
        info.bitrate,
        info.streams[0].bitrate,
        info.streams[1].bitrate,
    )
}

#[test]
fn missing_video_bitrate_is_the_remainder() {
    let known = json!({"index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2, "bit_rate": "192000"});
    assert_eq!(
        movie_bitrates(known),
        (Some(6_192_000), Some(6_000_000), Some(192_000))
    );
    let estimated = json!({"index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2});
    assert_eq!(
        movie_bitrates(estimated),
        (Some(6_192_000), Some(6_000_000), Some(192_000))
    );
    // Without a channel count there is no estimate, and video must not absorb it.
    let unknown = json!({"index": 1, "codec_type": "audio", "codec_name": "aac"});
    assert_eq!(movie_bitrates(unknown), (Some(6_192_000), None, None));
}

#[test]
fn matroska_statistics_tags_supply_bitrates() {
    for (tags, expected) in [
        (json!({"BPS": "3950000"}), Some(3_950_000)),
        (json!({"BPS-eng": "3950000"}), Some(3_950_000)),
        // Nanosecond durations, with an empty BPS that has to be skipped.
        (
            json!({"BPS-eng": "", "NUMBER_OF_BYTES-eng": "5000000", "DURATION-eng": "00:00:50.000000000"}),
            Some(800_000),
        ),
        (
            json!({"NUMBER_OF_BYTES": "5000000", "DURATION": "00:00:00.000000000"}),
            None,
        ),
        (json!({"NUMBER_OF_BYTES": "5000000"}), None),
    ] {
        let info = single_video(json!({"codec_name": "h264", "tags": tags}));
        assert_eq!(info.streams[0].bitrate, expected, "{tags}");
    }
    let declared =
        single_video(json!({"codec_name": "h264", "bit_rate": "100", "tags": {"BPS": "200"}}));
    assert_eq!(declared.streams[0].bitrate, Some(100));
}

// ---------------------------------------------------------------- metadata

#[test]
fn creation_time_is_not_a_release_date() {
    let info = probe(
        "a.mp4",
        json!({"format": {"tags": {"creation_time": "2019-06-02T08:15:30.000000Z"}}}),
    );
    let expected = DateTime::parse_from_rfc3339("2019-06-02T08:15:30Z")
        .expect("valid date")
        .to_utc();
    assert_eq!(info.created_at, Some(expected));
    assert_eq!(
        (info.metadata.release_date, info.metadata.year),
        (None, None)
    );
}

#[test]
fn music_video_tags() {
    let info = probe(
        "a.mkv",
        json!({"format": {"tags": {
            "TITLE-eng": "The Crossing", "TITLESORT": "Crossing, The", "ARTIST": "The Ferrymen",
            "ALBUM": "Estuary", "DATE_RELEASED": "2017-04-09"
        }}}),
    );
    let meta = info.metadata;
    assert_eq!(meta.title.as_deref(), Some("The Crossing"));
    assert_eq!(meta.sort_title.as_deref(), Some("Crossing, The"));
    assert_eq!(meta.artists, ["The Ferrymen"]);
    assert_eq!(meta.album.as_deref(), Some("Estuary"));
    assert_eq!(meta.release_date, NaiveDate::from_ymd_opt(2017, 4, 9));
    assert_eq!(meta.year, Some(2017));
}

#[test]
fn music_tags_with_credits() {
    let info = probe(
        "a.flac",
        json!({"format": {"tags": {
            "TITLE": "Slack Water", "ARTIST": "Mara Quill", "ARTISTS": "Mara Quill", "GENRE": "Folk;Ambient; Folk;",
            "ORIGINALDATE": "1974", "DATE": "1999-03-01", "COMPOSER": "Mara Quill;Teo Brandt", "LYRICIST": "Ines Roe",
            "PERFORMER": "Mara Quill;Teo Brandt (double bass);Ines Roe (drums (brushes))",
            "ARRANGER": "Teo Brandt", "MIXER": "Olu Hart"
        }}}),
    );
    let meta = info.metadata;
    // The original release wins over the reissue, and a lone year is January 1st.
    assert_eq!(meta.release_date, NaiveDate::from_ymd_opt(1974, 1, 1));
    assert_eq!(meta.year, Some(1974));
    assert_eq!(meta.artists, ["Mara Quill"]);
    assert_eq!(meta.genres, ["Folk", "Ambient"]);
    let people: Vec<_> = meta
        .people
        .iter()
        .map(|p| (p.name.as_str(), p.kind, p.role.as_deref()))
        .collect();
    assert_eq!(
        people,
        [
            ("Mara Quill", PersonKind::Composer, None),
            ("Teo Brandt", PersonKind::Composer, None),
            ("Ines Roe", PersonKind::Lyricist, None),
            ("Teo Brandt", PersonKind::Performer, Some("Double Bass")),
            ("Ines Roe", PersonKind::Performer, Some("Drums (brushes)")),
            ("Teo Brandt", PersonKind::Arranger, None),
            ("Olu Hart", PersonKind::Mixer, None),
        ]
    );
}

#[test]
fn release_date_formats() {
    for (tags, expected) in [
        (json!({"DATE": "2020-10-26"}), Some((2020, 10, 26))),
        (json!({"DATE": "2020-10"}), Some((2020, 10, 1))),
        (
            json!({"date": "2020-10-26T07:00:00Z"}),
            Some((2020, 10, 26)),
        ),
        (
            json!({"DATE": "sometime", "YEAR": "1987"}),
            Some((1987, 1, 1)),
        ),
        (json!({"DATE": "2020-13-01"}), None),
        (json!({"DATE": "0000"}), None),
    ] {
        let info = probe("a", json!({"format": {"tags": tags}}));
        let expected = expected.and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d));
        assert_eq!(info.metadata.release_date, expected, "{tags}");
    }
}

#[test]
fn chapters_are_listed() {
    let info = probe(
        "a.mkv",
        json!({"chapters": [
            {"id": 0, "start_time": "0.000000", "tags": {"title": "Arrival"}},
            {"id": 1, "start_time": "312.500000"}
        ]}),
    );
    let chapters: Vec<_> = info
        .chapters
        .iter()
        .map(|c| (c.start.as_millis(), c.title.as_deref()))
        .collect();
    assert_eq!(chapters, [(0, Some("Arrival")), (312_500, None)]);
}

#[test]
fn malformed_input() {
    let error = normalize("{\"streams\": [", "a.mkv").expect_err("truncated JSON");
    assert!(
        error
            .to_string()
            .starts_with("ffprobe returned malformed JSON")
    );
    // Valid JSON of the wrong shape is simply an empty result.
    for json in ["{}", "[]", "null", r#"{"streams": 3, "format": []}"#] {
        assert_eq!(
            normalize(json, "a.mkv").expect("valid JSON"),
            MediaInfo::default(),
            "{json}"
        );
    }
    let odd = probe(
        "a",
        json!({"streams": [{"codec_type": "audio", "channels": "2", "bit_rate": "N/A", "width": -1}]}),
    );
    assert_eq!(
        (odd.streams[0].channels, odd.streams[0].bitrate),
        (Some(2), None)
    );
}
