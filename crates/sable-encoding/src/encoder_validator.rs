//! Understands the text printed by `ffmpeg -version`, `-encoders` and `-hwaccels`.

use std::{collections::BTreeSet, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

pub const MINIMUM_VERSION: Version = Version::new(4, 4, 0);

/// Library versions shipped with [`MINIMUM_VERSION`]. libpostproc is left out
/// because FFmpeg 8 no longer includes it.
const MINIMUM_LIBRARIES: &[(&str, (u32, u32))] = &[
    ("libavutil", (56, 70)),
    ("libavcodec", (58, 134)),
    ("libavformat", (58, 76)),
    ("libavdevice", (58, 13)),
    ("libavfilter", (7, 110)),
    ("libswscale", (5, 9)),
    ("libswresample", (3, 9)),
];

/// FFmpeg version from `ffmpeg -version`.
///
/// Git snapshots carry no release number. For those the library versions are
/// checked instead, and [`MINIMUM_VERSION`] is returned when all are new
/// enough, meaning "at least that".
pub fn parse_version(output: &str) -> Option<Version> {
    // Two digits at most, so that dated snapshots ("2024-03-17-git") do not match.
    let release = pattern!(r"(?m)^ffmpeg version n?(\d{1,2})(?:\.(\d+))?(?:\.(\d+))?(?:\D|$)");
    if let Some(found) = release.captures(output) {
        let part = |i| found.get(i).map_or(Some(0), |m| m.as_str().parse().ok());
        return Some(Version::new(part(1)?, part(2)?, part(3)?));
    }
    let library = pattern!(r"(?m)^\s*(lib\w+)\s+(\d+)\.\s*(\d+)\.\s*\d+");
    let found: Vec<(&str, (u32, u32))> = library
        .captures_iter(output)
        .filter_map(|c| Some((c.get(1)?.as_str(), (c[2].parse().ok()?, c[3].parse().ok()?))))
        .collect();
    MINIMUM_LIBRARIES
        .iter()
        .all(|(name, minimum)| {
            found
                .iter()
                .any(|(n, version)| n == name && version >= minimum)
        })
        .then_some(MINIMUM_VERSION)
}

/// Whether this build is recent enough to use.
pub fn is_supported_version(output: &str) -> bool {
    parse_version(output).is_some_and(|version| version >= MINIMUM_VERSION)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HardwareAcceleration {
    Vaapi,
    Qsv,
    Nvenc,
    VideoToolbox,
}

impl HardwareAcceleration {
    pub const ALL: [Self; 4] = [Self::Vaapi, Self::Qsv, Self::Nvenc, Self::VideoToolbox];

    /// Suffix of the encoder names, as in `h264_vaapi`.
    pub fn encoder_suffix(self) -> &'static str {
        match self {
            Self::Vaapi => "vaapi",
            Self::Qsv => "qsv",
            Self::Nvenc => "nvenc",
            Self::VideoToolbox => "videotoolbox",
        }
    }

    /// Name for `-hwaccel`. NVIDIA decodes through CUDA.
    pub fn hwaccel_name(self) -> &'static str {
        match self {
            Self::Nvenc => "cuda",
            other => other.encoder_suffix(),
        }
    }
}

/// What an FFmpeg build was compiled with. This does not prove the matching
/// device exists, so probe a hardware encoder before relying on it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EncoderCapabilities {
    encoders: BTreeSet<String>,
    hwaccels: BTreeSet<String>,
}

impl EncoderCapabilities {
    pub fn parse(encoders_output: &str, hwaccels_output: &str) -> Self {
        Self {
            encoders: parse_encoders(encoders_output),
            hwaccels: parse_hwaccels(hwaccels_output),
        }
    }

    /// Exact encoder name, e.g. `libx264`, `libopus`, `aac` or `h264_qsv`.
    pub fn has_encoder(&self, name: &str) -> bool {
        self.encoders.contains(name)
    }

    pub fn can_decode_with(&self, hardware: HardwareAcceleration) -> bool {
        self.hwaccels.contains(hardware.hwaccel_name())
    }

    /// The hardware encoder for `codec` (`h264`, `hevc`, `av1`), if built in.
    pub fn hardware_encoder(&self, codec: &str, hardware: HardwareAcceleration) -> Option<&str> {
        self.encoders
            .get(&format!("{codec}_{}", hardware.encoder_suffix()))
            .map(String::as_str)
    }

    /// Every hardware API with an encoder for `codec`.
    pub fn hardware_for(&self, codec: &str) -> Vec<HardwareAcceleration> {
        HardwareAcceleration::ALL
            .into_iter()
            .filter(|hardware| self.hardware_encoder(codec, *hardware).is_some())
            .collect()
    }
}

/// Encoder names from `ffmpeg -encoders`, skipping the flag legend.
pub fn parse_encoders(output: &str) -> BTreeSet<String> {
    pattern!(r"(?m)^\s*[VAS][F.][S.][X.][B.][D.]\s+([\w-]+)")
        .captures_iter(output)
        .map(|c| c[1].to_string())
        .collect()
}

/// Method names from `ffmpeg -hwaccels`.
pub fn parse_hwaccels(output: &str) -> BTreeSet<String> {
    output
        .lines()
        .map(str::trim)
        .skip_while(|line| !line.eq_ignore_ascii_case("Hardware acceleration methods:"))
        .skip(1)
        .filter(|line| !line.is_empty() && !line.contains(char::is_whitespace))
        .map(str::to_ascii_lowercase)
        .collect()
}
