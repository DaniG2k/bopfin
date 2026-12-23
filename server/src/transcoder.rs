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
    media_stream::{MediaStream, StreamKind},
    probe::MediaInfo,
    stream_builder::{
        self, ClientProfile, PlaybackPlan, PlaybackRequest, ResolutionLimit, ResolutionNormalizer, StreamAction,
    },
};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::{
    error::{ApiError, ApiResult},
    ffmpeg::{BASE_ARGS, Ffmpeg, HwAccel, input_args},
};

const SEGMENT_SECS: u32 = 4;
/// FFmpeg is paused once it is this many segments ahead of the player, and resumed when
/// the lead shrinks to the second number. Keeps disk and CPU use proportional to what is
/// actually watched.
const PAUSE_AHEAD: u32 = 45;
const RESUME_AHEAD: u32 = 20;
const START_TIMEOUT: Duration = Duration::from_secs(45);
/// Sessions per user, whether FFmpeg is still running or not: finished ones take up as much
/// disk space as the video. Enough for a few devices, or a few seeks in quick succession.
const MAX_SESSIONS_PER_USER: usize = 3;
/// Sessions of all users together, for each job that may run at the same time.
const SESSIONS_PER_JOB: usize = 2;
pub const PLAYLIST: &str = "index.m3u8";
const LOG: &str = "ffmpeg.log";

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
}

impl Plan {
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
        let copy = self.quality == Quality::Original && self.start_sec <= 0.0 && playable;
        if copy { Mode::Remux } else { Mode::Transcode }
    }

    /// Output size when it differs from the source. Always even, never upscaled.
    fn target_size(&self) -> Option<(u32, u32)> {
        let source = (self.source.width?, self.source.height?);
        let size = ResolutionNormalizer::fit(source.0, source.1, self.quality.limit());
        (size != source).then_some(size)
    }

    fn bitrate_kbps(&self) -> u32 {
        match self.quality {
            Quality::Original if self.source.height.unwrap_or(0) > 1200 => 20_000,
            Quality::Original => 10_000,
            Quality::P1080 => 8_000,
            Quality::P720 => 4_000,
            Quality::P480 => 1_500,
        }
    }

    fn video_filter(&self, accel: HwAccel) -> String {
        let size = self.target_size();
        let mut filters: Vec<String> = Vec::new();
        let tonemap = self.source.hdr && self.can_tonemap;
        // VAAPI scales on the GPU, but tone mapping needs the frame in memory, where a
        // smaller picture is a lot less work.
        let scale_on_gpu = accel == HwAccel::Vaapi && !tonemap;
        if !scale_on_gpu {
            match size {
                Some((w, h)) => filters.push(format!("scale={w}:{h}")),
                None if self.source.height.is_none() => filters
                    .push(format!("scale=-2:'trunc(min({},ih)/2)*2'", self.quality.limit().max_height.unwrap_or(4320))),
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
                let rate = self.bitrate_kbps();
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
                    add(&["-b:v", &format!("{rate}k")]);
                }
                add(&["-maxrate", &format!("{}k", rate * 3 / 2), "-bufsize", &format!("{}k", rate * 2)]);
                add(&["-force_key_frames", &format!("expr:gte(t,n_forced*{SEGMENT_SECS})")]);
            }
        }
        if mode == Mode::Remux && self.playback().audio == Some(StreamAction::Copy) {
            add(&["-c:a", "copy"]);
        } else {
            add(&["-c:a", "aac", "-b:a", "192k", "-ac", "2", "-ar", "48000"]);
        }
        add(&["-f", "hls", "-hls_time", &SEGMENT_SECS.to_string(), "-hls_list_size", "0"]);
        add(&["-hls_playlist_type", "event", "-hls_segment_type", "mpegts"]);
        add(&["-hls_flags", "independent_segments+temp_file", "-hls_segment_filename"]);
        args.push(dir.join("seg_%05d.ts").into());
        args.push(dir.join(PLAYLIST).into());
        args
    }
}

/// Number of a segment, if `name` is exactly what FFmpeg was told to write. Nothing else
/// ever reaches the filesystem.
pub fn segment_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("seg_")?.strip_suffix(".ts")?;
    let valid = (5..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    let number: u32 = digits.parse().ok().filter(|_| valid)?;
    (segment_name(number) == name).then_some(number)
}

fn segment_name(number: u32) -> String {
    format!("seg_{number:05}.ts")
}

struct Session {
    user_id: i64,
    dir: PathBuf,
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

    fn throttle(&self) {
        if self.exited.load(Relaxed) {
            return;
        }
        let mut produced = self.produced.load(Relaxed);
        while self.dir.join(segment_name(produced)).exists() {
            produced += 1;
        }
        self.produced.store(produced, Relaxed);
        let ahead = produced.saturating_sub(self.requested.load(Relaxed));
        let paused = self.paused.load(Relaxed);
        if !paused && ahead > PAUSE_AHEAD {
            self.signal(true);
        } else if paused && ahead < RESUME_AHEAD {
            self.signal(false);
        }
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
        let accel = if mode == Mode::Remux { HwAccel::None } else { accel };
        let mut result = self.launch(ffmpeg, plan, accel, user_id, max_jobs).await;
        let mut used = accel;
        if let Err(err) = &result
            && err.code == "transcode_failed"
            && accel != HwAccel::None
        {
            tracing::warn!("{} failed, falling back to software encoding", accel.encoder());
            used = HwAccel::None;
            result = self.launch(ffmpeg, plan, used, user_id, max_jobs).await;
        }
        let session_id = result?;
        Ok(Started {
            playlist_url: format!("/api/v1/stream/hls/{session_id}/{PLAYLIST}"),
            session_id,
            mode,
            hw_accel: used.as_str(),
        })
    }

    async fn launch(
        &self,
        ffmpeg: &Ffmpeg,
        plan: &Plan,
        accel: HwAccel,
        user_id: i64,
        max_jobs: u32,
    ) -> ApiResult<String> {
        let id = hex::encode(rand::random::<[u8; 16]>());
        let dir = self.root.join(&id);
        let session = Arc::new(Session {
            user_id,
            dir: dir.clone(),
            last_access: Mutex::new(Instant::now()),
            requested: AtomicU32::new(0),
            produced: AtomicU32::new(0),
            exited: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            pid: Mutex::new(None),
            stop: CancellationToken::new(),
            task: Mutex::new(None),
        });
        {
            // Checked and registered under one lock, so the limits hold under load.
            let mut sessions = self.sessions.lock();
            let max_jobs = max_jobs as usize;
            let max_sessions = max_jobs * SESSIONS_PER_JOB;
            // The user's own sessions make room, beginning with the one unused for longest.
            let own = sessions.iter().filter(|(_, s)| s.user_id == user_id);
            let mut own: Vec<(Instant, String)> = own.map(|(id, s)| (*s.last_access.lock(), id.clone())).collect();
            own.sort_unstable();
            let excess = |count: usize, max: usize| (count + 1).saturating_sub(max);
            own.truncate(excess(own.len(), MAX_SESSIONS_PER_USER).max(excess(sessions.len(), max_sessions)));
            let is_evicted = |id: &String| own.iter().any(|(_, own)| own == id);
            let running = sessions.iter().filter(|(id, s)| !s.exited.load(Relaxed) && !is_evicted(id)).count();
            if running >= max_jobs || sessions.len() - own.len() >= max_sessions {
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
            .args(plan.args(accel, &dir))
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

    /// Whether FFmpeg has exited cleanly with a finished playlist for this session.
    pub fn is_complete(&self, id: &str, user_id: i64) -> bool {
        self.session(id, user_id).is_ok_and(|session| session.exited.load(Acquire) && !session.failed.load(Relaxed))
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
        let session = Arc::new(Session {
            user_id: 1,
            dir: dir.path().to_owned(),
            last_access: Mutex::new(Instant::now()),
            requested: AtomicU32::new(0),
            produced: AtomicU32::new(0),
            exited: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            pid: Mutex::new(None),
            stop: CancellationToken::new(),
            task: Mutex::new(None),
        });
        transcoder.sessions.lock().insert("a".into(), session.clone());
        for number in 0..8 {
            std::fs::write(dir.path().join(segment_name(number)), "").unwrap();
        }
        for (asked, want) in [(3, 3), (7, 7), (2, 7), (99_999, 7)] {
            transcoder.file("a", 1, &segment_name(asked)).unwrap();
            assert_eq!(session.requested.load(Relaxed), want, "{asked}");
        }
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
