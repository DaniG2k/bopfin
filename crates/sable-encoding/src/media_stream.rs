//! A normalized elementary stream and the facts derived from it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    #[default]
    Video,
    Audio,
    Subtitle,
    /// Cover art and other still pictures carried as a "video" stream.
    EmbeddedImage,
    Data,
}

/// Broad dynamic range. `Unknown` only applies to streams that are not video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoRange {
    Unknown,
    Sdr,
    Hdr,
}

/// Exact dynamic range signalling, including Dolby Vision base layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoRangeType {
    Unknown,
    Sdr,
    Hdr10,
    Hdr10Plus,
    Hlg,
    /// Dolby Vision with no base layer other players can display correctly.
    Dovi,
    DoviWithHdr10,
    DoviWithHdr10Plus,
    DoviWithHlg,
    DoviWithSdr,
    /// Dual-layer (profile 7) with an HDR10 base layer.
    DoviWithEl,
    DoviWithElHdr10Plus,
    /// The Dolby Vision record contradicts the colour signalling.
    DoviInvalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialFormat {
    #[default]
    None,
    DolbyAtmos,
    DtsX,
}

/// Dolby Vision decoder configuration record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DoviRecord {
    pub version_major: u8,
    pub version_minor: u8,
    pub profile: u8,
    pub level: u8,
    pub rpu_present: bool,
    pub el_present: bool,
    pub bl_present: bool,
    pub bl_compatibility_id: u8,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MediaStream {
    pub index: u32,
    pub kind: StreamKind,
    pub codec: Option<String>,
    pub codec_tag: Option<String>,
    /// RFC 6381 codec string, when ffprobe is new enough to report it.
    pub mime_codec: Option<String>,
    pub profile: Option<String>,
    pub level: Option<u32>,
    pub bitrate: Option<u64>,
    pub time_base: Option<String>,
    pub codec_time_base: Option<String>,

    pub title: Option<String>,
    pub language: Option<String>,
    /// Display name for `language`, when the caller has one.
    pub localized_language: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
    pub is_original: bool,
    pub is_hearing_impaired: bool,
    pub is_external: bool,

    pub width: Option<u32>,
    pub height: Option<u32>,
    pub aspect_ratio: Option<String>,
    pub is_anamorphic: bool,
    pub is_interlaced: bool,
    pub average_frame_rate: Option<f32>,
    pub real_frame_rate: Option<f32>,
    pub pixel_format: Option<String>,
    pub bit_depth: Option<u32>,
    pub ref_frames: Option<u32>,
    pub rotation: Option<i32>,
    /// Whether H.264 is stored length-prefixed (`avcC`) instead of Annex B.
    pub is_avc: Option<bool>,
    pub nal_length_size: Option<String>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub dovi: Option<DoviRecord>,
    pub hdr10_plus: bool,

    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub sample_rate: Option<u32>,
    pub spatial_format: SpatialFormat,
}

/// Largest frame that still carries each label. Widths go first so that
/// letterboxed and pillarboxed encodes keep the label of their source format.
const RESOLUTIONS: &[(u32, u32, u32)] = &[
    (256, 144, 144),
    (426, 240, 240),
    (640, 360, 360),
    (682, 384, 384),
    (720, 404, 404),
    (854, 480, 480),
    (960, 544, 540),
    (1024, 576, 576),
    (1280, 962, 720),
    (1920, 1440, 1080),
    (2560, 1080, 1080),
    (2560, 1440, 1440),
    (4096, 3072, 2160),
    (8192, 6144, 4320),
];

const TEXT_SUBTITLES: &[&str] = &[
    "ass", "mov_text", "srt", "ssa", "subrip", "text", "ttml", "vtt", "webvtt",
];
const IMAGE_SUBTITLES: &[&str] = &[
    "dvb_subtitle",
    "dvbsub",
    "dvd_subtitle",
    "dvdsub",
    "hdmv_pgs_subtitle",
    "pgs",
    "pgssub",
    "xsub",
];

impl MediaStream {
    pub fn is_text_subtitle(&self) -> bool {
        self.kind == StreamKind::Subtitle && self.codec_in(TEXT_SUBTITLES)
    }

    pub fn is_image_subtitle(&self) -> bool {
        self.kind == StreamKind::Subtitle && self.codec_in(IMAGE_SUBTITLES)
    }

    fn codec_in(&self, codecs: &[&str]) -> bool {
        self.codec
            .as_deref()
            .is_some_and(|codec| codecs.iter().any(|c| c.eq_ignore_ascii_case(codec)))
    }

    /// Frame rate to plan with. `r_frame_rate` is ffprobe's guess at a common
    /// time base, so variable-rate files can report absurd values such as 1000.
    pub fn reference_frame_rate(&self) -> Option<f32> {
        match (self.average_frame_rate, self.real_frame_rate) {
            (Some(average), Some(real)) if real > average * 1.5 => Some(average),
            (average, real) => real.or(average),
        }
    }

    pub fn video_range(&self) -> VideoRange {
        self.video_color_range().0
    }

    pub fn video_range_type(&self) -> VideoRangeType {
        self.video_color_range().1
    }

    pub fn video_color_range(&self) -> (VideoRange, VideoRangeType) {
        use VideoRangeType as T;

        if self.kind != StreamKind::Video {
            return (VideoRange::Unknown, T::Unknown);
        }
        let pq = matches(&self.color_transfer, "smpte2084");
        let hlg = matches(&self.color_transfer, "arib-std-b67");
        let base = if pq || hlg {
            VideoRange::Hdr
        } else {
            VideoRange::Sdr
        };
        let invalid = (base, T::DoviInvalid);

        if let Some(record) = self.dovi.filter(|r| r.rpu_present && r.bl_present) {
            let bt2020 =
                matches(&self.color_space, "bt2020nc") && matches(&self.color_primaries, "bt2020");
            match (record.profile, record.bl_compatibility_id) {
                (5, _) | (10, 0) => return (VideoRange::Hdr, T::Dovi),
                (8 | 10, 2) if base == VideoRange::Sdr => return (VideoRange::Sdr, T::DoviWithSdr),
                (7, 6) if bt2020 && pq => {
                    return (base, self.plus(T::DoviWithEl, T::DoviWithElHdr10Plus));
                }
                (8 | 10, 1) if bt2020 && pq => {
                    return (base, self.plus(T::DoviWithHdr10, T::DoviWithHdr10Plus));
                }
                (8 | 10, 4) if bt2020 && hlg => return (base, T::DoviWithHlg),
                (7 | 8 | 10, _) => return invalid,
                // Legacy profiles (4, 9) have an ordinary base layer.
                _ => {}
            }
        } else if self.dovi.is_none() && base == VideoRange::Sdr && self.has_dovi_tag() {
            // Remuxers sometimes lose the record. Without an HDR transfer the
            // base layer is proprietary, so it must not be mistaken for SDR.
            return (VideoRange::Hdr, T::Dovi);
        }

        match (pq, hlg) {
            (true, _) => (base, self.plus(T::Hdr10, T::Hdr10Plus)),
            (_, true) => (base, T::Hlg),
            _ => (base, T::Sdr),
        }
    }

    fn plus(&self, plain: VideoRangeType, plus: VideoRangeType) -> VideoRangeType {
        if self.hdr10_plus { plus } else { plain }
    }

    fn has_dovi_tag(&self) -> bool {
        ["dvh1", "dvhe", "dav1"]
            .iter()
            .any(|tag| matches(&self.codec_tag, tag))
    }

    /// Marketing label such as `1080p`, `576i` or `4K`.
    pub fn resolution_text(&self) -> Option<String> {
        let (width, height) = (
            self.width.filter(|w| *w > 0)?,
            self.height.filter(|h| *h > 0)?,
        );
        // Portrait video is labelled like the same frame turned sideways.
        let (long, short) = (width.max(height), width.min(height));
        let (.., lines) = RESOLUTIONS
            .iter()
            .find(|(w, h, _)| long <= *w && short <= *h)?;
        Some(match lines {
            2160 => "4K".into(),
            4320 => "8K".into(),
            lines => format!("{lines}{}", if self.is_interlaced { 'i' } else { 'p' }),
        })
    }

    /// Label for a track picker, e.g. `Commentary - English - AAC - Stereo`.
    pub fn display_title(&self) -> String {
        let mut attributes: Vec<String> = Vec::new();
        let codec = || non_empty(&self.codec).map(str::to_uppercase);
        let language = || {
            non_empty(&self.localized_language)
                .or_else(|| non_empty(&self.language).filter(|l| !l.eq_ignore_ascii_case("und")))
                .map(capitalize)
        };

        match self.kind {
            StreamKind::Video | StreamKind::EmbeddedImage => {
                attributes.extend(self.resolution_text());
                attributes.extend(codec());
                let range = match self.video_range_type() {
                    VideoRangeType::Unknown => None,
                    VideoRangeType::Sdr => Some("SDR"),
                    VideoRangeType::Hdr10 => Some("HDR10"),
                    VideoRangeType::Hdr10Plus => Some("HDR10+"),
                    VideoRangeType::Hlg => Some("HLG"),
                    VideoRangeType::DoviInvalid if self.video_range() == VideoRange::Sdr => {
                        Some("SDR")
                    }
                    VideoRangeType::DoviInvalid => Some("HDR"),
                    _ => Some("Dolby Vision"),
                };
                attributes.extend(range.map(Into::into));
            }
            StreamKind::Audio => {
                attributes.extend(language());
                attributes.extend(codec());
                attributes.extend(self.channel_label());
                attributes.extend(self.is_default.then(|| "Default".into()));
            }
            StreamKind::Subtitle | StreamKind::Data => {
                attributes.push(language().unwrap_or_else(|| "Und".into()));
                attributes.extend(self.is_hearing_impaired.then(|| "Hearing Impaired".into()));
                attributes.extend(self.is_default.then(|| "Default".into()));
                attributes.extend(self.is_forced.then(|| "Forced".into()));
                attributes.extend(codec());
            }
        }
        attributes.extend(self.is_external.then(|| "External".into()));

        let mut parts: Vec<String> = Vec::new();
        if let Some(title) = non_empty(&self.title) {
            attributes.retain(|attribute| !mentions(title, attribute));
            parts.push(title.into());
        }
        parts.append(&mut attributes);
        parts.join(" - ")
    }

    fn channel_label(&self) -> Option<String> {
        // "5.1(side)" and "5.1" sound the same to a viewer.
        let layout = non_empty(&self.channel_layout)
            .and_then(|l| l.split('(').next())
            .filter(|l| !l.is_empty());
        layout.map(capitalize).or_else(|| match self.channels? {
            0 => None,
            1 => Some("Mono".into()),
            2 => Some("Stereo".into()),
            6 => Some("5.1".into()),
            8 => Some("7.1".into()),
            n => Some(format!("{n} ch")),
        })
    }
}

fn matches(value: &Option<String>, expected: &str) -> bool {
    value
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case(expected))
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Whether some word of `title` already starts with `attribute`, so that
/// "English" does not become "English - EN".
fn mentions(title: &str, attribute: &str) -> bool {
    let (title, attribute) = (title.to_lowercase(), attribute.to_lowercase());
    title.match_indices(&attribute).any(|(at, _)| {
        !title[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    })
}
