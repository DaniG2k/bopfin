use sable_encoding::encoder_validator::{
    EncoderCapabilities, HardwareAcceleration as Hw, Version, is_supported_version, parse_encoders,
    parse_hwaccels, parse_version,
};

/// `ffmpeg -version` output with the given banner and library versions.
fn banner(version: &str, libraries: &[(&str, u32, u32)]) -> String {
    let mut out = format!(
        "ffmpeg version {version} Copyright (c) 2000-2026 the FFmpeg developers\nbuilt with gcc 14.2.0\nconfiguration: --enable-gpl --enable-libx264\n"
    );
    for (name, major, minor) in libraries {
        out += &format!("{name:<14} {major:>2}.{minor:>3}.100 / {major:>2}.{minor:>3}.100\n");
    }
    out
}

const LIBS_4_4: [(&str, u32, u32); 8] = [
    ("libavutil", 56, 70),
    ("libavcodec", 58, 134),
    ("libavformat", 58, 76),
    ("libavdevice", 58, 13),
    ("libavfilter", 7, 110),
    ("libswscale", 5, 9),
    ("libswresample", 3, 9),
    ("libpostproc", 55, 9),
];
const LIBS_8_WITHOUT_POSTPROC: [(&str, u32, u32); 7] = [
    ("libavutil", 60, 26),
    ("libavcodec", 62, 28),
    ("libavformat", 62, 12),
    ("libavdevice", 62, 3),
    ("libavfilter", 11, 14),
    ("libswscale", 9, 5),
    ("libswresample", 6, 3),
];
const LIBS_4_0: [(&str, u32, u32); 8] = [
    ("libavutil", 56, 9),
    ("libavcodec", 58, 14),
    ("libavformat", 58, 10),
    ("libavdevice", 58, 2),
    ("libavfilter", 7, 13),
    ("libswscale", 5, 0),
    ("libswresample", 3, 0),
    ("libpostproc", 55, 0),
];

#[test]
fn release_versions_come_from_the_banner() {
    for (version, expected, supported) in [
        ("7.0.1-Sable", Version::new(7, 0, 1), true),
        (
            "n6.1.1-16-g0a1b2c3d4e-20240317",
            Version::new(6, 1, 1),
            true,
        ),
        ("6.0-Sable", Version::new(6, 0, 0), true),
        ("5.1.2-Sable", Version::new(5, 1, 2), true),
        ("4.4-Sable", Version::new(4, 4, 0), true),
        ("n4.3.2-Sable", Version::new(4, 3, 2), false),
        ("9.1", Version::new(9, 1, 0), true),
        (
            "10.0.12-full_build-www.example.org",
            Version::new(10, 0, 12),
            true,
        ),
        ("7.1.1-1ubuntu4", Version::new(7, 1, 1), true),
    ] {
        // Old libraries on purpose: the banner wins.
        let output = banner(version, &LIBS_4_0);
        assert_eq!(parse_version(&output), Some(expected), "{version}");
        assert_eq!(is_supported_version(&output), supported, "{version}");
    }
}

#[test]
fn git_snapshots_are_judged_by_library_versions() {
    let minimum = Some(Version::new(4, 4, 0));
    let mut one_library_behind = LIBS_4_4;
    one_library_behind[4].2 -= 1;
    for (version, libraries, expected) in [
        ("N-g0123456789-20240317", &LIBS_4_4[..], minimum),
        ("N-130000-gdeadbeef", &LIBS_8_WITHOUT_POSTPROC, minimum),
        (
            "2024-03-17-git-0123456789-full_build",
            &LIBS_8_WITHOUT_POSTPROC,
            minimum,
        ),
        ("N-45000-g0123456789-static", &LIBS_4_0, None),
        ("N-45000-g0123456789", &one_library_behind, None),
        ("N-45000-g0123456789", &LIBS_4_4[..3], None),
    ] {
        let output = banner(version, libraries);
        assert_eq!(parse_version(&output), expected, "{version}");
        assert_eq!(
            is_supported_version(&output),
            expected.is_some(),
            "{version}"
        );
    }
}

#[test]
fn unrelated_output_has_no_version() {
    for output in [
        "",
        "zsh: command not found: ffmpeg",
        "ffprobe version 7.0 Copyright",
    ] {
        assert_eq!(parse_version(output), None, "{output}");
        assert!(!is_supported_version(output));
    }
    assert_eq!(
        parse_version(&banner("6.1.1", &[]).replace('\n', "\r\n")),
        Some(Version::new(6, 1, 1))
    );
    assert_eq!(Version::new(7, 0, 1).to_string(), "7.0.1");
}

const ENCODERS: &str = "Encoders:
 V..... = Video
 A..... = Audio
 S..... = Subtitle
 .F.... = Frame-level multithreading
 ..S... = Slice-level multithreading
 ...X.. = Codec is experimental
 ....B. = Supports draw_horiz_band
 .....D = Supports direct rendering method 1
 ------
 V....D libx264              libx264 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (codec h264)
 V....D h264_nvenc           NVIDIA NVENC H.264 encoder (codec h264)
 V..... h264_qsv             H.264 (Intel Quick Sync Video acceleration) (codec h264)
 V....D h264_vaapi           H.264/AVC (VAAPI) (codec h264)
 V....D hevc_vaapi           H.265/HEVC (VAAPI) (codec hevc)
 VF...D png                  PNG (Portable Network Graphics) image
 A....D aac                  AAC (Advanced Audio Coding)
 A..X.D opus                 Opus
 A....D libopus              libopus Opus (codec opus)
 S..... webvtt               WebVTT subtitle
";

const HWACCELS: &str = "Hardware acceleration methods:\ncuda\nvaapi\nqsv\n\n";

#[test]
fn encoders_are_listed_without_the_legend() {
    let encoders = parse_encoders(ENCODERS);
    assert_eq!(encoders.len(), 10);
    assert!(!encoders.contains("Video"));
    assert_eq!(parse_encoders(&ENCODERS.replace('\n', "\r\n")), encoders);
    assert!(parse_encoders("").is_empty());
}

#[test]
fn hwaccels_follow_the_heading() {
    let expected = ["cuda", "qsv", "vaapi"].map(String::from);
    assert!(parse_hwaccels(HWACCELS).into_iter().eq(expected.clone()));
    let noisy = format!(
        "ffmpeg version 7.0\nsome warning\n{}",
        HWACCELS.replace('\n', "\r\n")
    );
    assert!(parse_hwaccels(&noisy).into_iter().eq(expected));
    assert!(parse_hwaccels("Hardware acceleration methods:\n").is_empty());
}

#[test]
fn capabilities_answer_by_encoder_and_hardware() {
    let linux = EncoderCapabilities::parse(ENCODERS, HWACCELS);
    for name in [
        "libx264",
        "libopus",
        "aac",
        "h264_nvenc",
        "h264_qsv",
        "h264_vaapi",
    ] {
        assert!(linux.has_encoder(name), "{name}");
    }
    for name in ["libx265", "h264_videotoolbox", "x264", ""] {
        assert!(!linux.has_encoder(name), "{name}");
    }
    assert_eq!(linux.hardware_for("h264"), [Hw::Vaapi, Hw::Qsv, Hw::Nvenc]);
    assert_eq!(linux.hardware_for("hevc"), [Hw::Vaapi]);
    assert_eq!(
        linux.hardware_encoder("hevc", Hw::Vaapi),
        Some("hevc_vaapi")
    );
    assert_eq!(linux.hardware_encoder("hevc", Hw::Nvenc), None);
    // NVIDIA shows up as "cuda" on the decoding side.
    assert!(
        linux.can_decode_with(Hw::Nvenc)
            && linux.can_decode_with(Hw::Vaapi)
            && linux.can_decode_with(Hw::Qsv)
    );
    assert!(!linux.can_decode_with(Hw::VideoToolbox));

    let mac = EncoderCapabilities::parse(
        " V....D h264_videotoolbox    VideoToolbox H.264 Encoder (codec h264)\n",
        "Hardware acceleration methods:\nvideotoolbox\n",
    );
    assert_eq!(mac.hardware_for("h264"), [Hw::VideoToolbox]);
    assert!(mac.can_decode_with(Hw::VideoToolbox));
    assert!(!mac.has_encoder("libx264"));
    assert_eq!(EncoderCapabilities::default().hardware_for("h264"), []);
}
