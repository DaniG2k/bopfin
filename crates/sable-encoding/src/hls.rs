//! HTTP Live Streaming playlists (RFC 8216) that are complete before any
//! segment has been encoded.

use std::{collections::HashMap, fmt, fmt::Write, time::Duration};

use crate::{extension, media_stream::VideoRangeType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HlsError {
    ZeroSegmentLength,
    ZeroDuration,
    /// The duration is implausible, usually because the file is damaged.
    TooManySegments,
    /// A playlist must reference at least one segment or variant.
    Empty,
    /// A URI contained a line break, which would corrupt the playlist.
    InvalidUri,
}

impl fmt::Display for HlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroSegmentLength => "segment length must be greater than zero",
            Self::ZeroDuration => "media duration must be greater than zero",
            Self::TooManySegments => "media duration needs too many segments",
            Self::Empty => "playlist has no entries",
            Self::InvalidUri => "playlist URI contains a line break",
        })
    }
}

impl std::error::Error for HlsError {}

/// Where a video stream can be cut without re-encoding.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyframeData {
    pub duration: Duration,
    /// Ascending presentation times.
    pub keyframes: Vec<Duration>,
}

/// Segment lengths for a *copied* video stream.
///
/// Mirrors `ffmpeg -f hls -hls_time`: segment N ends at the first keyframe at
/// or after `N * target`, counted from the start of the file and not from the
/// previous cut. The playlist has to agree or players seek to the wrong place.
pub fn compute_segments(data: &KeyframeData, target: Duration) -> Result<Vec<Duration>, HlsError> {
    if target.is_zero() {
        return Err(HlsError::ZeroSegmentLength);
    }
    // Containers may understate the duration by a frame or so.
    let end = data
        .keyframes
        .last()
        .map_or(data.duration, |last| data.duration.max(*last));
    if end.is_zero() {
        return Err(HlsError::ZeroDuration);
    }

    let mut segments = Vec::new();
    let mut start = Duration::ZERO;
    let mut cut_after = target;
    for &keyframe in &data.keyframes {
        if keyframe >= cut_after && keyframe > start && keyframe < end {
            segments.push(keyframe - start);
            start = keyframe;
            cut_after += target;
        }
    }
    segments.push(end - start);
    Ok(segments)
}

/// Over a week of six-second segments.
const MAX_SEGMENTS: u128 = 110_000;

/// Segment lengths for a *transcoded* stream, where keyframes can be forced.
pub fn compute_equal_length_segments(
    target: Duration,
    duration: Duration,
) -> Result<Vec<Duration>, HlsError> {
    if target.is_zero() {
        return Err(HlsError::ZeroSegmentLength);
    }
    if duration.is_zero() {
        return Err(HlsError::ZeroDuration);
    }
    if duration.as_nanos() / target.as_nanos() > MAX_SEGMENTS {
        return Err(HlsError::TooManySegments);
    }
    let mut segments = Vec::new();
    let mut left = duration;
    while !left.is_zero() {
        let segment = left.min(target);
        segments.push(segment);
        left -= segment;
    }
    Ok(segments)
}

/// Whether keyframes may be read from this file type. Entries may be written
/// with or without the leading dot.
pub fn is_extraction_allowed(path: &str, allowed_extensions: &[&str]) -> bool {
    let has_extension = path
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|leaf| leaf.contains('.'));
    has_extension
        && extension(path).is_some_and(|ext| {
            allowed_extensions
                .iter()
                .any(|a| a.trim_start_matches('.').eq_ignore_ascii_case(ext))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SegmentFormat {
    #[default]
    MpegTs,
    Fmp4,
    WebVtt,
}

impl SegmentFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::MpegTs => "ts",
            Self::Fmp4 => "m4s",
            Self::WebVtt => "vtt",
        }
    }
}

/// A VOD media playlist. Segments are addressed as
/// `{uri_prefix}{index}.{extension}?{query}`, and fMP4 adds `{uri_prefix}init.mp4`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaPlaylist {
    pub segments: Vec<Duration>,
    pub format: SegmentFormat,
    pub uri_prefix: String,
    pub query: String,
}

impl MediaPlaylist {
    pub fn render(&self) -> Result<String, HlsError> {
        let longest = self.segments.iter().max().ok_or(HlsError::Empty)?;
        check_uri(&self.uri_prefix)?;
        check_uri(&self.query)?;

        let separator = if self.query.is_empty() { "" } else { "?" };
        let uri =
            |name: fmt::Arguments| format!("{}{name}{separator}{}", self.uri_prefix, self.query);
        let version = if self.format == SegmentFormat::Fmp4 {
            7
        } else {
            3
        };

        let mut out = format!(
            "#EXTM3U\n#EXT-X-VERSION:{version}\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:0\n",
            longest.as_secs_f64().ceil().max(1.0)
        );
        if self.format == SegmentFormat::Fmp4 {
            push(
                &mut out,
                format_args!(
                    "#EXT-X-MAP:URI=\"{}\"",
                    quoted(&uri(format_args!("init.mp4")))
                ),
            );
        }
        for (index, segment) in self.segments.iter().enumerate() {
            push(
                &mut out,
                format_args!("#EXTINF:{:.6},", segment.as_secs_f64()),
            );
            push(
                &mut out,
                format_args!(
                    "{}",
                    uri(format_args!("{index}.{}", self.format.extension()))
                ),
            );
        }
        out.push_str("#EXT-X-ENDLIST\n");
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Variant {
    pub uri: String,
    /// Peak bits per second, including audio.
    pub bandwidth: u64,
    pub resolution: Option<(u32, u32)>,
    pub frame_rate: Option<f32>,
    /// RFC 6381 codec strings.
    pub codecs: Vec<String>,
    pub range: Option<VideoRangeType>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubtitleRendition {
    /// URI of a media playlist, not of the `.vtt` itself.
    pub uri: String,
    pub name: String,
    pub language: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MasterPlaylist {
    pub variants: Vec<Variant>,
    pub subtitles: Vec<SubtitleRendition>,
}

impl MasterPlaylist {
    pub fn render(&self) -> Result<String, HlsError> {
        if self.variants.is_empty() {
            return Err(HlsError::Empty);
        }
        let mut out = String::from("#EXTM3U\n#EXT-X-VERSION:6\n");

        // NAME must be unique within a group, and a group has one default.
        let mut names: HashMap<String, u32> = HashMap::new();
        let default = self.subtitles.iter().position(|s| s.is_default);
        for (index, subtitle) in self.subtitles.iter().enumerate() {
            check_uri(&subtitle.uri)?;
            let name = quoted(&subtitle.name);
            let seen = names
                .entry(name.clone())
                .and_modify(|n| *n += 1)
                .or_insert(1);
            let name = if *seen > 1 {
                format!("{name} ({seen})")
            } else {
                name
            };
            let language = subtitle
                .language
                .as_deref()
                .map_or_else(String::new, |l| format!(",LANGUAGE=\"{}\"", quoted(l)));
            push(
                &mut out,
                format_args!(
                    "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"{name}\"{language},DEFAULT={},AUTOSELECT=YES,FORCED={},URI=\"{}\"",
                    yes_no(default == Some(index)),
                    yes_no(subtitle.is_forced),
                    quoted(&subtitle.uri)
                ),
            );
        }

        for variant in &self.variants {
            check_uri(&variant.uri)?;
            let mut line = format!("#EXT-X-STREAM-INF:BANDWIDTH={}", variant.bandwidth);
            if let Some((width, height)) = variant.resolution {
                let _ = write!(line, ",RESOLUTION={width}x{height}");
            }
            if let Some(rate) = variant.frame_rate {
                let _ = write!(line, ",FRAME-RATE={rate:.3}");
            }
            if !variant.codecs.is_empty() {
                let _ = write!(line, ",CODECS=\"{}\"", quoted(&variant.codecs.join(",")));
            }
            if let Some(range) = variant.range.and_then(range_attribute) {
                let _ = write!(line, ",VIDEO-RANGE={range}");
            }
            if !self.subtitles.is_empty() {
                line.push_str(",SUBTITLES=\"subs\"");
            }
            push(&mut out, format_args!("{line}"));
            push(&mut out, format_args!("{}", variant.uri));
        }
        Ok(out)
    }
}

fn range_attribute(range: VideoRangeType) -> Option<&'static str> {
    use VideoRangeType as T;
    match range {
        T::Unknown | T::DoviInvalid => None,
        T::Sdr | T::DoviWithSdr => Some("SDR"),
        T::Hlg | T::DoviWithHlg => Some("HLG"),
        _ => Some("PQ"),
    }
}

fn push(out: &mut String, line: fmt::Arguments) {
    let _ = writeln!(out, "{line}");
}

fn check_uri(uri: &str) -> Result<(), HlsError> {
    if uri.contains(['\r', '\n']) {
        Err(HlsError::InvalidUri)
    } else {
        Ok(())
    }
}

/// Quoted attribute values cannot contain quotes or line breaks, and RFC 8216
/// defines no escape for them.
fn quoted(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n'))
        .map(|c| if c == '"' { '\'' } else { c })
        .collect()
}

fn yes_no(value: bool) -> &'static str {
    if value { "YES" } else { "NO" }
}
