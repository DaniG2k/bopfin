use sable_encoding::media_stream::{
    DoviRecord, MediaStream, StreamKind, VideoRange, VideoRangeType as T,
};

fn some(text: &str) -> Option<String> {
    Some(text.into())
}

// -------------------------------------------------------------- resolutions

#[test]
fn resolution_labels() {
    let cases: &[(&str, &[(u32, u32)])] = &[
        ("144p", &[(256, 144)]),
        ("240p", &[(426, 240)]),
        ("360p", &[(576, 336), (624, 352), (640, 352), (640, 360)]),
        ("384p", &[(512, 384)]),
        ("404p", &[(704, 396), (720, 404)]),
        ("480p", &[(640, 480), (720, 480), (854, 480)]),
        ("540p", &[(960, 540), (960, 544)]),
        ("576p", &[(720, 576), (768, 576), (1024, 576)]),
        (
            "720p",
            &[
                (960, 720),
                (1280, 528),
                (1280, 532),
                (1280, 534),
                (1280, 536),
                (1280, 544),
                (1280, 690),
                (1280, 694),
                (1280, 696),
                (1280, 716),
                (1280, 718),
                (1280, 720),
            ],
        ),
        (
            "1080p",
            &[
                (1440, 1070),
                (1440, 1072),
                (1440, 1080),
                (1440, 1440),
                (1912, 792),
                (1916, 1076),
                (1918, 1080),
                (1920, 796),
                (1920, 800),
                (1920, 802),
                (1920, 804),
                (1920, 808),
                (1920, 816),
                (1920, 856),
                (1920, 960),
                (1920, 1024),
                (1920, 1040),
                (1920, 1070),
                (1920, 1072),
                (1920, 1080),
                (1920, 1440),
                (2560, 1080),
            ],
        ),
        (
            "4K",
            &[
                (3840, 1600),
                (3840, 1606),
                (3840, 1608),
                (3840, 2160),
                (4090, 3070),
                (4096, 3072),
            ],
        ),
        ("8K", &[(7680, 4320), (8190, 6140), (8192, 6144)]),
        // Not in the reference suite.
        ("1440p", &[(2560, 1440)]),
        ("1080p", &[(1080, 1920)]),
    ];
    for (label, sizes) in cases {
        for &(width, height) in *sizes {
            let mut stream = MediaStream {
                width: Some(width),
                height: Some(height),
                ..Default::default()
            };
            assert_eq!(
                stream.resolution_text().as_deref(),
                Some(*label),
                "{width}x{height}"
            );

            stream.is_interlaced = true;
            let interlaced = label.replace('p', "i");
            assert_eq!(
                stream.resolution_text(),
                Some(interlaced),
                "{width}x{height} interlaced"
            );
        }
    }
}

#[test]
fn resolution_label_needs_both_sides() {
    for (width, height) in [
        (None, None),
        (None, Some(0)),
        (Some(0), None),
        (Some(0), Some(0)),
        (Some(1920), None),
        (Some(9000), Some(9000)),
    ] {
        let stream = MediaStream {
            width,
            height,
            ..Default::default()
        };
        assert_eq!(stream.resolution_text(), None, "{width:?}x{height:?}");
    }
}

// ----------------------------------------------------------- display titles

#[test]
fn subtitle_display_titles() {
    let base = MediaStream {
        kind: StreamKind::Subtitle,
        ..Default::default()
    };
    let flagged = MediaStream {
        is_default: true,
        is_forced: true,
        codec: some("srt"),
        ..base.clone()
    };
    let cases = [
        (
            "English - Und - ASS",
            MediaStream {
                title: some("English"),
                language: some(""),
                codec: some("ass"),
                ..base.clone()
            },
        ),
        (
            "English - Und",
            MediaStream {
                title: some("English"),
                codec: some(""),
                ..base.clone()
            },
        ),
        (
            "English",
            MediaStream {
                title: some("English"),
                language: some("EN"),
                ..base.clone()
            },
        ),
        (
            "English - Default - Forced - SRT",
            MediaStream {
                title: some("English"),
                language: some("EN"),
                ..flagged.clone()
            },
        ),
        (
            "Signs - FR - Default - Forced - SRT - External",
            MediaStream {
                title: some("Signs"),
                language: some("FR"),
                is_external: true,
                ..flagged.clone()
            },
        ),
        (
            "Signs - FR - Hearing Impaired - Default - Forced - SRT",
            MediaStream {
                title: some("Signs"),
                language: some("FR"),
                is_hearing_impaired: true,
                ..flagged
            },
        ),
        ("Und", base.clone()),
        (
            "Und",
            MediaStream {
                language: some("und"),
                ..base.clone()
            },
        ),
        (
            "Eng - ASS",
            MediaStream {
                language: some("eng"),
                codec: some("ass"),
                ..base.clone()
            },
        ),
        (
            "Portuguese (Brazil) - SRT",
            MediaStream {
                language: some("pt-BR"),
                localized_language: some("Portuguese (Brazil)"),
                codec: some("srt"),
                ..base.clone()
            },
        ),
        // "FR" inside a word is not a mention of French.
        (
            "Safran - FR",
            MediaStream {
                title: some("Safran"),
                language: some("FR"),
                ..base
            },
        ),
    ];
    for (expected, stream) in cases {
        assert_eq!(stream.display_title(), expected);
    }
}

#[test]
fn audio_display_titles() {
    let base = MediaStream {
        kind: StreamKind::Audio,
        codec: some("aac"),
        ..Default::default()
    };
    let cases = [
        (
            "Cast - AAC - Default - External",
            MediaStream {
                title: some("Cast"),
                is_default: true,
                is_external: true,
                ..base.clone()
            },
        ),
        (
            "Korean - AAC - Stereo",
            MediaStream {
                language: some("kor"),
                localized_language: some("Korean"),
                channel_layout: some("stereo"),
                ..base.clone()
            },
        ),
        (
            "AAC - 5.1",
            MediaStream {
                channel_layout: some("5.1(side)"),
                channels: Some(6),
                ..base.clone()
            },
        ),
        (
            "AAC - 7.1",
            MediaStream {
                channels: Some(8),
                ..base.clone()
            },
        ),
        (
            "AAC - 3 ch",
            MediaStream {
                channels: Some(3),
                ..base
            },
        ),
    ];
    for (expected, stream) in cases {
        assert_eq!(stream.display_title(), expected);
    }
}

#[test]
fn video_display_titles() {
    let mut stream = MediaStream {
        width: Some(3840),
        height: Some(1600),
        codec: some("hevc"),
        ..Default::default()
    };
    assert_eq!(stream.display_title(), "4K - HEVC - SDR");
    stream.color_transfer = some("smpte2084");
    assert_eq!(stream.display_title(), "4K - HEVC - HDR10");
    stream.dovi = Some(dovi(5, 0));
    assert_eq!(stream.display_title(), "4K - HEVC - Dolby Vision");
}

#[test]
fn frame_rate_ignores_implausible_base_rates() {
    for (average, real, expected) in [
        (Some(23.976), Some(23.976), Some(23.976)),
        (Some(25.0), Some(1000.0), Some(25.0)),
        (None, Some(25.0), Some(25.0)),
        (Some(25.0), None, Some(25.0)),
        (None, None, None),
    ] {
        let stream = MediaStream {
            average_frame_rate: average,
            real_frame_rate: real,
            ..Default::default()
        };
        assert_eq!(stream.reference_frame_rate(), expected);
    }
}

#[test]
fn subtitle_codecs_are_text_or_image() {
    for (codec, text, image) in [
        ("subrip", true, false),
        ("ASS", true, false),
        ("mov_text", true, false),
        ("PGSSUB", false, true),
        ("DVDSUB", false, true),
        ("hdmv_pgs_subtitle", false, true),
        ("eia_608", false, false),
    ] {
        let mut stream = MediaStream {
            kind: StreamKind::Subtitle,
            codec: some(codec),
            ..Default::default()
        };
        assert_eq!(
            (stream.is_text_subtitle(), stream.is_image_subtitle()),
            (text, image),
            "{codec}"
        );
        stream.kind = StreamKind::Audio;
        assert!(!stream.is_text_subtitle() && !stream.is_image_subtitle());
    }
}

// ------------------------------------------------------------ dynamic range

const PQ: &str = "smpte2084";
const HLG: &str = "arib-std-b67";

fn dovi(profile: u8, bl_compatibility_id: u8) -> DoviRecord {
    DoviRecord {
        profile,
        bl_compatibility_id,
        rpu_present: true,
        bl_present: true,
        el_present: profile == 7,
        ..Default::default()
    }
}

fn dovi_stream(id: (u8, u8), colors: [Option<&str>; 3], hdr10_plus: bool) -> MediaStream {
    let [space, transfer, primaries] = colors.map(|c| c.map(String::from));
    MediaStream {
        dovi: Some(dovi(id.0, id.1)),
        color_space: space,
        color_transfer: transfer,
        color_primaries: primaries,
        hdr10_plus,
        ..Default::default()
    }
}

#[test]
fn dolby_vision_with_a_matching_base_layer() {
    for (id, transfer, plus, expected) in [
        ((7, 6), PQ, false, T::DoviWithEl),
        ((7, 6), PQ, true, T::DoviWithElHdr10Plus),
        ((8, 1), PQ, false, T::DoviWithHdr10),
        ((8, 1), PQ, true, T::DoviWithHdr10Plus),
        ((8, 4), HLG, false, T::DoviWithHlg),
        ((10, 1), PQ, false, T::DoviWithHdr10),
        ((10, 1), PQ, true, T::DoviWithHdr10Plus),
        ((10, 4), HLG, false, T::DoviWithHlg),
        ((8, 1), "SMPTE2084", false, T::DoviWithHdr10),
        ((8, 4), "ARIB-STD-B67", false, T::DoviWithHlg),
    ] {
        let stream = dovi_stream(id, [Some("BT2020NC"), Some(transfer), Some("BT2020")], plus);
        assert_eq!(
            stream.video_color_range(),
            (VideoRange::Hdr, expected),
            "{id:?} {transfer} {plus}"
        );
    }
}

#[test]
fn dolby_vision_with_contradictory_colours_reports_the_base_layer() {
    use VideoRange::{Hdr, Sdr};
    for (space, transfer, primaries, expected) in [
        (Some("bt709"), Some("bt709"), Some("bt709"), Sdr),
        (Some("bt2020nc"), Some("bt709"), Some("bt2020"), Sdr),
        (Some("bt2020nc"), None, Some("bt2020"), Sdr),
        (Some("bt2020nc"), Some(""), Some("bt2020"), Sdr),
        (Some("bt2020nc"), Some("unknown"), Some("bt2020"), Sdr),
        (Some("bt2020nc"), Some("bt2020-10"), Some("bt2020"), Sdr),
        (None, None, None, Sdr),
        (Some("bt709"), Some(PQ), Some("bt2020"), Hdr),
        (Some("bt2020nc"), Some(PQ), Some("bt709"), Hdr),
        (None, Some(PQ), Some("bt2020"), Hdr),
        (Some("bt2020nc"), Some(PQ), None, Hdr),
        (Some("bt709"), Some(HLG), Some("bt2020"), Hdr),
        (Some("bt2020nc"), Some(HLG), Some("bt709"), Hdr),
        (None, Some(HLG), Some("bt2020"), Hdr),
        (Some("bt2020nc"), Some(HLG), None, Hdr),
    ] {
        for id in [(7, 6), (8, 1), (8, 4), (10, 1), (10, 4)] {
            for plus in [false, true] {
                let stream = dovi_stream(id, [space, transfer, primaries], plus);
                assert_eq!(
                    stream.video_range(),
                    expected,
                    "{id:?} {space:?} {transfer:?} {primaries:?}"
                );
                assert_eq!(stream.video_range_type(), T::DoviInvalid);
            }
        }
    }
}

#[test]
fn dolby_vision_with_the_wrong_hdr_transfer_is_still_hdr() {
    for (id, transfer) in [
        ((7, 6), HLG),
        ((8, 1), HLG),
        ((8, 4), PQ),
        ((10, 1), HLG),
        ((10, 4), PQ),
        ((8, 2), PQ),
    ] {
        let stream = dovi_stream(id, [Some("bt2020nc"), Some(transfer), Some("bt2020")], true);
        assert_eq!(
            stream.video_color_range(),
            (VideoRange::Hdr, T::DoviInvalid),
            "{id:?}"
        );
    }
}

#[test]
fn dolby_vision_without_an_hdr_fallback() {
    for (id, transfer, expected) in [
        ((5, 0), None, (VideoRange::Hdr, T::Dovi)),
        ((10, 0), None, (VideoRange::Hdr, T::Dovi)),
        ((8, 2), Some("bt709"), (VideoRange::Sdr, T::DoviWithSdr)),
        ((10, 2), Some("bt709"), (VideoRange::Sdr, T::DoviWithSdr)),
    ] {
        let stream = dovi_stream(id, [Some("bt709"), transfer, Some("bt709")], false);
        assert_eq!(stream.video_color_range(), expected, "{id:?}");
    }
}

#[test]
fn dolby_vision_with_an_undefined_compatibility_id() {
    for (profile, transfer, expected) in [
        (8, None, VideoRange::Sdr),
        (8, Some("bt709"), VideoRange::Sdr),
        (8, Some(PQ), VideoRange::Hdr),
        (10, None, VideoRange::Sdr),
        (10, Some(HLG), VideoRange::Hdr),
    ] {
        let stream = dovi_stream(
            (profile, 6),
            [Some("bt2020nc"), transfer, Some("bt2020")],
            false,
        );
        assert_eq!(stream.video_color_range(), (expected, T::DoviInvalid));
    }
}

#[test]
fn ranges_without_dolby_vision() {
    for (transfer, plus, expected) in [
        (Some("bt709"), false, (VideoRange::Sdr, T::Sdr)),
        (None, false, (VideoRange::Sdr, T::Sdr)),
        (Some(PQ), false, (VideoRange::Hdr, T::Hdr10)),
        (Some(PQ), true, (VideoRange::Hdr, T::Hdr10Plus)),
        (Some(HLG), false, (VideoRange::Hdr, T::Hlg)),
    ] {
        let mut stream = MediaStream {
            color_transfer: transfer.map(Into::into),
            hdr10_plus: plus,
            ..Default::default()
        };
        assert_eq!(stream.video_color_range(), expected, "{transfer:?}");
        stream.kind = StreamKind::Audio;
        assert_eq!(
            stream.video_color_range(),
            (VideoRange::Unknown, T::Unknown)
        );
    }
}

#[test]
fn a_dolby_vision_tag_without_its_record_is_not_sdr() {
    let mut stream = MediaStream {
        codec_tag: some("dvh1"),
        ..Default::default()
    };
    assert_eq!(stream.video_color_range(), (VideoRange::Hdr, T::Dovi));
    stream.color_transfer = some(PQ);
    assert_eq!(stream.video_color_range(), (VideoRange::Hdr, T::Hdr10));
}
