//! Decides how a file reaches a client: as is, repackaged, or re-encoded.

use serde::{Deserialize, Serialize};

use crate::{
    hls::SegmentFormat,
    media_stream::{MediaStream, StreamKind, VideoRangeType},
    probe::MediaInfo,
};

// ---------------------------------------------------------------- containers

/// Matching for comma-separated container lists. A list starting with `-`
/// matches everything *except* its entries.
pub struct ContainerHelper;

impl ContainerHelper {
    /// `None` or an empty list places no restriction.
    pub fn contains(containers: Option<&str>, input: Option<&str>) -> bool {
        let Some(list) = containers.filter(|c| !c.is_empty()) else {
            return true;
        };
        let (list, negative) = list
            .strip_prefix('-')
            .map_or((list, false), |rest| (rest, true));
        let list: Vec<&str> = tokens(list).collect();
        let mut inputs = tokens(input.unwrap_or_default()).peekable();
        if inputs.peek().is_none() {
            return negative;
        }
        // With several names for one file, a single excluded name rules it out.
        if negative {
            inputs.all(|name| Self::matches(&list, true, name))
        } else {
            inputs.any(|name| Self::matches(&list, false, name))
        }
    }

    /// Checks one container name against an already split list.
    pub fn matches(list: &[&str], negative: bool, name: &str) -> bool {
        let listed = !name.is_empty() && list.iter().any(|entry| entry.eq_ignore_ascii_case(name));
        listed != negative
    }
}

fn tokens(list: &str) -> impl Iterator<Item = &str> {
    list.split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

// ---------------------------------------------------------------- resolution

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResolutionLimit {
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResolutionRequest {
    pub source_bitrate: Option<u64>,
    /// Output bitrate, as if the output codec were H.264.
    pub target_bitrate: u64,
    pub limit: ResolutionLimit,
    pub fps: Option<f32>,
}

pub struct ResolutionNormalizer;

impl ResolutionNormalizer {
    const REFERENCE_FPS: f64 = 30.0;

    /// Highest bitrate at which each width is still the better choice.
    const LADDER: &[(u64, u32)] = &[
        (400_000, 426),
        (900_000, 640),
        (1_600_000, 854),
        (3_500_000, 1280),
        (12_000_000, 1920),
        (20_000_000, 2560),
    ];

    /// Lowers the requested limit when the bitrate cannot carry that many pixels.
    pub fn normalize(request: &ResolutionRequest) -> ResolutionLimit {
        let limit = request.limit;
        if request
            .source_bitrate
            .is_some_and(|source| request.target_bitrate >= source)
        {
            return limit;
        }
        let fps = request.fps.map_or(Self::REFERENCE_FPS, f64::from);
        let fps = if fps.is_finite() && fps > 0.0 {
            fps
        } else {
            Self::REFERENCE_FPS
        };
        let bitrate = request.target_bitrate as f64 * Self::REFERENCE_FPS / fps;
        let Some((_, width)) = Self::LADDER.iter().find(|(max, _)| bitrate <= *max as f64) else {
            return limit;
        };
        match limit.max_width {
            Some(requested) if requested <= *width => limit,
            Some(requested) => ResolutionLimit {
                max_width: Some(*width),
                max_height: limit.max_height.map(|h| scale(h, *width, requested)),
            },
            None => ResolutionLimit {
                max_width: Some(*width),
                ..limit
            },
        }
    }

    /// Output size within `limit`: keeps the aspect ratio, never upscales, and
    /// has the even sides that 4:2:0 H.264 and VAAPI surfaces require.
    pub fn fit(width: u32, height: u32, limit: ResolutionLimit) -> (u32, u32) {
        let (mut w, mut h) = (width, height);
        if let Some(max) = limit.max_width.filter(|max| *max > 0 && w > *max) {
            h = scale(h, max, w);
            w = max;
        }
        if let Some(max) = limit.max_height.filter(|max| *max > 0 && h > *max) {
            w = scale(w, max, h);
            h = max;
        }
        Self::even(w, h)
    }

    /// Rounds both sides down to an even number, but not below 2.
    pub fn even(width: u32, height: u32) -> (u32, u32) {
        ((width & !1).max(2), (height & !1).max(2))
    }
}

/// `value * numerator / denominator`, rounded. The result never exceeds
/// `value` because callers only ever shrink.
fn scale(value: u32, numerator: u32, denominator: u32) -> u32 {
    let denominator = u64::from(denominator);
    ((u64::from(value) * u64::from(numerator) + denominator / 2) / denominator) as u32
}

// ------------------------------------------------------------------- clients

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DirectPlayProfile {
    /// Comma-separated, like every list here.
    pub containers: String,
    /// Empty for an audio-only profile.
    pub video_codecs: String,
    pub audio_codecs: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientProfile {
    pub direct_play: Vec<DirectPlayProfile>,
    /// Codecs that may be copied into HLS segments.
    pub hls_video_codecs: String,
    pub hls_audio_codecs: String,
    pub video_ranges: Vec<VideoRangeType>,
    /// Whether 10-bit and 4:2:2/4:4:4 H.264 can be decoded.
    pub h264_high_profiles: bool,
    pub interlaced_video: bool,
    /// Whether the client can switch to an audio track other than the first.
    pub secondary_audio: bool,
    pub max_audio_channels: Option<u32>,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub max_bitrate: Option<u64>,
}

impl ClientProfile {
    /// What every current desktop browser can play. HEVC is left out because
    /// support depends on the machine; see [`ClientProfile::with_hevc`].
    pub fn browser() -> Self {
        let profile = |containers: &str, video: &str, audio: &str| DirectPlayProfile {
            containers: containers.into(),
            video_codecs: video.into(),
            audio_codecs: audio.into(),
        };
        Self {
            direct_play: vec![
                profile("mp4,m4v,mov", "h264,vp9,av1", "aac,mp3,opus,flac"),
                profile("webm", "vp8,vp9,av1", "vorbis,opus"),
                profile("mp4,m4a,m4b", "", "aac,mp3,opus,flac"),
                profile("mp3", "", "mp3"),
                profile("aac", "", "aac"),
                profile("flac", "", "flac"),
                profile("wav", "", "pcm_u8,pcm_s16le,pcm_s24le,pcm_f32le"),
                profile("ogg,oga,opus", "", "vorbis,opus,flac"),
                profile("webm,webma", "", "vorbis,opus"),
            ],
            hls_video_codecs: "h264,vp9,av1".into(),
            hls_audio_codecs: "aac,mp3,opus,flac".into(),
            video_ranges: vec![VideoRangeType::Sdr, VideoRangeType::DoviWithSdr],
            h264_high_profiles: false,
            interlaced_video: false,
            secondary_audio: false,
            max_audio_channels: None,
            max_width: None,
            max_height: None,
            max_bitrate: None,
        }
    }

    /// Adds HEVC, for clients that reported support for it.
    pub fn with_hevc(mut self) -> Self {
        for profile in &mut self.direct_play {
            if tokens(&profile.video_codecs).any(|codec| codec == "h264") {
                profile.video_codecs.push_str(",hevc");
            }
        }
        self.hls_video_codecs.push_str(",hevc");
        self
    }

    /// Adds HDR10, HDR10+ and HLG, for clients on an HDR display.
    pub fn with_hdr(mut self) -> Self {
        self.video_ranges.extend([
            VideoRangeType::Hdr10,
            VideoRangeType::Hdr10Plus,
            VideoRangeType::Hlg,
        ]);
        self
    }
}

// ----------------------------------------------------------------- decisions

/// How much work the server has to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackDecision {
    /// Serve the original file.
    DirectPlay,
    /// Copy every stream into HLS segments.
    Remux,
    /// Re-encode at least one stream into HLS. [`PlaybackPlan`] says which.
    Transcode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscodeReason {
    ContainerNotSupported,
    /// AVI and OGM timestamps cannot be copied into segments reliably.
    UnreliableTimestamps,
    VideoCodecNotSupported,
    VideoProfileNotSupported,
    VideoRangeNotSupported,
    VideoResolutionNotSupported,
    InterlacedVideoNotSupported,
    BitrateExceedsLimit,
    AudioCodecNotSupported,
    AudioChannelsNotSupported,
    AudioIsExternal,
    SecondaryAudioNotSupported,
    SubtitleBurnIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamAction {
    Copy,
    Encode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleDelivery {
    /// Converted to WebVTT and loaded next to the video.
    WebVtt,
    /// Rendered into the picture.
    BurnIn,
    /// Neither text nor a bitmap we can overlay; playback goes on without it.
    Unsupported,
}

/// Streams are selected by [`MediaStream::index`]. An unknown audio index
/// falls back to the default track, an unknown subtitle index to none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlaybackRequest {
    pub audio_index: Option<u32>,
    pub subtitle_index: Option<u32>,
    /// Overrides the profile's limit when lower.
    pub max_bitrate: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackPlan {
    pub decision: PlaybackDecision,
    /// Why the original could not be served, sorted. Empty for direct play.
    pub reasons: Vec<TranscodeReason>,
    /// `None` when there is no such stream.
    pub video: Option<StreamAction>,
    pub audio: Option<StreamAction>,
    pub audio_index: Option<u32>,
    pub subtitles: Option<SubtitleDelivery>,
    /// HLS segment type, or `None` for direct play.
    pub segments: Option<SegmentFormat>,
    /// Frame size to encode at, when video is encoded and its size is known.
    pub output_size: Option<(u32, u32)>,
}

/// Playlists describe media without containing it, so there is no file to serve.
const MANIFESTS: &str = "hls,applehttp,dash";
const UNRELIABLE_TIMESTAMPS: &str = "avi,ogm";
const MPEG_TS_CODECS: &str = "h264,aac,mp3";

/// Plans playback of `media` on a client.
pub fn plan(media: &MediaInfo, client: &ClientProfile, request: &PlaybackRequest) -> PlaybackPlan {
    use TranscodeReason as R;

    let video = media.video();
    let audio = select_audio(media, request.audio_index);
    let container = media.container.as_deref();
    let max_bitrate = [client.max_bitrate, request.max_bitrate]
        .into_iter()
        .flatten()
        .min();
    let subtitles = request
        .subtitle_index
        .and_then(|index| {
            media
                .of_kind(StreamKind::Subtitle)
                .find(|s| s.index == index)
        })
        .map(subtitle_delivery);

    let direct = direct_play_profile(client, container, video, audio);
    let (direct_video, direct_audio) = direct.map_or(
        (&client.hls_video_codecs, &client.hls_audio_codecs),
        |profile| (&profile.video_codecs, &profile.audio_codecs),
    );

    let mut reasons = Vec::new();
    let mut video_blockers = Vec::new();
    let mut audio_blockers = Vec::new();
    if direct.is_none() {
        reasons.push(R::ContainerNotSupported);
    }
    if let Some(video) = video {
        if !supports(direct_video, video) {
            reasons.push(R::VideoCodecNotSupported);
        }
        video_blockers = video_limits(video, client);
        if subtitles == Some(SubtitleDelivery::BurnIn) {
            video_blockers.push(R::SubtitleBurnIn);
        }
        if ContainerHelper::contains(Some(UNRELIABLE_TIMESTAMPS), container)
            || is_ogg_video(container, video)
        {
            video_blockers.push(R::UnreliableTimestamps);
            audio_blockers.push(R::UnreliableTimestamps);
        }
    }
    if let Some(audio) = audio {
        if !supports(direct_audio, audio) {
            reasons.push(R::AudioCodecNotSupported);
        }
        if audio.is_external {
            reasons.push(R::AudioIsExternal);
        } else if !client.secondary_audio && !is_first_audio(media, audio) {
            reasons.push(R::SecondaryAudioNotSupported);
        }
        if client
            .max_audio_channels
            .is_some_and(|max| audio.channels.is_some_and(|c| c > max))
        {
            audio_blockers.push(R::AudioChannelsNotSupported);
        }
    }
    if max_bitrate.is_some_and(|max| media.bitrate.is_some_and(|rate| rate > max)) {
        let blockers = if video.is_some() {
            &mut video_blockers
        } else {
            &mut audio_blockers
        };
        blockers.push(R::BitrateExceedsLimit);
    }

    let action = |stream: &MediaStream, copyable: &str, blockers: &[R]| {
        if blockers.is_empty() && supports(copyable, stream) {
            StreamAction::Copy
        } else {
            StreamAction::Encode
        }
    };
    let mut video_action = video.map(|v| action(v, &client.hls_video_codecs, &video_blockers));
    let mut audio_action = audio.map(|a| action(a, &client.hls_audio_codecs, &audio_blockers));
    reasons.append(&mut video_blockers);
    reasons.append(&mut audio_blockers);
    reasons.sort_unstable();
    reasons.dedup();

    let decision = if reasons.is_empty() {
        (video_action, audio_action) = (
            video.map(|_| StreamAction::Copy),
            audio.map(|_| StreamAction::Copy),
        );
        PlaybackDecision::DirectPlay
    } else if [video_action, audio_action].contains(&Some(StreamAction::Encode))
        || (video.is_none() && audio.is_none())
    {
        PlaybackDecision::Transcode
    } else {
        PlaybackDecision::Remux
    };

    let copied = |stream: Option<&MediaStream>, action| match action {
        Some(StreamAction::Copy) => stream.is_none_or(|s| supports(MPEG_TS_CODECS, s)),
        _ => true,
    };
    let segments = if copied(video, video_action) && copied(audio, audio_action) {
        SegmentFormat::MpegTs
    } else {
        SegmentFormat::Fmp4
    };

    PlaybackPlan {
        decision,
        reasons,
        video: video_action,
        audio: audio_action,
        audio_index: audio.map(|a| a.index),
        subtitles,
        segments: (decision != PlaybackDecision::DirectPlay).then_some(segments),
        output_size: video
            .filter(|_| video_action == Some(StreamAction::Encode))
            .and_then(|v| output_size(v, client, max_bitrate)),
    }
}

impl PlaybackDecision {
    /// Quick answer for a browser when only names are known, e.g. from a
    /// library index. Prefer [`plan`], which also sees HDR and bit depth.
    pub fn for_browser(
        container: &str,
        video_codec: Option<&str>,
        audio_codec: Option<&str>,
    ) -> Self {
        let stream = |index, kind, codec: Option<&str>| {
            codec.map(|codec| MediaStream {
                index,
                kind,
                codec: Some(codec.into()),
                ..Default::default()
            })
        };
        let streams = [
            stream(0, StreamKind::Video, video_codec),
            stream(1, StreamKind::Audio, audio_codec),
        ];
        let media = MediaInfo {
            container: Some(container.trim_start_matches('.').to_ascii_lowercase()),
            streams: streams.into_iter().flatten().collect(),
            ..Default::default()
        };
        plan(
            &media,
            &ClientProfile::browser(),
            &PlaybackRequest::default(),
        )
        .decision
    }
}

/// The profile for this container, preferring one that also takes the codecs.
fn direct_play_profile<'a>(
    client: &'a ClientProfile,
    container: Option<&str>,
    video: Option<&MediaStream>,
    audio: Option<&MediaStream>,
) -> Option<&'a DirectPlayProfile> {
    let container = container?;
    if ContainerHelper::contains(Some(MANIFESTS), Some(container)) {
        return None;
    }
    let unmatched = |profile: &DirectPlayProfile| {
        let missing =
            |list: &str, stream: Option<&MediaStream>| stream.is_some_and(|s| !supports(list, s));
        (
            missing(&profile.video_codecs, video),
            missing(&profile.audio_codecs, audio),
        )
    };
    client
        .direct_play
        .iter()
        .filter(|profile| ContainerHelper::contains(Some(&profile.containers), Some(container)))
        .filter(|profile| video.is_none() || !profile.video_codecs.is_empty())
        .min_by_key(|profile| unmatched(profile))
}

fn supports(codecs: &str, stream: &MediaStream) -> bool {
    let codec = stream.codec.as_deref().map(canonical_codec);
    codec.is_some_and(|codec| tokens(codecs).any(|known| known == codec))
}

fn canonical_codec(codec: &str) -> String {
    let codec = codec.to_ascii_lowercase();
    match codec.as_str() {
        "avc" | "avc1" | "x264" => "h264".into(),
        "h265" | "hev1" | "hvc1" | "x265" => "hevc".into(),
        _ => codec,
    }
}

fn select_audio(media: &MediaInfo, index: Option<u32>) -> Option<&MediaStream> {
    let tracks = || media.of_kind(StreamKind::Audio);
    index
        .and_then(|index| tracks().find(|s| s.index == index))
        .or_else(|| tracks().find(|s| s.is_default))
        .or_else(|| tracks().next())
}

fn is_first_audio(media: &MediaInfo, audio: &MediaStream) -> bool {
    media
        .of_kind(StreamKind::Audio)
        .find(|s| !s.is_external)
        .is_none_or(|first| first.index == audio.index)
}

/// An `.ogm` that was probed without its file name. Real Ogg video is Theora.
fn is_ogg_video(container: Option<&str>, video: &MediaStream) -> bool {
    ContainerHelper::contains(Some("ogg"), container) && !supports("theora", video)
}

/// Properties that rule out copying an otherwise supported video codec.
fn video_limits(video: &MediaStream, client: &ClientProfile) -> Vec<TranscodeReason> {
    let exceeds = |max: Option<u32>, actual: Option<u32>| {
        max.is_some_and(|max| actual.is_some_and(|a| a > max))
    };
    let high_profile = supports("h264", video)
        && (video.bit_depth.is_some_and(|depth| depth > 8)
            || video
                .pixel_format
                .as_deref()
                .is_some_and(|f| f.contains("422") || f.contains("444")));
    [
        (
            high_profile && !client.h264_high_profiles,
            TranscodeReason::VideoProfileNotSupported,
        ),
        (
            !client.video_ranges.contains(&video.video_range_type()),
            TranscodeReason::VideoRangeNotSupported,
        ),
        (
            video.is_interlaced && !client.interlaced_video,
            TranscodeReason::InterlacedVideoNotSupported,
        ),
        (
            exceeds(client.max_width, video.width) || exceeds(client.max_height, video.height),
            TranscodeReason::VideoResolutionNotSupported,
        ),
    ]
    .into_iter()
    .filter_map(|(applies, reason)| applies.then_some(reason))
    .collect()
}

fn subtitle_delivery(subtitle: &MediaStream) -> SubtitleDelivery {
    if subtitle.is_text_subtitle() {
        SubtitleDelivery::WebVtt
    } else if subtitle.is_image_subtitle() {
        SubtitleDelivery::BurnIn
    } else {
        SubtitleDelivery::Unsupported
    }
}

fn output_size(
    video: &MediaStream,
    client: &ClientProfile,
    max_bitrate: Option<u64>,
) -> Option<(u32, u32)> {
    let (width, height) = (video.width?, video.height?);
    let mut limit = ResolutionLimit {
        max_width: client.max_width,
        max_height: client.max_height,
    };
    if let Some(target_bitrate) = max_bitrate {
        limit = ResolutionNormalizer::normalize(&ResolutionRequest {
            source_bitrate: video.bitrate,
            target_bitrate,
            limit,
            fps: video.reference_frame_rate(),
        });
    }
    Some(ResolutionNormalizer::fit(width, height, limit))
}
