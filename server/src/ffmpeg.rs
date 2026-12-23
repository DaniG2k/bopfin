//! Everything that shells out to `ffmpeg`/`ffprobe` synchronously: capability detection,
//! stream probing and frame grabs. All of it degrades gracefully when they are missing.

use std::{
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::LazyLock,
    time::{Duration, Instant},
};

use anyhow::{Context, bail};
use sable_encoding::{
    media_stream::{MediaStream, VideoRange, VideoRangeType},
    probe::normalize,
};
use serde::{Deserialize, Serialize};

/// Machines with more than one GPU may need another one than the first.
pub static VAAPI_DEVICE: LazyLock<String> = LazyLock::new(|| vaapi_device(std::env::var("BOPFIN_VAAPI_DEVICE").ok()));

fn vaapi_device(configured: Option<String>) -> String {
    // Docker Compose passes variables that are not set on as empty ones.
    configured.filter(|path| !path.trim().is_empty()).unwrap_or_else(|| "/dev/dri/renderD128".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HwAccel {
    Vaapi,
    Qsv,
    Nvenc,
    Videotoolbox,
    /// Software encoding with libx264.
    None,
}

impl HwAccel {
    /// Detection order. Every candidate is verified with a real encode, so the order only
    /// matters on machines where several of them work.
    const CANDIDATES: [Self; 4] = [Self::Nvenc, Self::Qsv, Self::Vaapi, Self::Videotoolbox];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vaapi => "vaapi",
            Self::Qsv => "qsv",
            Self::Nvenc => "nvenc",
            Self::Videotoolbox => "videotoolbox",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::CANDIDATES.into_iter().chain([Self::None]).find(|a| a.as_str() == s)
    }

    pub fn encoder(self) -> &'static str {
        match self {
            Self::Vaapi => "h264_vaapi",
            Self::Qsv => "h264_qsv",
            Self::Nvenc => "h264_nvenc",
            Self::Videotoolbox => "h264_videotoolbox",
            Self::None => "libx264",
        }
    }

    /// Global options that have to precede `-i`.
    pub fn device_args(self) -> Vec<&'static str> {
        match self {
            Self::Vaapi => vec!["-vaapi_device", &VAAPI_DEVICE],
            _ => Vec::new(),
        }
    }

    /// Filters that hand software frames over to the encoder.
    pub fn upload_filter(self) -> &'static str {
        match self {
            Self::Vaapi => "format=nv12,hwupload",
            Self::Qsv => "format=nv12",
            _ => "format=yuv420p",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Ffmpeg {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub available: bool,
    pub probe_available: bool,
    /// `zscale` and `tonemap` are both present, so HDR can be mapped to SDR.
    pub can_tonemap: bool,
    encoders: String,
}

impl Ffmpeg {
    pub fn detect(ffmpeg: &Path, ffprobe: &Path) -> Self {
        let query = |bin: &Path, arg: &str| {
            let mut cmd = Command::new(bin);
            cmd.args(["-hide_banner", arg]);
            run(cmd, Duration::from_secs(10)).ok().map(|out| String::from_utf8_lossy(&out).into_owned())
        };
        let encoders = query(ffmpeg, "-encoders");
        let filters = query(ffmpeg, "-filters").unwrap_or_default();
        let this = Self {
            ffmpeg: ffmpeg.to_owned(),
            ffprobe: ffprobe.to_owned(),
            available: encoders.is_some(),
            probe_available: query(ffprobe, "-version").is_some(),
            can_tonemap: filters.contains(" zscale ") && filters.contains(" tonemap "),
            encoders: encoders.unwrap_or_default(),
        };
        if !this.available {
            tracing::warn!("ffmpeg not found: direct play only, no transcoding or thumbnails");
        }
        if !this.probe_available {
            tracing::warn!("ffprobe not found: video stream details will be unavailable");
        }
        this
    }

    /// Whether this build comes with an encoder, by FFmpeg's name for it.
    pub fn has_encoder(&self, name: &str) -> bool {
        self.encoders.split_whitespace().any(|word| word == name)
    }

    /// Finds the first hardware encoder that can actually encode a frame on this machine.
    pub fn detect_hw_accel(&self) -> HwAccel {
        HwAccel::CANDIDATES
            .into_iter()
            .find(|accel| self.encoders.contains(accel.encoder()) && self.test_encode(*accel))
            .unwrap_or(HwAccel::None)
    }

    fn test_encode(&self, accel: HwAccel) -> bool {
        if accel == HwAccel::Vaapi && !Path::new(&*VAAPI_DEVICE).exists() {
            return false;
        }
        let mut cmd = self.command();
        cmd.args(accel.device_args())
            .args(["-f", "lavfi", "-i", "color=c=black:s=640x360:r=25", "-frames:v", "5"])
            .args(["-vf", accel.upload_filter(), "-c:v", accel.encoder(), "-f", "null", "-"]);
        run(cmd, Duration::from_secs(15)).is_ok()
    }

    /// `ffmpeg` with the options shared by every invocation.
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(BASE_ARGS);
        cmd
    }

    pub fn probe(&self, path: &Path) -> anyhow::Result<Probe> {
        let mut cmd = Command::new(&self.ffprobe);
        cmd.args(["-v", "error", "-of", "json", "-show_format", "-show_streams"]).args(input_args(path));
        let out = run(cmd, Duration::from_secs(60))?;
        Probe::parse(&String::from_utf8_lossy(&out), path)
    }

    /// Grabs one high-quality JPEG frame. FFmpeg's `thumbnail` filter picks the most
    /// representative of 48 frames some way into the file, which skips black fades, blank
    /// titles and blurry transitions. Short or odd files fall back to a single frame.
    pub fn thumbnail(&self, path: &Path, runtime_sec: f64, max_width: u32) -> anyhow::Result<Vec<u8>> {
        let scale = format!("scale=w='trunc(min({max_width},iw*max(sar,1/100))/2)*2':h=-2,setsar=1");
        let representative = format!("thumbnail=n=48,{scale}");
        let attempts = [
            ((runtime_sec * 0.18).min(600.0), representative.as_str()),
            ((runtime_sec * 0.15).min(600.0), scale.as_str()),
            (0.0, scale.as_str()),
        ];
        let mut last_error = None;
        for (index, (seek, filter)) in attempts.into_iter().enumerate() {
            // Without a known runtime the last two attempts would be the same.
            if index == 2 && attempts[1].0 == 0.0 {
                break;
            }
            let mut cmd = self.command();
            cmd.args(["-ss", &format!("{seek:.3}")])
                .args(input_args(path))
                .args(["-map", "0:V:0", "-frames:v", "1", "-vf", filter])
                .args(["-c:v", "mjpeg", "-pix_fmt", "yuvj420p", "-q:v", "2", "-f", "image2pipe", "pipe:1"]);
            match run(cmd, Duration::from_secs(60)) {
                Ok(frame) if !frame.is_empty() => return Ok(frame),
                Ok(_) => {}
                Err(err) => last_error = Some(err),
            }
        }
        Err(last_error.unwrap_or_else(|| anyhow::anyhow!("no frame could be decoded")))
    }
}

pub const BASE_ARGS: [&str; 5] = ["-nostdin", "-hide_banner", "-loglevel", "error", "-y"];

/// Containers that hold media themselves. FFmpeg looks at the content and not at the name of a
/// file, and would otherwise follow a playlist (`ffconcat`, HLS, DASH, ...) that is called
/// `movie.mkv` to any file or address it names.
const FORMATS: &str =
    "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2,avi,mpegts,mpeg,mpegvideo,ogg,asf,flv,mp3,flac,aac,wav,aiff,ape,wv";

/// Options that open a media file, up to and including `-i`. They apply to FFmpeg and ffprobe.
///
/// Media paths are always absolute, but the explicit protocol also stops FFmpeg from
/// interpreting a name such as `concat:...` as anything but a file.
pub fn input_args(path: &Path) -> Vec<OsString> {
    let mut file = OsString::from("file:");
    file.push(path);
    let options = ["-protocol_whitelist", "file", "-format_whitelist", FORMATS, "-i"];
    options.into_iter().map(OsString::from).chain([file]).collect()
}

/// Runs a command to completion and returns stdout, killing it after `timeout`.
fn run(mut cmd: Command, timeout: Duration) -> anyhow::Result<Vec<u8>> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    };
    let stdout = drain(Box::new(child.stdout.take().context("stdout")?));
    let stderr = drain(Box::new(child.stderr.take().context("stderr")?));
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("timed out after {}s", timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = stdout.join().unwrap_or_default();
    if !status.success() {
        let stderr = stderr.join().unwrap_or_default();
        let message = String::from_utf8_lossy(&stderr);
        bail!("{status}: {}", message.lines().last().unwrap_or("no output"));
    }
    Ok(stdout)
}

#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub duration_sec: f64,
    pub bitrate_kbps: Option<i64>,
    pub video: Option<VideoStream>,
    pub streams: Vec<ProbeStream>,
    pub tags: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoStream {
    pub codec: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub pix_fmt: Option<String>,
    pub hdr: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeStream {
    pub index: i64,
    pub kind: &'static str,
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub channels: Option<i64>,
    pub sample_rate: Option<i64>,
    pub default: bool,
}

impl Probe {
    pub fn audio(&self) -> Option<&ProbeStream> {
        let mut audio = self.streams.iter().filter(|s| s.kind == "audio");
        audio.clone().find(|s| s.default).or_else(|| audio.next())
    }

    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(Deserialize)]
struct RawProbe {
    #[serde(default)]
    format: RawFormat,
    #[serde(default)]
    streams: Vec<RawStream>,
}

type Tags = serde_json::Map<String, serde_json::Value>;

#[derive(Default, Deserialize)]
struct RawFormat {
    duration: Option<String>,
    bit_rate: Option<String>,
    #[serde(default)]
    tags: Tags,
}

#[derive(Deserialize)]
struct RawStream {
    index: i64,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
    pix_fmt: Option<String>,
    channels: Option<i64>,
    sample_rate: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    tags: Tags,
    #[serde(default)]
    disposition: serde_json::Map<String, serde_json::Value>,
}

fn text_tags(tags: Tags) -> Vec<(String, String)> {
    tags.into_iter()
        .filter_map(|(k, v)| Some((k, v.as_str()?.trim().to_owned())))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// True for pictures that need tone mapping on an SDR screen. Dolby Vision without a
/// compatible base layer is left out: its colours cannot be converted by FFmpeg's filters.
fn is_tone_mappable(video: &MediaStream) -> bool {
    let (range, kind) = video.video_color_range();
    range == VideoRange::Hdr && kind != VideoRangeType::Dovi
}

impl Probe {
    fn parse(json: &str, path: &Path) -> anyhow::Result<Self> {
        let raw: RawProbe = serde_json::from_str(json).context("parsing ffprobe output")?;
        let info = normalize(json, &path.to_string_lossy()).context("parsing ffprobe output")?;
        Ok(Self::new(raw, info.video().is_some_and(is_tone_mappable)))
    }

    fn new(raw: RawProbe, hdr: bool) -> Self {
        let seconds = |s: &Option<String>| s.as_deref()?.parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0);
        let mut probe = Probe {
            duration_sec: seconds(&raw.format.duration)
                .or_else(|| raw.streams.iter().filter_map(|s| seconds(&s.duration)).reduce(f64::max))
                .unwrap_or(0.0),
            bitrate_kbps: raw.format.bit_rate.and_then(|b| b.parse::<i64>().ok()).map(|b| b / 1000),
            tags: text_tags(raw.format.tags),
            ..Default::default()
        };
        for stream in raw.streams {
            let flag = |name: &str| stream.disposition.get(name).and_then(|v| v.as_i64()) == Some(1);
            let kind = match stream.codec_type.as_deref() {
                // Cover art is stored as a video stream.
                Some("video") if !flag("attached_pic") => "video",
                Some("audio") => "audio",
                Some("subtitle") => "subtitle",
                _ => continue,
            };
            let default = flag("default");
            let codec = stream.codec_name.unwrap_or_else(|| "unknown".into());
            if kind == "video" && probe.video.is_none() {
                probe.video = Some(VideoStream {
                    codec: codec.clone(),
                    width: stream.width.filter(|w| *w > 0),
                    height: stream.height.filter(|h| *h > 0),
                    pix_fmt: stream.pix_fmt,
                    hdr,
                });
            }
            let tags = text_tags(stream.tags);
            let tag = |name: &str| tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
            let stream = ProbeStream {
                index: stream.index,
                kind,
                codec,
                language: tag("language").filter(|l| l != "und"),
                title: tag("title"),
                channels: stream.channels,
                sample_rate: stream.sample_rate.and_then(|r| r.parse().ok()),
                default,
            };
            // Ogg files carry their tags on the stream instead of the container.
            if kind == "audio" && probe.tags.is_empty() {
                probe.tags = tags;
            }
            probe.streams.push(stream);
        }
        probe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffprobe_json() {
        let probe = Probe::parse(
            r#"{"streams":[
                {"index":0,"codec_type":"video","codec_name":"hevc","width":3840,"height":1600,"pix_fmt":"yuv420p10le","color_transfer":"smpte2084","disposition":{"default":1,"attached_pic":0}},
                {"index":1,"codec_type":"audio","codec_name":"ac3","channels":6,"sample_rate":"48000","tags":{"language":"jpn"},"disposition":{"default":0}},
                {"index":2,"codec_type":"audio","codec_name":"aac","channels":2,"tags":{"language":"eng","title":"Stereo"},"disposition":{"default":1}},
                {"index":3,"codec_type":"subtitle","codec_name":"subrip","tags":{"language":"und"}},
                {"index":4,"codec_type":"video","codec_name":"mjpeg","disposition":{"attached_pic":1}},
                {"index":5,"codec_type":"attachment"}],
               "format":{"duration":"120.5","bit_rate":"5000000","tags":{"TITLE":"x"}}}"#,
            Path::new("/media/a.mkv"),
        )
        .unwrap();
        assert_eq!(probe.duration_sec, 120.5);
        assert!(probe.video.as_ref().unwrap().hdr);
        assert_eq!(probe.streams.len(), 4);
        assert_eq!(probe.audio().unwrap().index, 2);
        assert_eq!(probe.streams[3].language, None);
        assert_eq!(probe.tag("title"), Some("x"));
    }

    #[test]
    fn detects_hdr() {
        let hdr = |stream: &str| {
            let json = format!(
                r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"hevc","width":3840,"height":2160,{stream}}}],"format":{{}}}}"#
            );
            Probe::parse(&json, Path::new("/media/a.mkv")).unwrap().video.unwrap().hdr
        };
        assert!(hdr(r#""color_transfer":"smpte2084""#));
        assert!(hdr(r#""color_transfer":"arib-std-b67""#));
        assert!(!hdr(r#""color_transfer":"bt709""#));
        let dovi = |profile: u8, compatible: u8| {
            format!(
                r#""side_data_list":[{{"side_data_type":"DOVI configuration record","dv_profile":{profile},"rpu_present_flag":1,"bl_present_flag":1,"dv_bl_signal_compatibility_id":{compatible}}}]"#
            )
        };
        // Profile 8.2 has an SDR picture underneath, profile 5 nothing a filter understands.
        assert!(!hdr(&dovi(8, 2)) && !hdr(&dovi(5, 0)));
    }

    #[test]
    fn vaapi_device_can_be_configured() {
        for (configured, want) in [
            (None, "/dev/dri/renderD128"),
            (Some(""), "/dev/dri/renderD128"),
            (Some("/dev/dri/renderD129"), "/dev/dri/renderD129"),
        ] {
            assert_eq!(vaapi_device(configured.map(Into::into)), want);
        }
    }

    #[test]
    fn missing_binaries_are_not_fatal() {
        let ffmpeg = Ffmpeg::detect(Path::new("/nonexistent/ffmpeg"), Path::new("/nonexistent/ffprobe"));
        assert!(!ffmpeg.available && !ffmpeg.probe_available);
        assert_eq!(ffmpeg.detect_hw_accel(), HwAccel::None);
        assert!(ffmpeg.probe(Path::new("/x")).is_err());
    }
}
