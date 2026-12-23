//! FFmpeg HLS sessions: start, throttle, serve, reap.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU32,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    time::{Duration, Instant},
};

use axum::http::StatusCode;
use parking_lot::Mutex;
use sable_encoding::{
    hls::SegmentFormat,
    media_stream::{MediaStream, StreamKind},
    probe::MediaInfo,
    stream_builder::{
        self, ClientProfile, PlaybackPlan, PlaybackRequest, ResolutionLimit, ResolutionNormalizer, ResolutionRequest,
        StreamAction,
    },
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{OwnedRwLockReadGuard, RwLock},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

use crate::{
    error::{ApiError, ApiResult},
    ffmpeg::{BASE_ARGS, Ffmpeg, HwAccel, input_args},
    streaming::{AudioCodec, AudioTarget},
};

pub const SEGMENT_SECS: u32 = 4;
const START_TIMEOUT: Duration = Duration::from_secs(45);
/// Sessions of all users together, for each job that may run at the same time.
const SESSIONS_PER_JOB: usize = 2;
/// Music is converted many times faster than it is played, so this many tracks at once do not
/// slow each other down. They take nothing away from films.
const MAX_AUDIO_JOBS: usize = 8;
pub const PLAYLIST: &str = "index.m3u8";
/// What fMP4 segments cannot be decoded without.
const INIT: &str = "init.mp4";
const LOG: &str = "ffmpeg.log";

/// What a session is for. Films and music do not compete for the same limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Medium {
    Video,
    Audio,
}

impl Medium {
    /// FFmpeg is paused once it is this many segments ahead of the player, and resumed when
    /// the lead shrinks to the second number. Keeps disk and CPU use proportional to what is
    /// actually played. Almost every track is short enough to be finished in one go.
    fn lead(self) -> (u32, u32) {
        match self {
            Self::Video => (45, 20),
            Self::Audio => (300, 150),
        }
    }

    /// Sessions per user, whether FFmpeg is still running or not: finished ones take up as much
    /// disk space as the file. Enough for a few devices, or a few seeks in quick succession.
    /// Music players also prepare the tracks that come next.
    fn max_per_user(self) -> usize {
        match self {
            Self::Video => 3,
            Self::Audio => 6,
        }
    }
}

/// From best to worst.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum Quality {
    #[default]
    #[serde(rename = "original")]
    Original,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "720p")]
    P720,
    #[serde(rename = "480p")]
    P480,
}

impl Quality {
    fn limit(self) -> ResolutionLimit {
        let (width, height) = match self {
            Self::Original => return ResolutionLimit::default(),
            Self::P1080 => (1920, 1080),
            Self::P720 => (1280, 720),
            Self::P480 => (854, 480),
        };
        ResolutionLimit { max_width: Some(width), max_height: Some(height) }
    }

    /// What video is encoded with, for a source of this height.
    pub fn bitrate_kbps(self, source_height: Option<u32>) -> u32 {
        match self {
            Self::Original if source_height.unwrap_or(0) > 1200 => 20_000,
            Self::Original => 10_000,
            Self::P1080 => 8_000,
            Self::P720 => 4_000,
            Self::P480 => 1_500,
        }
    }

    fn target(self, source_height: Option<u32>) -> Target {
        let kbps = self.bitrate_kbps(source_height);
        Target {
            limit: self.limit(),
            kbps,
            max_kbps: kbps * 3 / 2,
            buffer_kbit: kbps * 2,
            max_fps: None,
            audio: AudioTarget::stereo(AudioCodec::Aac, AudioTarget::DEFAULT_KBPS),
        }
    }
}

/// Height of a widescreen picture, which is what limits on the width have in mind.
pub fn widescreen_height(width: u32) -> u32 {
    width.saturating_mul(9).saturating_add(8) / 16
}

/// What a player can take, as far as it says.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limits {
    /// Of picture, sound and container together.
    pub total_kbps: Option<u64>,
    pub video_kbps: Option<u64>,
    pub audio_kbps: Option<u64>,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub channels: Option<u32>,
}

/// What to encode a video to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    limit: ResolutionLimit,
    /// Bitrate of the picture: what to aim for, and what it must not exceed for longer than it
    /// takes to use up the buffer. libx264 aims for constant quality, and only minds the latter.
    kbps: u32,
    max_kbps: u32,
    buffer_kbit: u32,
    max_fps: Option<u32>,
    pub audio: AudioTarget,
}

impl Target {
    /// Less than this is not worth looking at, even at 240p.
    const MIN_VIDEO_KBPS: u64 = 100;
    /// Below this, more than 30 pictures a second are a waste.
    const FEW_FPS_KBPS: u64 = 1000;
    /// Hardware encoders are not trusted with less than this.
    const HARDWARE_KBPS: u32 = 2000;
    /// What the container adds to a stream: in percent, and per second for its tables and the
    /// padding after every picture.
    const OVERHEAD_PERCENT: u64 = 3;
    const OVERHEAD_KBPS: u64 = 32;

    /// The best that stays within some limits. `None` if nothing that is any good does.
    pub fn within(
        limits: &Limits,
        codec: AudioCodec,
        source_width: Option<u32>,
        source_height: Option<u32>,
    ) -> Option<Self> {
        let max_width = limits.max_width.filter(|max| source_width.is_none_or(|width| width > *max));
        let max_height = limits.max_height.filter(|max| source_height.is_none_or(|height| height > *max));
        let effective_height = max_height.into_iter().chain(max_width.map(widescreen_height)).min();
        let quality = match effective_height {
            None => Quality::Original,
            Some(1080..) => Quality::P1080,
            Some(720..) => Quality::P720,
            Some(_) => Quality::P480,
        };
        let audio_kbps = match limits.total_kbps.unwrap_or(u64::MAX) {
            2000.. => u64::from(AudioTarget::DEFAULT_KBPS),
            1000.. => 128,
            500.. => 96,
            _ => 64,
        };
        let audio_kbps = u32::try_from(limits.audio_kbps.unwrap_or(audio_kbps).min(audio_kbps)).ok()?;
        if audio_kbps < AudioTarget::MIN_KBPS {
            return None;
        }
        let best = quality.target(source_height);
        let mut target = Self {
            limit: ResolutionLimit { max_width, max_height },
            audio: AudioTarget {
                channels: limits.channels.map_or(2, |max| max.clamp(1, 2)),
                ..AudioTarget::stereo(codec, audio_kbps)
            },
            // Short, so that not even a single segment is much larger than announced.
            buffer_kbit: best.max_kbps / 2,
            ..best
        };
        // The inverse of `bandwidth`.
        let left_for_video = limits.total_kbps.map(|total| {
            let streams = total.saturating_sub(Self::OVERHEAD_KBPS) * 100 / (100 + Self::OVERHEAD_PERCENT);
            streams.saturating_sub(target.audio.max_kbps().into()) * 8 / 9
        });
        let Some(max_kbps) = left_for_video.into_iter().chain(limits.video_kbps).min() else { return Some(target) };
        if max_kbps < Self::MIN_VIDEO_KBPS {
            return None;
        }
        if max_kbps < u64::from(target.max_kbps) {
            target.max_fps = (max_kbps < Self::FEW_FPS_KBPS).then_some(30);
            target.limit = Self::size_for(max_kbps, max_width, max_height);
            target.max_kbps = u32::try_from(max_kbps).ok()?;
            target.kbps = target.max_kbps * 4 / 5;
            target.buffer_kbit = target.max_kbps / 2;
        }
        Some(target)
    }

    /// Fewer pixels look better than blocks.
    fn size_for(kbps: u64, max_width: Option<u32>, max_height: Option<u32>) -> ResolutionLimit {
        let limit = ResolutionLimit { max_width, max_height };
        let request = ResolutionRequest { target_bitrate: kbps * 1000, limit, ..ResolutionRequest::default() };
        let norm_width = ResolutionNormalizer::normalize(&request).max_width;
        let width = norm_width.into_iter().chain(max_width).min();
        let height = norm_width.map(widescreen_height).into_iter().chain(max_height).min();
        ResolutionLimit { max_width: width, max_height: height }
    }

    /// Bits per second of any segment at most, everything included.
    pub fn bandwidth(&self) -> u64 {
        let video = u64::from(self.max_kbps + self.buffer_kbit.div_ceil(SEGMENT_SECS));
        let streams = video + u64::from(self.audio.max_kbps());
        (streams * (100 + Self::OVERHEAD_PERCENT)).div_ceil(100) * 1000 + Self::OVERHEAD_KBPS * 1000
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Remux,
    Transcode,
}

/// What is known about the file to play.
#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    pub video_codec: Option<String>,
    pub pix_fmt: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub hdr: bool,
    /// FFmpeg stream index, codec and channel count of the chosen audio track. `None` when
    /// none are known, which does not have to mean that there are none.
    pub audio: Option<(i64, String, Option<i64>)>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub source: Source,
    pub quality: Quality,
    pub start_sec: f64,
    pub can_tonemap: bool,
    /// The segments become part of a playlist that covers the whole video, whichever part of it
    /// this is: timestamps count from the beginning of the video, and every segment has to be
    /// exactly [`SEGMENT_SECS`] long, which copied video never is.
    pub whole_timeline: bool,
    /// What to encode to, instead of what `quality` stands for.
    pub target: Option<Target>,
    pub segments: SegmentFormat,
}

/// Music to convert, as part of a playlist that covers all of the track.
#[derive(Clone, Debug)]
pub struct AudioPlan {
    pub path: PathBuf,
    pub target: AudioTarget,
    pub segments: SegmentFormat,
    pub start_sec: f64,
}

impl AudioPlan {
    pub fn args(&self, dir: &Path) -> Vec<OsString> {
        let mut args: Vec<OsString> = BASE_ARGS.iter().map(Into::into).collect();
        if self.start_sec > 0.0 {
            args.extend(["-ss".into(), format!("{:.3}", self.start_sec).into()]);
        }
        args.extend(input_args(&self.path));
        let map = ["-map", "0:a:0", "-vn", "-sn", "-dn", "-map_metadata", "-1", "-map_chapters", "-1"];
        args.extend(map.map(Into::into));
        args.extend(self.target.args().into_iter().map(Into::into));
        args.extend(hls_output(dir, self.segments, self.start_sec));
        args
    }
}

/// Makes FFmpeg write segments and a playlist into a folder. `offset_sec` is what to add to
/// timestamps, for segments that belong somewhere into a longer playlist.
fn hls_output(dir: &Path, segments: SegmentFormat, offset_sec: f64) -> Vec<OsString> {
    let mut args = Vec::new();
    let mut add = |list: &[&str]| args.extend(list.iter().map(OsString::from));
    if offset_sec > 0.0 {
        add(&["-output_ts_offset", &format!("{offset_sec:.3}")]);
    }
    add(&["-f", "hls", "-hls_time", &SEGMENT_SECS.to_string(), "-hls_list_size", "0"]);
    add(&["-hls_playlist_type", "event", "-hls_segment_type"]);
    if segments == SegmentFormat::Fmp4 {
        // Without that flag, the offset would end up in the initialization segment. Players
        // only fetch the one of the first session, so the segments of others would be misplaced.
        add(&["fmp4", "-hls_fmp4_init_filename", INIT, "-hls_segment_options", "movflags=+frag_discont"]);
    } else {
        add(&["mpegts"]);
    }
    add(&["-hls_flags", "independent_segments+temp_file", "-hls_segment_filename"]);
    args.push(dir.join(format!("seg_%05d.{}", segments.extension())).into());
    args.push(dir.join(PLAYLIST).into());
    args
}

impl Plan {
    fn target(&self) -> Target {
        self.target.unwrap_or_else(|| self.quality.target(self.source.height))
    }

    /// What can be copied into MPEG-TS segments for a browser, and what has to be encoded.
    fn playback(&self) -> PlaybackPlan {
        let source = &self.source;
        let container = source.path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let pix_fmt = source.pix_fmt.as_deref();
        let video = MediaStream {
            kind: StreamKind::Video,
            codec: source.video_codec.clone(),
            bit_depth: pix_fmt.map(|f| if f.contains("p1") || f.contains("p9") { 10 } else { 8 }),
            pixel_format: source.pix_fmt.clone(),
            color_transfer: source.hdr.then(|| "smpte2084".into()),
            ..Default::default()
        };
        let audio = source.audio.as_ref().map(|(index, codec, channels)| MediaStream {
            index: u32::try_from(*index).unwrap_or(u32::MAX),
            kind: StreamKind::Audio,
            codec: Some(codec.clone()),
            channels: channels.and_then(|c| u32::try_from(c).ok()),
            ..Default::default()
        });
        let media = MediaInfo {
            container: Some(if container == "divx" { "avi".into() } else { container }),
            streams: [Some(video), audio].into_iter().flatten().collect(),
            ..Default::default()
        };
        let client = ClientProfile {
            direct_play: Vec::new(),
            hls_video_codecs: "h264".into(),
            hls_audio_codecs: "aac".into(),
            max_audio_channels: Some(2),
            ..ClientProfile::browser()
        };
        stream_builder::plan(&media, &client, &PlaybackRequest::default())
    }

    /// H.264 that browsers can decode is passed through untouched at original quality, but only
    /// from the beginning: a copy can start at a keyframe only, which may be many seconds
    /// before `start_sec` and would shift subtitles and the saved position by as much.
    pub fn mode(&self) -> Mode {
        let playable = self.playback().video == Some(StreamAction::Copy);
        let copy = self.quality == Quality::Original && self.start_sec <= 0.0 && !self.whole_timeline && playable;
        if copy { Mode::Remux } else { Mode::Transcode }
    }

    /// The encoder to use where `accel` is available. Hardware encoders exceed low bitrates by a
    /// multiple when there is a lot going on. Such small pictures are little work without them.
    fn encoder(&self, accel: HwAccel) -> HwAccel {
        let is_small = self.target.is_some_and(|target| target.max_kbps < Target::HARDWARE_KBPS);
        if is_small || self.mode() == Mode::Remux { HwAccel::None } else { accel }
    }

    /// Output size when it differs from the source. Always even, never upscaled.
    fn target_size(&self) -> Option<(u32, u32)> {
        let source = (self.source.width?, self.source.height?);
        let size = ResolutionNormalizer::fit(source.0, source.1, self.target().limit);
        (size != source).then_some(size)
    }

    fn video_filter(&self, accel: HwAccel) -> String {
        let size = self.target_size();
        let Target { limit, max_fps, .. } = self.target();
        let mut filters: Vec<String> = Vec::new();
        filters.extend(max_fps.map(|max| format!("fps='min(source_fps,{max})'")));
        let tonemap = self.source.hdr && self.can_tonemap;
        // VAAPI scales on the GPU, but tone mapping needs the frame in memory, where a
        // smaller picture is a lot less work.
        let scale_on_gpu = accel == HwAccel::Vaapi && !tonemap;
        if !scale_on_gpu {
            match size {
                Some((w, h)) => filters.push(format!("scale={w}:{h}")),
                None if self.source.width.is_none() || self.source.height.is_none() => match (
                    limit.max_width,
                    limit.max_height,
                ) {
                    (Some(w), Some(h)) => filters.push(format!(
                        "scale='min({w},iw)':'min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
                    )),
                    (Some(w), None) => filters.push(format!("scale='trunc(min({w},iw)/2)*2':-2")),
                    (None, Some(h)) => filters.push(format!("scale=-2:'trunc(min({h},ih)/2)*2'")),
                    (None, None) => filters.push("scale=-2:'trunc(min(4320,ih)/2)*2'".into()),
                },
                None => {}
            }
        }
        if tonemap {
            filters.push(
                "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,\
                 zscale=t=bt709:m=bt709:r=tv"
                    .into(),
            );
        }
        filters.push(accel.upload_filter().into());
        if scale_on_gpu && let Some((w, h)) = size {
            filters.push(format!("scale_vaapi=w={w}:h={h}"));
        }
        filters.join(",")
    }

    pub fn args(&self, accel: HwAccel, dir: &Path) -> Vec<OsString> {
        let mode = self.mode();
        let mut args: Vec<OsString> = BASE_ARGS.iter().map(Into::into).collect();
        let mut add = |list: &[&str]| args.extend(list.iter().map(OsString::from));
        if mode == Mode::Transcode {
            add(&accel.device_args());
        }
        if self.start_sec > 0.0 {
            add(&["-ss", &format!("{:.3}", self.start_sec)]);
        }
        args.extend(input_args(&self.source.path));
        let mut add = |list: &[&str]| args.extend(list.iter().map(OsString::from));
        add(&["-map", "0:V:0"]);
        match &self.source.audio {
            Some((index, ..)) => add(&["-map", &format!("0:{index}")]),
            // The file could not be probed, or it is silent: take what is there, if anything.
            None => add(&["-map", "0:a:0?"]),
        }
        add(&["-sn", "-dn", "-map_metadata", "-1", "-map_chapters", "-1", "-max_muxing_queue_size", "4096"]);

        match mode {
            Mode::Remux => add(&["-c:v", "copy"]),
            Mode::Transcode => {
                let Target { kbps, max_kbps, buffer_kbit, .. } = self.target();
                add(&["-vf", &self.video_filter(accel), "-c:v", accel.encoder()]);
                match accel {
                    HwAccel::None => {
                        add(&["-preset", "veryfast", "-crf", "21", "-profile:v", "high", "-sc_threshold", "0"])
                    }
                    HwAccel::Nvenc => add(&["-preset", "p4", "-profile:v", "high"]),
                    HwAccel::Qsv => add(&["-preset", "veryfast", "-profile:v", "high"]),
                    HwAccel::Vaapi => add(&["-profile:v", "high"]),
                    HwAccel::Videotoolbox => add(&["-profile:v", "high", "-allow_sw", "1"]),
                }
                // libx264 aims for constant quality and treats the bitrate as a ceiling.
                if accel != HwAccel::None {
                    add(&["-b:v", &format!("{kbps}k")]);
                }
                add(&["-maxrate", &format!("{max_kbps}k"), "-bufsize", &format!("{buffer_kbit}k")]);
                add(&["-force_key_frames", &format!("expr:gte(t,n_forced*{SEGMENT_SECS})")]);
            }
        }
        if mode == Mode::Remux && self.playback().audio == Some(StreamAction::Copy) {
            add(&["-c:a", "copy"]);
        } else {
            args.extend(self.target().audio.args().into_iter().map(OsString::from));
        }
        args.extend(hls_output(dir, self.segments, if self.whole_timeline { self.start_sec } else { 0.0 }));
        args
    }
}

/// Number of a segment, if `name` is exactly what FFmpeg was told to write. Nothing else
/// ever reaches the filesystem.
pub fn segment_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("seg_")?.strip_suffix(".ts")?;
    let valid = (5..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    let number: u32 = digits.parse().ok().filter(|_| valid)?;
    (segment_name(number, SegmentFormat::MpegTs) == name).then_some(number)
}

fn segment_name(number: u32, format: SegmentFormat) -> String {
    format!("seg_{number:05}.{}", format.extension())
}

struct Session {
    user_id: i64,
    medium: Medium,
    segments: SegmentFormat,
    dir: PathBuf,
    /// Held by everyone who reads from `dir`, and by the one who deletes it.
    files: Arc<RwLock<()>>,
    last_access: Mutex<Instant>,
    /// Highest segment the player asked for, and how many FFmpeg has finished.
    requested: AtomicU32,
    produced: AtomicU32,
    exited: AtomicBool,
    /// FFmpeg is gone without having finished the playlist. Set before `exited`.
    failed: AtomicBool,
    paused: AtomicBool,
    pid: Mutex<Option<u32>>,
    stop: CancellationToken,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Session {
    fn new(user_id: i64, medium: Medium, segments: SegmentFormat, dir: PathBuf) -> Self {
        Self {
            user_id,
            medium,
            segments,
            dir,
            files: Arc::default(),
            last_access: Mutex::new(Instant::now()),
            requested: AtomicU32::new(0),
            produced: AtomicU32::new(0),
            exited: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            pid: Mutex::new(None),
            stop: CancellationToken::new(),
            task: Mutex::new(None),
        }
    }

    fn segment(&self, number: u32) -> PathBuf {
        self.dir.join(segment_name(number, self.segments))
    }

    fn is_complete(&self) -> bool {
        self.exited.load(Acquire) && !self.failed.load(Relaxed)
    }

    /// Records how FFmpeg ended, once it has.
    async fn ended(&self, status: std::io::Result<std::process::ExitStatus>) {
        *self.pid.lock() = None;
        let playlist = tokio::fs::read_to_string(self.dir.join(PLAYLIST)).await.unwrap_or_default();
        let ok = status.as_ref().is_ok_and(std::process::ExitStatus::success);
        if !ok || !playlist.contains("#EXT-X-ENDLIST") {
            let log = tokio::fs::read_to_string(self.dir.join(LOG)).await.unwrap_or_default();
            let tail: Vec<&str> = log.lines().rev().take(5).collect();
            let tail = tail.into_iter().rev().collect::<Vec<_>>().join(" | ");
            let status = status.map_or_else(|err| err.to_string(), |status| status.to_string());
            tracing::error!("ffmpeg ended before the video did ({status}): {tail}");
            self.failed.store(true, Relaxed);
        }
        self.exited.store(true, Release);
    }

    fn signal(&self, pause: bool) {
        #[cfg(unix)]
        if let Some(pid) = *self.pid.lock()
            && let Ok(pid) = libc::pid_t::try_from(pid)
        {
            // SAFETY: `pid` is our own child. It is cleared as soon as the child has been
            // waited for, so it cannot refer to an unrelated process.
            unsafe { libc::kill(pid, if pause { libc::SIGSTOP } else { libc::SIGCONT }) };
            self.paused.store(pause, Relaxed);
        }
        #[cfg(not(unix))]
        let _ = pause;
    }

    /// How many segments FFmpeg has finished by now.
    fn count_produced(&self) -> u32 {
        let mut produced = self.produced.load(Relaxed);
        while self.segment(produced).exists() {
            produced += 1;
        }
        self.produced.fetch_max(produced, Relaxed).max(produced)
    }

    fn throttle(&self) {
        if self.exited.load(Relaxed) {
            return;
        }
        let produced = self.count_produced();
        let ahead = produced.saturating_sub(self.requested.load(Relaxed));
        let paused = self.paused.load(Relaxed);
        let (pause_ahead, resume_ahead) = self.medium.lead();
        if !paused && ahead > pause_ahead {
            self.signal(true);
        } else if paused && ahead < resume_ahead {
            self.signal(false);
        }
    }
}

/// Access to the segments of a session. They stay where they are for as long as this exists,
/// even if the session ends or another one takes its place.
pub struct Lease {
    session: Arc<Session>,
    _files: OwnedRwLockReadGuard<()>,
}

impl Lease {
    /// Whether the session has a segment, or will before long: after `ahead` others at most.
    pub fn reaches(&self, number: u32, ahead: u32) -> bool {
        let session = &self.session;
        session.segment(number).exists()
            || !session.exited.load(Relaxed) && number <= session.count_produced().saturating_add(ahead)
    }

    /// Whether FFmpeg has come to the end, so that there will not be any more segments.
    pub fn is_complete(&self) -> bool {
        self.session.is_complete()
    }

    /// A segment as soon as it is finished, or `None` if the session is stopped before that.
    /// Asks FFmpeg to go on if it is paused, so only for segments that it [`reaches`](Self::reaches).
    pub async fn segment(&self, number: u32) -> ApiResult<Option<Vec<u8>>> {
        let session = &self.session;
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            *session.last_access.lock() = Instant::now();
            session.requested.fetch_max(number, Relaxed);
            // Read before looking for the segment, which may be FFmpeg's last act.
            let (stopped, exited) = (session.stop.is_cancelled(), session.exited.load(Acquire));
            match tokio::fs::read(session.segment(number)).await {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                result => return Ok(Some(result?)),
            }
            if stopped {
                return Ok(None);
            }
            if exited && !session.failed.load(Relaxed) {
                return Err(ApiError::not_found("Segment"));
            }
            if exited || Instant::now() > deadline {
                return Err(failure(StatusCode::BAD_GATEWAY));
            }
            tokio::select! {
                () = tokio::time::sleep(Duration::from_millis(50)) => {}
                () = session.stop.cancelled() => {}
            }
        }
    }

    /// The initialization segment, which is there before a session counts as started.
    pub async fn init(&self) -> ApiResult<Vec<u8>> {
        *self.session.last_access.lock() = Instant::now();
        Ok(tokio::fs::read(self.session.dir.join(INIT)).await?)
    }
}

#[derive(Debug, Serialize)]
pub struct Started {
    pub session_id: String,
    pub playlist_url: String,
    pub mode: Mode,
    pub hw_accel: &'static str,
}

pub struct Transcoder {
    root: PathBuf,
    idle: Duration,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

impl Transcoder {
    /// Leftovers of a previous run are deleted.
    pub fn new(root: PathBuf, idle: Duration) -> std::io::Result<Self> {
        if root.exists() {
            std::fs::remove_dir_all(&root)?;
        }
        std::fs::create_dir_all(&root)?;
        Ok(Self { root, idle, sessions: Mutex::default() })
    }

    /// Number of FFmpeg processes that are still running.
    pub fn active_jobs(&self) -> usize {
        self.sessions.lock().values().filter(|s| !s.exited.load(Relaxed)).count()
    }

    /// Starts FFmpeg and waits for the first segment. If a hardware encoder fails, the
    /// session falls back to software.
    pub async fn start(
        &self,
        ffmpeg: &Ffmpeg,
        plan: &Plan,
        accel: HwAccel,
        user_id: i64,
        max_jobs: u32,
    ) -> ApiResult<Started> {
        let mode = plan.mode();
        let accel = plan.encoder(accel);
        let max_jobs = max_jobs as usize;
        let launch = |accel| {
            self.launch(ffmpeg, move |dir| plan.args(accel, dir), Medium::Video, plan.segments, user_id, max_jobs)
        };
        let mut result = launch(accel).await;
        let mut used = accel;
        if let Err(err) = &result
            && err.code == "transcode_failed"
            && accel != HwAccel::None
        {
            tracing::warn!("{} failed, falling back to software encoding", accel.encoder());
            used = HwAccel::None;
            result = launch(used).await;
        }
        Ok(Self::started(result?, mode, used))
    }

    /// Like [`Self::start`], for music.
    pub async fn start_audio(&self, ffmpeg: &Ffmpeg, plan: &AudioPlan, user_id: i64) -> ApiResult<Started> {
        let args = |dir: &Path| plan.args(dir);
        let session = self.launch(ffmpeg, args, Medium::Audio, plan.segments, user_id, MAX_AUDIO_JOBS).await?;
        Ok(Self::started(session, Mode::Transcode, HwAccel::None))
    }

    fn started(session_id: String, mode: Mode, used: HwAccel) -> Started {
        Started {
            playlist_url: format!("/api/v1/stream/hls/{session_id}/{PLAYLIST}"),
            session_id,
            mode,
            hw_accel: used.as_str(),
        }
    }

    async fn launch(
        &self,
        ffmpeg: &Ffmpeg,
        args: impl FnOnce(&Path) -> Vec<OsString>,
        medium: Medium,
        segments: SegmentFormat,
        user_id: i64,
        max_jobs: usize,
    ) -> ApiResult<String> {
        let id = hex::encode(rand::random::<[u8; 16]>());
        let dir = self.root.join(&id);
        let session = Arc::new(Session::new(user_id, medium, segments, dir.clone()));
        {
            // Checked and registered under one lock, so the limits hold under load.
            let mut sessions = self.sessions.lock();
            let max_sessions = max_jobs * SESSIONS_PER_JOB;
            let same_medium = || sessions.iter().filter(|(_, s)| s.medium == medium);
            let count = same_medium().count();
            // The user's own sessions make room, beginning with the one unused for longest.
            let own = same_medium().filter(|(_, s)| s.user_id == user_id);
            let mut own: Vec<(Instant, String)> = own.map(|(id, s)| (*s.last_access.lock(), id.clone())).collect();
            own.sort_unstable();
            let excess = |count: usize, max: usize| (count + 1).saturating_sub(max);
            own.truncate(excess(own.len(), medium.max_per_user()).max(excess(count, max_sessions)));
            let is_evicted = |id: &String| own.iter().any(|(_, own)| own == id);
            let running = same_medium().filter(|(id, s)| !s.exited.load(Relaxed) && !is_evicted(id)).count();
            if running >= max_jobs || count - own.len() >= max_sessions {
                return Err(ApiError::unavailable(
                    "transcode_limit",
                    format!("All {max_jobs} transcoding slots are in use, please try again later"),
                ));
            }
            for (_, id) in own {
                if let Some(old) = sessions.remove(&id) {
                    tracing::debug!("stream {id} makes room for a new one");
                    old.stop.cancel();
                }
            }
            sessions.insert(id.clone(), session.clone());
        }
        // Unregisters the session if anything below fails or the request is dropped.
        let guard = Registration { transcoder: self, id: &id, keep: false };

        std::fs::create_dir_all(&dir)?;
        let mut child = tokio::process::Command::new(&ffmpeg.ffmpeg)
            .args(args(&dir))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join(LOG))?)
            .kill_on_drop(true)
            .spawn()?;
        *session.pid.lock() = child.id();
        let watched = session.clone();
        *session.task.lock() = Some(tokio::spawn(async move {
            tokio::select! {
                status = child.wait() => {
                    watched.ended(status).await;
                    watched.stop.cancelled().await;
                }
                () = watched.stop.cancelled() => {
                    *watched.pid.lock() = None;
                    let _ = child.kill().await;
                    watched.exited.store(true, Release);
                }
            }
            // Whoever is still waiting for a segment gives up now that the session has stopped.
            let _files = watched.files.write().await;
            let _ = tokio::fs::remove_dir_all(&watched.dir).await;
        }));

        let playlist = dir.join(PLAYLIST);
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if session.stop.is_cancelled() {
                return Err(ApiError::conflict("session_replaced", "A newer stream has taken the place of this one"));
            }
            // Read before looking for the playlist, which may be FFmpeg's last act.
            let exited = session.exited.load(Acquire);
            let failed = session.failed.load(Relaxed);
            if !failed && tokio::fs::try_exists(&playlist).await? {
                break;
            }
            if exited || Instant::now() > deadline {
                if !exited {
                    tracing::error!("ffmpeg did not produce anything within {}s", START_TIMEOUT.as_secs());
                }
                return Err(failure(StatusCode::INTERNAL_SERVER_ERROR));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        guard.keep();
        Ok(id)
    }

    /// Path of a file inside a session. Only the user who started it gets access. A playlist
    /// that will never be completed is an error, or players would wait for the rest forever.
    pub fn file(&self, id: &str, user_id: i64, name: &str) -> ApiResult<PathBuf> {
        let session = self.session(id, user_id)?;
        *session.last_access.lock() = Instant::now();
        let path = session.dir.join(name);
        if name != PLAYLIST {
            let number = segment_number(name).ok_or_else(|| ApiError::not_found("Segment"))?;
            // Requests arrive in any order, and some are for segments that do not exist. Those
            // must not make the player look further ahead than it is.
            if path.exists() {
                session.requested.fetch_max(number, Relaxed);
            }
        } else if session.failed.load(Relaxed) {
            return Err(failure(StatusCode::BAD_GATEWAY));
        }
        Ok(path)
    }

    /// Access to the segments of a running or finished session, for the user who started it.
    pub fn lease(&self, id: &str, user_id: i64) -> ApiResult<Lease> {
        let gone = || ApiError::not_found("Stream session");
        let session = self.session(id, user_id)?;
        let files = session.files.clone().try_read_owned().map_err(|_| gone())?;
        // Checked while nobody can delete anything: it may have been stopped in between.
        if session.stop.is_cancelled() { Err(gone()) } else { Ok(Lease { session, _files: files }) }
    }

    /// Whether FFmpeg has exited cleanly with a finished playlist for this session.
    pub fn is_complete(&self, id: &str, user_id: i64) -> bool {
        self.session(id, user_id).is_ok_and(|session| session.is_complete())
    }

    fn session(&self, id: &str, user_id: i64) -> ApiResult<Arc<Session>> {
        let session = self.sessions.lock().get(id).cloned();
        session.filter(|s| s.user_id == user_id).ok_or_else(|| ApiError::not_found("Stream session"))
    }

    pub fn stop(&self, id: &str, user_id: i64) -> ApiResult<()> {
        self.session(id, user_id)?;
        self.remove(id);
        Ok(())
    }

    fn remove(&self, id: &str) {
        if let Some(session) = self.sessions.lock().remove(id) {
            session.stop.cancel();
        }
    }

    /// Pauses encoders that are far ahead and ends sessions nobody is watching.
    pub async fn supervise(&self) {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let sessions: Vec<_> = self.sessions.lock().iter().map(|(id, s)| (id.clone(), s.clone())).collect();
            for (id, session) in sessions {
                if session.last_access.lock().elapsed() > self.idle {
                    tracing::info!("stopping idle stream {id}");
                    self.remove(&id);
                } else {
                    session.throttle();
                }
            }
        }
    }

    /// Kills every encoder and waits until they are gone.
    pub async fn shutdown(&self) {
        let sessions: Vec<_> = self.sessions.lock().drain().map(|(_, s)| s).collect();
        for session in &sessions {
            session.stop.cancel();
        }
        for session in sessions {
            let task = session.task.lock().take();
            if let Some(task) = task {
                let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
            }
        }
    }
}

fn failure(status: StatusCode) -> ApiError {
    ApiError::new(status, "transcode_failed", "This file could not be transcoded")
}

struct Registration<'a> {
    transcoder: &'a Transcoder,
    id: &'a str,
    keep: bool,
}

impl Registration<'_> {
    fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        if !self.keep {
            self.transcoder.remove(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(quality: Quality, codec: &str, size: (u32, u32)) -> Plan {
        Plan {
            source: Source {
                path: "/media/Ranma ½ (1992).ogm".into(),
                video_codec: Some(codec.into()),
                pix_fmt: Some("yuv420p".into()),
                width: Some(size.0),
                height: Some(size.1),
                hdr: false,
                audio: Some((1, "aac".into(), Some(2))),
            },
            quality,
            start_sec: 0.0,
            can_tonemap: true,
            whole_timeline: false,
            target: None,
            segments: SegmentFormat::MpegTs,
        }
    }

    fn args(plan: &Plan, accel: HwAccel) -> String {
        let args = plan.args(accel, Path::new("/tmp/s"));
        args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn vaapi_command_line() {
        let args = args(&plan(Quality::Original, "mpeg4", (640, 480)), HwAccel::Vaapi);
        assert!(
            args.contains("-vaapi_device /dev/dri/renderD128 -protocol_whitelist file -format_whitelist "),
            "{args}"
        );
        assert!(args.contains(" -i file:/media/Ranma ½ (1992).ogm"), "{args}");
        assert!(args.contains("-vf format=nv12,hwupload -c:v h264_vaapi"), "{args}");
    }

    #[test]
    fn every_encoder_is_supported() {
        for (accel, want) in [
            (HwAccel::Vaapi, "format=nv12,hwupload,scale_vaapi=w=1280:h=720 -c:v h264_vaapi"),
            (HwAccel::Qsv, "scale=1280:720,format=nv12 -c:v h264_qsv"),
            (HwAccel::Nvenc, "scale=1280:720,format=yuv420p -c:v h264_nvenc"),
            (HwAccel::Videotoolbox, "scale=1280:720,format=yuv420p -c:v h264_videotoolbox"),
            (HwAccel::None, "scale=1280:720,format=yuv420p -c:v libx264"),
        ] {
            let args = args(&plan(Quality::P720, "hevc", (3840, 2160)), accel);
            assert!(args.contains(want), "{args}");
        }
    }

    #[test]
    fn remuxes_browser_friendly_video() {
        let mut plan = plan(Quality::Original, "h264", (1920, 1080));
        plan.source.path = "/media/a.mkv".into();
        assert_eq!(plan.mode(), Mode::Remux);
        let line = args(&plan, HwAccel::Vaapi);
        assert!(line.contains("-c:v copy") && line.contains("-c:a copy"), "{line}");
        assert!(!line.contains("vaapi") && !line.contains("-ss"), "{line}");

        plan.source.audio = Some((1, "ac3".into(), Some(6)));
        assert!(args(&plan, HwAccel::None).contains("-c:v copy -c:a aac"));
        for pix_fmt in ["yuv420p10le", "yuv422p", "yuv444p"] {
            plan.source.pix_fmt = Some(pix_fmt.into());
            assert_eq!(plan.mode(), Mode::Transcode, "{pix_fmt}");
        }
    }

    #[test]
    fn seeking_is_exact_and_therefore_never_copies() {
        let mut plan = plan(Quality::Original, "h264", (1920, 1080));
        plan.source.path = "/media/a.mkv".into();
        plan.start_sec = 0.5;
        assert_eq!(plan.mode(), Mode::Transcode);
        let line = args(&plan, HwAccel::None);
        assert!(line.contains("-ss 0.500 -protocol_whitelist") && line.contains("-c:v libx264"), "{line}");
        assert!(!line.contains("copy"), "{line}");
    }

    #[test]
    fn parts_of_a_whole_timeline_are_encoded_with_absolute_timestamps() {
        let mut plan = plan(Quality::Original, "h264", (1920, 1080));
        plan.source.path = "/media/a.mkv".into();
        plan.whole_timeline = true;
        assert_eq!(plan.mode(), Mode::Transcode);
        assert!(!args(&plan, HwAccel::None).contains("-output_ts_offset"));
        plan.start_sec = 40.0;
        let line = args(&plan, HwAccel::None);
        assert!(line.contains("-ss 40.000") && line.contains("-output_ts_offset 40.000 -f hls"), "{line}");
    }

    #[test]
    fn targets_follow_the_limits() {
        let of = |total, max_height, source| {
            let limits = Limits { total_kbps: total, max_height, ..Limits::default() };
            Target::within(&limits, AudioCodec::Aac, None, Some(source))
        };
        let plain = Quality::Original.target(Some(2160));
        assert_eq!(of(None, None, 2160).map(|t| (t.kbps, t.limit)), Some((plain.kbps, plain.limit)));
        assert_eq!(of(Some(120_000), None, 2160), of(None, None, 2160));
        assert_eq!(of(None, Some(1080), 1080), of(None, None, 1080));
        for (total, max_height, want, audio) in [
            (Some(20_000), None, 1440, 192),
            (Some(5_000), None, 1080, 192),
            (Some(3_000), None, 720, 192),
            (Some(3_000), Some(480), 480, 192),
            (None, Some(1080), 1080, 192),
            (Some(1_500), None, 480, 128),
            (Some(720), None, 360, 96),
            (Some(420), None, 240, 64),
            (Some(256), Some(1080), 240, 64),
        ] {
            let target = of(total, max_height, 2160).unwrap();
            assert_eq!((target.limit.max_height, target.audio.kbps), (Some(want), audio), "{total:?} {max_height:?}");
        }
        for total in [0, 1, 64, 200] {
            assert_eq!(of(Some(total), None, 1080), None, "{total}");
        }
        for total in 220..60_000 {
            let target = of(Some(total), None, 1080).unwrap();
            let bandwidth = target.bandwidth();
            assert!(bandwidth <= total * 1000, "{total}: {bandwidth}");
            // Without leaving much of it unused, up to what is always enough.
            assert!(bandwidth >= total * 980 || target.max_kbps == 15_000, "{total}: {bandwidth}");
        }
        let limits =
            |video, audio, channels| Limits { video_kbps: video, audio_kbps: audio, channels, ..Limits::default() };
        let of = |limits| Target::within(&limits, AudioCodec::Aac, None, Some(1080));
        assert_eq!(of(limits(Some(700), None, None)).unwrap().max_kbps, 700);
        assert_eq!(of(limits(None, Some(80), Some(1))).unwrap().audio.args()[2..6], ["-b:a", "80k", "-ac", "1"]);
        assert_eq!(of(limits(None, None, Some(8))).unwrap().audio.channels, 2);
        assert_eq!(of(limits(Some(1), None, None)).or(of(limits(None, Some(1), None))), None);

        // Ultrawide 1920x800 with MaxWidth=1280 must keep width <= 1280 (1280x532, not 1728x720).
        let mut ultrawide = plan(Quality::Original, "hevc", (1920, 800));
        ultrawide.target = Target::within(
            &Limits { max_width: Some(1280), ..Limits::default() },
            AudioCodec::Aac,
            Some(1920),
            Some(800),
        );
        assert_eq!(ultrawide.target_size(), Some((1280, 532)));
    }

    #[test]
    fn little_bandwidth_is_spent_on_a_small_picture() {
        let mut plan = plan(Quality::Original, "hevc", (3840, 2160));
        plan.whole_timeline = true;
        let limits = Limits { total_kbps: Some(420), ..Limits::default() };
        plan.target = Target::within(&limits, AudioCodec::Aac, Some(3840), Some(2160));
        let line = args(&plan, HwAccel::Videotoolbox);
        assert!(line.contains("-vf fps='min(source_fps,30)',scale=426:240,format=yuv420p"), "{line}");
        assert!(line.contains("-b:v 221k -maxrate 277k -bufsize 138k"), "{line}");
        assert!(line.contains("-c:a aac -b:a 64k -ac 2 -ar 48000"), "{line}");
        assert_eq!(plan.encoder(HwAccel::Videotoolbox), HwAccel::None);
        // The size of a file that could not be examined is limited as well.
        plan.source.height = None;
        assert!(args(&plan, HwAccel::None).contains("min(426,iw)"));
        plan.target = Target::within(&Limits::default(), AudioCodec::Aac, None, None);
        assert_eq!(plan.encoder(HwAccel::Videotoolbox), HwAccel::Videotoolbox);
    }

    #[test]
    fn music_is_cut_into_segments_of_either_kind() {
        let line = |codec, segments, start_sec| {
            let target = AudioTarget { sample_rate: codec_rate(codec), ..AudioTarget::stereo(codec, 128) };
            let plan = AudioPlan { path: "/media/a.flac".into(), target, segments, start_sec };
            let args = plan.args(Path::new("/tmp/s"));
            args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")
        };
        fn codec_rate(codec: AudioCodec) -> u32 {
            codec.sample_rate(Some(44_100))
        }
        let ts = line(AudioCodec::Aac, SegmentFormat::MpegTs, 0.0);
        assert!(ts.contains("-map 0:a:0 -vn") && ts.contains("-c:a aac -b:a 128k -ac 2 -ar 44100 -f hls"), "{ts}");
        assert!(ts.ends_with("/tmp/s/seg_%05d.ts /tmp/s/index.m3u8") && !ts.contains("-ss"), "{ts}");
        let mp4 = line(AudioCodec::Opus, SegmentFormat::Fmp4, 8.0);
        assert!(mp4.contains("-ss 8.000") && mp4.contains("-output_ts_offset 8.000"), "{mp4}");
        assert!(mp4.contains("-ar 48000") && mp4.contains("-hls_segment_type fmp4"), "{mp4}");
        assert!(mp4.contains("movflags=+frag_discont") && mp4.contains("/seg_%05d.m4s"), "{mp4}");
        assert!(!line(AudioCodec::Flac, SegmentFormat::Fmp4, 0.0).contains("-b:a"));
    }

    #[test]
    fn unknown_audio_is_still_included() {
        let mut plan = plan(Quality::Original, "h264", (1920, 1080));
        plan.source.path = "/media/a.mkv".into();
        assert!(args(&plan, HwAccel::None).contains("-map 0:V:0 -map 0:1 "));
        plan.source.audio = None;
        let line = args(&plan, HwAccel::None);
        assert!(line.contains("-map 0:V:0 -map 0:a:0? ") && line.contains("-c:a aac"), "{line}");
    }

    #[test]
    fn unreliable_timestamps_are_never_copied() {
        for (name, mode) in [
            ("a.mkv", Mode::Remux),
            ("a.avi", Mode::Transcode),
            ("a.divx", Mode::Transcode),
            ("Ranma ½ (1992).OGM", Mode::Transcode),
        ] {
            let mut plan = plan(Quality::Original, "h264", (640, 480));
            plan.source.path = name.into();
            assert_eq!(plan.mode(), mode, "{name}");
            assert_eq!(args(&plan, HwAccel::None).contains("-c:a copy"), mode == Mode::Remux, "{name}");
        }
    }

    #[test]
    fn scales_down_to_even_sizes_only() {
        let size = |q, s| plan(q, "hevc", s).target_size();
        assert_eq!(size(Quality::P1080, (3840, 1600)), Some((1920, 800)));
        assert_eq!(size(Quality::P1080, (1280, 720)), None);
        assert_eq!(size(Quality::P480, (720, 576)), Some((600, 480)));
        assert_eq!(size(Quality::Original, (853, 479)), Some((852, 478)));
    }

    #[test]
    fn hdr_is_tone_mapped_when_possible() {
        let mut plan = plan(Quality::P1080, "hevc", (3840, 2160));
        plan.source.hdr = true;
        assert!(args(&plan, HwAccel::Vaapi).contains("scale=1920:1080,zscale=t=linear"));
        plan.can_tonemap = false;
        assert!(!args(&plan, HwAccel::Vaapi).contains("zscale"));
    }

    #[test]
    fn only_existing_segments_move_the_player_and_only_forward() {
        let dir = tempfile::tempdir().unwrap();
        let transcoder = Transcoder::new(dir.path().join("t"), Duration::from_secs(60)).unwrap();
        let session = Arc::new(Session::new(1, Medium::Video, SegmentFormat::MpegTs, dir.path().to_owned()));
        transcoder.sessions.lock().insert("a".into(), session.clone());
        for number in 0..8 {
            std::fs::write(dir.path().join(segment_name(number, SegmentFormat::MpegTs)), "").unwrap();
        }
        for (asked, want) in [(3, 3), (7, 7), (2, 7), (99_999, 7)] {
            transcoder.file("a", 1, &segment_name(asked, SegmentFormat::MpegTs)).unwrap();
            assert_eq!(session.requested.load(Relaxed), want, "{asked}");
        }
    }

    /// A session as if FFmpeg had been started, with one finished segment.
    fn session(transcoder: &Transcoder, id: &str) -> Arc<Session> {
        let dir = transcoder.root.join(id);
        std::fs::create_dir(&dir).unwrap();
        let session = Arc::new(Session::new(1, Medium::Video, SegmentFormat::MpegTs, dir));
        std::fs::write(session.segment(0), "first").unwrap();
        transcoder.sessions.lock().insert(id.into(), session.clone());
        session
    }

    #[tokio::test]
    async fn segments_stay_while_somebody_reads_them() {
        let dir = tempfile::tempdir().unwrap();
        let transcoder = Transcoder::new(dir.path().join("t"), Duration::from_secs(60)).unwrap();
        let session = session(&transcoder, "a");
        assert!(transcoder.lease("a", 2).is_err());
        let lease = transcoder.lease("a", 1).unwrap();
        // One reader waits for a segment that is never going to be there.
        let waiting = transcoder.lease("a", 1).unwrap();
        let waiting = tokio::spawn(async move { waiting.segment(1).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!waiting.is_finished());

        transcoder.stop("a", 1).unwrap();
        assert!(transcoder.lease("a", 1).is_err());
        let ended = tokio::time::timeout(Duration::from_secs(1), waiting).await.unwrap().unwrap();
        assert!(ended.unwrap().is_none());
        // Nobody may delete the files yet, and what is there can still be read.
        assert!(session.files.try_write().is_err());
        assert_eq!(lease.segment(0).await.unwrap().unwrap(), b"first");
        drop(lease);
        assert!(session.files.try_write().is_ok());
    }

    #[test]
    fn segment_names_are_strict() {
        assert_eq!(segment_number("seg_00012.ts"), Some(12));
        assert_eq!(segment_number("seg_123456.ts"), Some(123_456));
        for bad in [
            "",
            "seg_.ts",
            "seg_12.ts",
            "seg_000012.ts",
            "seg_00012.ts.tmp",
            "../seg_00012.ts",
            "seg_0001a.ts",
            "seg_+0012.ts",
            "ffmpeg.log",
            "seg_00012.mp4",
            "seg_00012.ts\0",
        ] {
            assert_eq!(segment_number(bad), None, "{bad}");
        }
    }
}
