use sable_encoding::{
    hls::SegmentFormat,
    media_stream::{MediaStream, StreamKind},
    probe::MediaInfo,
    stream_builder::{
        ClientProfile, ContainerHelper, PlaybackDecision as D, PlaybackPlan, PlaybackRequest,
        ResolutionLimit, ResolutionNormalizer, ResolutionRequest,
        StreamAction::{Copy, Encode},
        SubtitleDelivery, TranscodeReason as R, plan,
    },
};

// -------------------------------------------------------------- containers

#[test]
fn unrestricted_lists_contain_everything() {
    for list in [None, Some("")] {
        for input in [None, Some(""), Some("mp4")] {
            assert!(ContainerHelper::contains(list, input), "{list:?} {input:?}");
        }
    }
}

#[test]
fn container_lists() {
    for (list, input, expected) in [
        ("mp3,mpeg", Some("mp3"), true),
        ("mp3,mpeg,avi", Some("mp3,avi"), true),
        ("mp3,mpeg", Some("MP3"), true),
        ("mp3 , mpeg", Some("mpeg"), true),
        ("mp3,mpeg", Some("avi"), false),
        ("mp3,mpeg,avi", Some("mp4,jpg"), false),
        ("mp3,mpeg", None, false),
        ("mp3,mpeg", Some(""), false),
        (",mp3,", Some(",avi,"), false),
        // Negative lists.
        ("-mp3,mpeg", Some("avi"), true),
        ("-mp3,mpeg,avi", Some("mp4,jpg"), true),
        ("-mp3,mpeg", Some("mp3"), false),
        ("-mp3,mpeg,avi", Some("mpeg,avi"), false),
        ("-mp3", Some("mkv,mp3"), false),
        ("-,mp3,", Some(",mp3,"), false),
        ("-mp3", None, true),
    ] {
        assert_eq!(
            ContainerHelper::contains(Some(list), input),
            expected,
            "{list:?} {input:?}"
        );
    }
}

#[test]
fn split_container_lists() {
    for (list, negative, name, expected) in [
        (&["mp3", "mpeg"][..], false, "mpeg", true),
        (&["mp3", "mpeg", "avi"], false, "avi", true),
        (&["mp3", "", "avi"], false, "mp3", true),
        (&["mp3", "mpeg"], true, "avi", true),
        (&["mp3", "mpeg", "avi"], true, "mkv", true),
        (&["mp3", "", "avi"], true, "", true),
        (&["mp3", "mpeg"], false, "avi", false),
        (&["mp3", "mpeg", "avi"], false, "mkv", false),
        (&["mp3", "", "avi"], false, "", false),
        (&["mp3", "mpeg"], true, "mpeg", false),
        (&["mp3", "mpeg", "avi"], true, "mp3", false),
        (&["mp3", "", "avi"], true, "avi", false),
    ] {
        assert_eq!(
            ContainerHelper::matches(list, negative, name),
            expected,
            "{list:?} {negative} {name:?}"
        );
    }
}

// -------------------------------------------------------------- resolution

const FULL_HD: ResolutionLimit = ResolutionLimit {
    max_width: Some(1920),
    max_height: Some(1080),
};

fn limit(width: u32, height: u32) -> ResolutionLimit {
    ResolutionLimit {
        max_width: Some(width),
        max_height: Some(height),
    }
}

fn normalize(target_bitrate: u64, fps: Option<f32>) -> ResolutionLimit {
    ResolutionNormalizer::normalize(&ResolutionRequest {
        source_bitrate: None,
        target_bitrate,
        limit: FULL_HD,
        fps,
    })
}

#[test]
fn resolution_follows_the_bitrate() {
    for (bitrate, expected) in [
        (300_000, limit(426, 240)),
        (800_000, limit(640, 360)),
        (1_500_000, limit(854, 480)),
        (3_000_000, limit(1280, 720)),
        (8_000_000, FULL_HD),
        (80_000_000, FULL_HD),
    ] {
        assert_eq!(normalize(bitrate, None), expected, "{bitrate}");
    }
}

#[test]
fn invalid_frame_rates_use_the_reference_rate() {
    for fps in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            normalize(3_000_000, Some(fps)),
            normalize(3_000_000, None),
            "{fps}"
        );
    }
}

#[test]
fn frame_rate_shifts_the_bitrate_budget() {
    assert_eq!(normalize(80_000_000, Some(1.0)), FULL_HD);
    assert_eq!(normalize(u64::MAX, Some(0.001)), FULL_HD);
    assert_eq!(normalize(3_000_000, Some(60.0)), limit(854, 480));
    assert_eq!(normalize(3_000_000, Some(24.0)), FULL_HD);
}

#[test]
fn sources_within_the_budget_are_not_shrunk() {
    let request = ResolutionRequest {
        target_bitrate: 1_000_000,
        limit: FULL_HD,
        ..Default::default()
    };
    let with_source = |bitrate| {
        ResolutionNormalizer::normalize(&ResolutionRequest {
            source_bitrate: Some(bitrate),
            ..request
        })
    };
    assert_eq!(with_source(900_000), FULL_HD);
    assert_eq!(with_source(9_000_000), limit(854, 480));
    let open = ResolutionNormalizer::normalize(&ResolutionRequest {
        limit: ResolutionLimit::default(),
        ..request
    });
    assert_eq!(
        open,
        ResolutionLimit {
            max_width: Some(854),
            max_height: None
        }
    );
}

#[test]
fn output_dimensions_are_even_and_never_upscaled() {
    for (source, bounds, expected) in [
        ((1920, 1080), limit(1280, 720), (1280, 720)),
        ((1920, 800), limit(1280, 720), (1280, 532)),
        ((1440, 1080), limit(1280, 720), (960, 720)),
        ((1080, 1920), limit(1280, 720), (404, 720)),
        ((640, 480), limit(1920, 1080), (640, 480)),
        ((1365, 767), limit(1920, 1080), (1364, 766)),
        ((853, 480), ResolutionLimit::default(), (852, 480)),
        ((1920, 1080), limit(0, 0), (1920, 1080)),
        ((1, 1), ResolutionLimit::default(), (2, 2)),
        ((4000, 10), limit(426, 240), (426, 2)),
    ] {
        assert_eq!(
            ResolutionNormalizer::fit(source.0, source.1, bounds),
            expected,
            "{source:?} {bounds:?}"
        );
    }
    for width in 1..200 {
        for height in [1, 99, 101, 1079] {
            let (w, h) = ResolutionNormalizer::fit(width, height, limit(101, 77));
            assert!(
                w % 2 == 0 && h % 2 == 0 && (2..=102).contains(&w) && (2..=78).contains(&h),
                "{width}x{height}"
            );
        }
    }
    assert_eq!(ResolutionNormalizer::even(1281, 721), (1280, 720));
}

// --------------------------------------------------------------- decisions

fn stream(index: u32, kind: StreamKind, codec: &str) -> MediaStream {
    MediaStream {
        index,
        kind,
        codec: Some(codec.into()),
        ..Default::default()
    }
}

/// One video track followed by audio tracks, the first being the default.
fn movie(container: &str, video: &str, audio: &[&str]) -> MediaInfo {
    let mut streams = vec![stream(0, StreamKind::Video, video)];
    streams.extend(
        audio
            .iter()
            .zip(1..)
            .map(|(codec, index)| stream(index, StreamKind::Audio, codec)),
    );
    if let Some(first) = streams.get_mut(1) {
        first.is_default = true;
    }
    MediaInfo {
        container: Some(container.into()),
        streams,
        ..Default::default()
    }
}

fn browser_plan(media: &MediaInfo) -> PlaybackPlan {
    plan(
        media,
        &ClientProfile::browser(),
        &PlaybackRequest::default(),
    )
}

#[test]
fn browser_decisions_by_container_and_codec() {
    use R::*;
    let mp4 = "mov,mp4,m4a,3gp,3g2,mj2";
    for (container, video, audio, decision, reasons) in [
        // Native.
        (mp4, "h264", "aac", D::DirectPlay, &[][..]),
        (mp4, "av1", "opus", D::DirectPlay, &[]),
        ("mkv,webm", "vp8", "vorbis", D::DirectPlay, &[]),
        ("mkv,webm", "vp9", "opus", D::DirectPlay, &[]),
        // Right codecs, wrong box.
        ("mkv", "h264", "aac", D::Remux, &[ContainerNotSupported]),
        ("mkv", "vp9", "aac", D::Remux, &[ContainerNotSupported]),
        ("ts", "h264", "aac", D::Remux, &[ContainerNotSupported]),
        // Audio only has to be re-encoded.
        (mp4, "h264", "ac3", D::Transcode, &[AudioCodecNotSupported]),
        (
            "mkv",
            "h264",
            "ac3",
            D::Transcode,
            &[ContainerNotSupported, AudioCodecNotSupported],
        ),
        (
            "mkv",
            "vp9",
            "ac3",
            D::Transcode,
            &[ContainerNotSupported, AudioCodecNotSupported],
        ),
        // HEVC.
        (
            "mkv",
            "hevc",
            "aac",
            D::Transcode,
            &[ContainerNotSupported, VideoCodecNotSupported],
        ),
        (
            "mkv",
            "hevc",
            "eac3",
            D::Transcode,
            &[
                ContainerNotSupported,
                VideoCodecNotSupported,
                AudioCodecNotSupported,
            ],
        ),
        (mp4, "hevc", "aac", D::Transcode, &[VideoCodecNotSupported]),
        (
            mp4,
            "hevc",
            "ac3",
            D::Transcode,
            &[VideoCodecNotSupported, AudioCodecNotSupported],
        ),
        // Legacy containers are re-encoded even when the codecs are fine.
        (
            "avi",
            "mpeg4",
            "mp3",
            D::Transcode,
            &[
                ContainerNotSupported,
                UnreliableTimestamps,
                VideoCodecNotSupported,
            ],
        ),
        (
            "avi",
            "h264",
            "mp3",
            D::Transcode,
            &[ContainerNotSupported, UnreliableTimestamps],
        ),
        (
            "ogm",
            "mpeg4",
            "mp3",
            D::Transcode,
            &[
                ContainerNotSupported,
                UnreliableTimestamps,
                VideoCodecNotSupported,
            ],
        ),
        (
            "ogm",
            "h264",
            "aac",
            D::Transcode,
            &[ContainerNotSupported, UnreliableTimestamps],
        ),
        (
            "ogg",
            "h264",
            "aac",
            D::Transcode,
            &[ContainerNotSupported, UnreliableTimestamps],
        ),
    ] {
        let plan = browser_plan(&movie(container, video, &[audio]));
        assert_eq!(
            (plan.decision, plan.reasons.as_slice()),
            (decision, reasons),
            "{container} {video} {audio}"
        );
        assert_eq!(plan.segments.is_none(), decision == D::DirectPlay);
    }
}

#[test]
fn quick_browser_decisions() {
    for (container, video, audio, expected) in [
        ("mp4", Some("h264"), Some("aac"), D::DirectPlay),
        (".MP4", Some("H264"), Some("AAC"), D::DirectPlay),
        ("webm", Some("vp9"), Some("opus"), D::DirectPlay),
        ("mkv", Some("h264"), Some("aac"), D::Remux),
        ("mkv", Some("hevc"), Some("aac"), D::Transcode),
        ("mkv", Some("h265"), Some("aac"), D::Transcode),
        ("avi", Some("mpeg4"), Some("mp3"), D::Transcode),
        ("avi", Some("h264"), None, D::Transcode),
        ("ogm", Some("mpeg4"), Some("vorbis"), D::Transcode),
        ("ogv", Some("theora"), Some("vorbis"), D::Transcode),
        ("mp3", None, Some("mp3"), D::DirectPlay),
        ("flac", None, Some("flac"), D::DirectPlay),
        ("m4a", None, Some("aac"), D::DirectPlay),
        ("m4a", None, Some("alac"), D::Transcode),
        ("opus", None, Some("opus"), D::DirectPlay),
        ("ogg", None, Some("vorbis"), D::DirectPlay),
        ("wma", None, Some("wmav2"), D::Transcode),
        ("mp4", None, None, D::DirectPlay),
        ("xyz", None, None, D::Transcode),
    ] {
        assert_eq!(
            D::for_browser(container, video, audio),
            expected,
            "{container} {video:?} {audio:?}"
        );
    }
}

#[test]
fn manifests_are_never_played_directly() {
    let mut client = ClientProfile::browser();
    client.direct_play[0]
        .containers
        .push_str(",hls,applehttp,dash");
    for (container, direct) in [
        ("hls", false),
        ("hls,applehttp", false),
        ("applehttp", false),
        ("dash", false),
        ("mp4", true),
    ] {
        let plan = plan(
            &movie(container, "h264", &["aac"]),
            &client,
            &PlaybackRequest::default(),
        );
        assert_eq!(plan.decision == D::DirectPlay, direct, "{container}");
    }
}

#[test]
fn each_stream_is_copied_when_possible() {
    for (container, video, audio, expected) in [
        ("mkv", "h264", "aac", (Copy, Copy, SegmentFormat::MpegTs)),
        ("mkv", "h264", "ac3", (Copy, Encode, SegmentFormat::MpegTs)),
        ("mkv", "hevc", "aac", (Encode, Copy, SegmentFormat::MpegTs)),
        // These codecs do not fit in MPEG-TS for browsers.
        ("mkv", "vp9", "aac", (Copy, Copy, SegmentFormat::Fmp4)),
        ("mkv", "h264", "flac", (Copy, Copy, SegmentFormat::Fmp4)),
        (
            "avi",
            "h264",
            "mp3",
            (Encode, Encode, SegmentFormat::MpegTs),
        ),
    ] {
        let plan = browser_plan(&movie(container, video, &[audio]));
        let (v, a, segments) = expected;
        assert_eq!(
            (plan.video, plan.audio, plan.segments),
            (Some(v), Some(a), Some(segments)),
            "{container} {video} {audio}"
        );
    }
}

#[test]
fn hevc_capable_clients() {
    let client = ClientProfile::browser().with_hevc();
    let decide = |container, audio| {
        plan(
            &movie(container, "hevc", &[audio]),
            &client,
            &PlaybackRequest::default(),
        )
    };
    assert_eq!(decide("mp4", "aac").decision, D::DirectPlay);
    let remux = decide("mkv", "aac");
    assert_eq!(
        (remux.decision, remux.segments),
        (D::Remux, Some(SegmentFormat::Fmp4))
    );
    assert_eq!(decide("mkv", "eac3").video, Some(Copy));
    assert_eq!(decide("avi", "aac").decision, D::Transcode);
}

#[test]
fn audio_track_selection() {
    let mut media = movie("mp4", "h264", &["ac3", "aac"]);
    assert_eq!(browser_plan(&media).reasons, [R::AudioCodecNotSupported]);

    // Browsers cannot switch tracks, so a later one has to be remuxed first.
    let request = PlaybackRequest {
        audio_index: Some(2),
        ..Default::default()
    };
    let chosen = plan(&media, &ClientProfile::browser(), &request);
    assert_eq!((chosen.decision, chosen.audio_index), (D::Remux, Some(2)));
    assert_eq!(chosen.reasons, [R::SecondaryAudioNotSupported]);

    let capable = ClientProfile {
        secondary_audio: true,
        ..ClientProfile::browser()
    };
    assert_eq!(plan(&media, &capable, &request).decision, D::DirectPlay);

    media.streams[1].is_default = false;
    media.streams[2].is_default = true;
    assert_eq!(browser_plan(&media).audio_index, Some(2));
    let unknown = PlaybackRequest {
        audio_index: Some(99),
        ..Default::default()
    };
    assert_eq!(plan(&media, &capable, &unknown).audio_index, Some(2));

    media.streams[2].is_external = true;
    assert_eq!(browser_plan(&media).reasons, [R::AudioIsExternal]);
    assert_eq!(browser_plan(&media).decision, D::Remux);
}

#[test]
fn video_properties_can_force_an_encode() {
    let check = |change: fn(&mut MediaStream), reason| {
        let mut media = movie("mp4", "h264", &["aac"]);
        change(&mut media.streams[0]);
        let plan = browser_plan(&media);
        assert_eq!(
            (plan.decision, plan.video, plan.audio),
            (D::Transcode, Some(Encode), Some(Copy)),
            "{reason:?}"
        );
        assert_eq!(plan.reasons, [reason]);
    };
    check(|v| v.bit_depth = Some(10), R::VideoProfileNotSupported);
    check(
        |v| v.pixel_format = Some("yuv444p".into()),
        R::VideoProfileNotSupported,
    );
    check(
        |v| v.color_transfer = Some("smpte2084".into()),
        R::VideoRangeNotSupported,
    );
    check(
        |v| v.codec_tag = Some("dvh1".into()),
        R::VideoRangeNotSupported,
    );
    check(|v| v.is_interlaced = true, R::InterlacedVideoNotSupported);
}

#[test]
fn hdr_needs_an_hdr_client() {
    let mut media = movie("mp4", "hevc", &["aac"]);
    media.streams[0].color_transfer = Some("arib-std-b67".into());
    media.streams[0].bit_depth = Some(10);
    let sdr = ClientProfile::browser().with_hevc();
    let request = PlaybackRequest::default();
    assert_eq!(
        plan(&media, &sdr, &request).reasons,
        [R::VideoRangeNotSupported]
    );
    assert_eq!(
        plan(&media, &sdr.with_hdr(), &request).decision,
        D::DirectPlay
    );
}

#[test]
fn limits_shrink_the_output() {
    let mut media = movie("mp4", "h264", &["aac"]);
    (media.streams[0].width, media.streams[0].height) = (Some(1920), Some(804));
    media.streams[0].bitrate = Some(9_800_000);
    media.bitrate = Some(10_000_000);

    let request = PlaybackRequest {
        max_bitrate: Some(3_000_000),
        ..Default::default()
    };
    let limited = plan(&media, &ClientProfile::browser(), &request);
    assert_eq!(limited.reasons, [R::BitrateExceedsLimit]);
    assert_eq!(
        (limited.video, limited.output_size),
        (Some(Encode), Some((1280, 536)))
    );

    let roomy = PlaybackRequest {
        max_bitrate: Some(20_000_000),
        ..Default::default()
    };
    assert_eq!(
        plan(&media, &ClientProfile::browser(), &roomy).decision,
        D::DirectPlay
    );
    // The stricter of the two limits applies.
    let capped = ClientProfile {
        max_bitrate: Some(5_000_000),
        ..ClientProfile::browser()
    };
    assert_eq!(
        plan(&media, &capped, &roomy).reasons,
        [R::BitrateExceedsLimit]
    );

    let small = ClientProfile {
        max_width: Some(1280),
        max_height: Some(720),
        ..ClientProfile::browser()
    };
    let shrunk = plan(&media, &small, &PlaybackRequest::default());
    assert_eq!(shrunk.reasons, [R::VideoResolutionNotSupported]);
    assert_eq!(shrunk.output_size, Some((1280, 536)));

    let stereo = ClientProfile {
        max_audio_channels: Some(2),
        ..ClientProfile::browser()
    };
    media.streams[1].channels = Some(6);
    let downmix = plan(&media, &stereo, &PlaybackRequest::default());
    assert_eq!(
        (downmix.reasons.as_slice(), downmix.video),
        (&[R::AudioChannelsNotSupported][..], Some(Copy))
    );
    assert_eq!(downmix.audio, Some(Encode));
}

#[test]
fn subtitles_are_burned_in_only_when_they_are_images() {
    for (codec, delivery, decision) in [
        ("subrip", SubtitleDelivery::WebVtt, D::DirectPlay),
        ("ass", SubtitleDelivery::WebVtt, D::DirectPlay),
        ("mov_text", SubtitleDelivery::WebVtt, D::DirectPlay),
        ("PGSSUB", SubtitleDelivery::BurnIn, D::Transcode),
        ("dvd_subtitle", SubtitleDelivery::BurnIn, D::Transcode),
        ("eia_608", SubtitleDelivery::Unsupported, D::DirectPlay),
    ] {
        let mut media = movie("mp4", "h264", &["aac"]);
        media.streams.push(stream(2, StreamKind::Subtitle, codec));
        assert_eq!(browser_plan(&media).subtitles, None);

        let request = PlaybackRequest {
            subtitle_index: Some(2),
            ..Default::default()
        };
        let chosen = plan(&media, &ClientProfile::browser(), &request);
        assert_eq!(
            (chosen.subtitles, chosen.decision),
            (Some(delivery), decision),
            "{codec}"
        );
    }
}

#[test]
fn cover_art_does_not_turn_music_into_video() {
    let media = MediaInfo {
        container: Some("flac".into()),
        streams: vec![
            stream(0, StreamKind::Audio, "flac"),
            stream(1, StreamKind::EmbeddedImage, "mjpeg"),
        ],
        ..Default::default()
    };
    let plan = browser_plan(&media);
    assert_eq!((plan.decision, plan.video), (D::DirectPlay, None));
}
