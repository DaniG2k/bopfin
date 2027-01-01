//! HLS as Jellyfin clients expect it: a playlist of a whole video or track, in which players
//! jump to wherever they like, including to where the user left off.
//!
//! Bopfin's own transcoder sessions begin at one point and grow from there. So the playlist
//! is made up from the length of the file, and behind it is one session at a time. As long as
//! a player reads on, it gets the segments of that session. When it asks for one that the
//! session does not have and will not have soon, a new session takes over from that point.
//!
//! Players ask for several segments at once, in any order. Whoever has been promised a segment
//! holds a [`Lease`], so that nothing is deleted while it is being read. Whoever was still
//! waiting for one when a session was replaced turns to the next session.

use std::{
    collections::HashMap,
    sync::{
        Arc, OnceLock,
        atomic::{
            AtomicBool,
            Ordering::{Acquire, Release},
        },
    },
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use sable_encoding::hls::{MasterPlaylist, MediaPlaylist, SegmentFormat, Variant, compute_equal_length_segments};
use tokio_util::sync::CancellationToken;

use super::id::ItemId;
use crate::{
    api::stream::{HlsRequest, start_audio_hls, start_hls},
    error::{ApiError, ApiResult},
    models::Id,
    state::AppState,
    streaming::AudioTarget,
    transcoder::{Lease, SEGMENT_SECS, Started, Target},
};

/// Streams of one user that are remembered. An old one makes room for a new one. Music players
/// open one for every track in advance.
const MAX_PER_USER: usize = 64;
/// A stream nobody has asked anything of for this long has been abandoned. Its transcoder
/// session is long gone by then.
const MAX_IDLE: Duration = Duration::from_secs(12 * 3600);
/// How long a segment may take, however often its session is replaced meanwhile.
const MAX_WAIT: Duration = Duration::from_secs(90);

/// What to turn a file into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output {
    Video { audio_track: Option<i64>, target: Target },
    Audio(AudioTarget),
}

impl Output {
    /// Bits per second at most.
    pub fn bandwidth(&self) -> u64 {
        match self {
            Self::Video { target, .. } => target.bandwidth(),
            Self::Audio(target) => target.bandwidth(),
        }
    }

    /// Waiting for this many segments is still quicker than starting a new session.
    fn ahead(&self) -> u32 {
        match self {
            Self::Video { .. } => 6,
            Self::Audio(_) => 30,
        }
    }

    /// A last segment that is shorter than this may never be written, so it is not promised.
    fn min_tail_secs(&self) -> f64 {
        match self {
            // A few pictures, which some files count and do not have.
            Self::Video { .. } => 0.5,
            Self::Audio(_) => 0.1,
        }
    }
}

/// What makes two requests ask for the same stream.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub item: ItemId,
    pub play_session: Option<String>,
    pub device_id: Option<String>,
    pub output: Output,
    pub format: SegmentFormat,
    pub runtime_sec: f64,
}

impl Stream {
    /// Lengths of the segments.
    fn segments(&self) -> ApiResult<Vec<Duration>> {
        let target = f64::from(SEGMENT_SECS);
        let rest = self.runtime_sec % target;
        let is_tail_lost = self.runtime_sec > target && rest < self.output.min_tail_secs();
        let length = if is_tail_lost { self.runtime_sec - rest } else { self.runtime_sec };
        let length = Duration::try_from_secs_f64(length)?;
        Ok(compute_equal_length_segments(Duration::from_secs(SEGMENT_SECS.into()), length)?)
    }

    fn mime(&self) -> &'static str {
        match (self.format, self.output) {
            (SegmentFormat::Fmp4, Output::Audio(_)) => "audio/mp4",
            (SegmentFormat::Fmp4, _) => "video/mp4",
            _ => "video/mp2t",
        }
    }

    /// What a link in the playlist stands for.
    fn part(&self, file: &str) -> Option<Part> {
        if self.format == SegmentFormat::Fmp4 && file == "init.mp4" {
            return Some(Part::Init);
        }
        let number = file.strip_suffix(self.format.extension())?.strip_suffix('.')?;
        number.parse().ok().map(Part::Segment)
    }

    pub fn is_audio(&self) -> bool {
        matches!(self.output, Output::Audio(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// What fMP4 segments cannot be decoded without. The same for all sessions of a stream.
    Init,
    Segment(u32),
}

struct Entry {
    user_id: i64,
    stream: Stream,
    /// How many there are in the playlist.
    segments: u32,
    init: OnceLock<Vec<u8>>,
    last_used: Mutex<Instant>,
    closed: AtomicBool,
    /// Cancelled to interrupt a session that is just starting. That can take a while, during
    /// which `encoder` is locked. Every interruption leaves a new token behind.
    interruption: Mutex<CancellationToken>,
    /// The transcoder session behind the stream, and the number of its first segment.
    encoder: tokio::sync::Mutex<Option<(u32, String)>>,
}

fn missing() -> ApiError {
    ApiError::not_found("Segment")
}

impl Entry {
    fn interrupt(&self) {
        std::mem::take(&mut *self.interruption.lock()).cancel();
    }

    /// Nobody gets anything from this stream any more.
    fn close(&self) {
        // In this order, see `lease`.
        self.closed.store(true, Release);
        self.interrupt();
    }

    /// Ends the session behind the stream.
    async fn stop(&self, app: &AppState) {
        if let Some((_, session)) = self.encoder.lock().await.take() {
            // It may have ended by itself.
            let _ = app.transcoder.stop(&session, self.user_id);
        }
    }

    async fn start(&self, app: &AppState, number: u32) -> ApiResult<Started> {
        let start_sec = f64::from(number) * f64::from(SEGMENT_SECS);
        let segments = self.stream.format;
        match (self.stream.output, self.stream.item) {
            (Output::Audio(target), ItemId::Track(id)) => {
                start_audio_hls(app, self.user_id, Id(id), target, segments, start_sec).await
            }
            (Output::Video { audio_track, target }, ItemId::Movie(id) | ItemId::Episode(id)) => {
                let request = HlsRequest {
                    quality: None,
                    audio_track,
                    start_sec: Some(start_sec),
                    whole_timeline: true,
                    target: Some(target),
                    segments,
                };
                start_hls(app, self.user_id, Id(id), request).await
            }
            _ => Err(missing()),
        }
    }

    /// Access to a session that has a segment or is about to, and the segment's number in
    /// there. `None` if another reader replaced the session before it could be leased.
    async fn lease(&self, app: &AppState, number: u32, stop: &CancellationToken) -> ApiResult<Option<(Lease, u32)>> {
        if stop.is_cancelled() || self.closed.load(Acquire) {
            return Err(missing());
        }
        // Only one request may start a session. A stop interrupts readers waiting in line too,
        // so they cannot restart FFmpeg against the next generation's token.
        let mut encoder = tokio::select! {
            biased;
            () = stop.cancelled() => return Err(missing()),
            guard = self.encoder.lock() => guard,
        };
        if stop.is_cancelled() || self.closed.load(Acquire) {
            return Err(missing());
        }
        if let Some((first, session)) = encoder.as_ref().filter(|(first, _)| *first <= number)
            && let Ok(lease) = app.transcoder.lease(session, self.user_id)
        {
            if lease.reaches(number - first, self.stream.output.ahead()) {
                return Ok(Some((lease, number - first)));
            }
            if lease.is_complete() {
                // The file turned out to be shorter than its length says.
                return Err(missing());
            }
        }
        if let Some((_, old)) = encoder.take() {
            let _ = app.transcoder.stop(&old, self.user_id);
        }
        let session = tokio::select! {
            biased;
            // Dropping the other future ends FFmpeg.
            () = stop.cancelled() => return Err(missing()),
            started = self.start(app, number) => started?.session_id,
        };
        if stop.is_cancelled() || self.closed.load(Acquire) {
            let _ = app.transcoder.stop(&session, self.user_id);
            return Err(missing());
        }
        // Before anybody else gets to replace the session. So at least this request is served.
        let lease = app.transcoder.lease(&session, self.user_id);
        *encoder = Some((number, session));
        Ok(lease.ok().map(|lease| (lease, 0)))
    }

    /// The initialization segment of whichever session there is.
    async fn init(&self, app: &AppState, stop: &CancellationToken) -> ApiResult<Option<Vec<u8>>> {
        if let Some(init) = self.init.get() {
            return Ok(Some(init.clone()));
        }
        let first = tokio::select! {
            biased;
            () = stop.cancelled() => return Err(missing()),
            guard = self.encoder.lock() => guard.as_ref().map_or(0, |(first, _)| *first),
        };
        let Some((lease, _)) = self.lease(app, first, stop).await? else { return Ok(None) };
        let init = tokio::select! {
            biased;
            () = stop.cancelled() => return Err(missing()),
            init = lease.init() => init?,
        };
        Ok(Some(self.init.get_or_init(|| init).clone()))
    }

    async fn read(&self, app: &AppState, part: Part) -> ApiResult<Vec<u8>> {
        // Bind this read to the current cancellation generation: an interruption ends every
        // request that was already in flight, while later requests get the replacement token.
        let stop = self.interruption.lock().clone();
        let deadline = Instant::now() + MAX_WAIT;
        while Instant::now() < deadline {
            if stop.is_cancelled() || self.closed.load(Acquire) {
                return Err(missing());
            }
            let found = match part {
                Part::Init => self.init(app, &stop).await?,
                Part::Segment(number) => match self.lease(app, number, &stop).await? {
                    Some((lease, number)) => tokio::select! {
                        biased;
                        () = stop.cancelled() => return Err(missing()),
                        bytes = lease.segment(number) => bytes?,
                    },
                    None => None,
                },
            };
            if let Some(bytes) = found {
                return Ok(bytes);
            }
        }
        Err(ApiError::unavailable("transcode_failed", "Other requests kept interrupting this one"))
    }
}

#[derive(Default)]
pub struct Streams(Mutex<HashMap<String, Arc<Entry>>>);

impl Streams {
    /// The id of a stream, which is a new one unless the same was opened before.
    pub fn open(&self, user_id: i64, stream: Stream) -> ApiResult<String> {
        let segments = u32::try_from(stream.segments()?.len())?;
        let now = Instant::now();
        let mut streams = self.0.lock();
        streams.retain(|_, entry| now.duration_since(*entry.last_used.lock()) < MAX_IDLE);
        if let Some((id, entry)) = streams.iter().find(|(_, e)| e.user_id == user_id && e.stream == stream) {
            *entry.last_used.lock() = now;
            return Ok(id.clone());
        }
        let own = || streams.iter().filter(|(_, entry)| entry.user_id == user_id);
        if own().count() >= MAX_PER_USER
            && let Some(oldest) = own().min_by_key(|(_, entry)| *entry.last_used.lock()).map(|(id, _)| id.clone())
            && let Some(entry) = streams.remove(&oldest)
        {
            // Its transcoder session ends by itself, as soon as it is idle.
            entry.close();
        }
        let id = hex::encode(rand::random::<[u8; 16]>());
        let entry = Entry {
            user_id,
            stream,
            segments,
            init: OnceLock::new(),
            last_used: Mutex::new(now),
            closed: AtomicBool::new(false),
            interruption: Mutex::default(),
            encoder: tokio::sync::Mutex::default(),
        };
        streams.insert(id.clone(), Arc::new(entry));
        Ok(id)
    }

    /// Ends the streams of a user that `is_meant` selects, and their transcoder sessions, even
    /// those that are only just starting.
    pub async fn close(&self, app: &AppState, user_id: i64, is_meant: impl Fn(&Stream) -> bool) {
        self.close_matching(app, |e| e.user_id == user_id && is_meant(&e.stream)).await;
    }

    /// A deleted track is gone for every user and device.
    pub async fn close_track(&self, app: &AppState, id: Id) {
        self.close_matching(app, |e| e.stream.item == ItemId::Track(id.0)).await;
    }

    async fn close_matching(&self, app: &AppState, matches: impl Fn(&Entry) -> bool) {
        let closed: Vec<_> = {
            let mut streams = self.0.lock();
            streams.extract_if(|_, e| matches(e)).map(|(_, entry)| entry).collect()
        };
        closed.iter().for_each(|entry| entry.close());
        for entry in closed {
            entry.stop(app).await;
        }
    }

    /// Ends the transcoder sessions of some streams like [`Self::close`]. The streams remain,
    /// and start new ones if somebody comes back to them.
    pub async fn rest(&self, app: &AppState, user_id: i64, is_meant: impl Fn(&Stream) -> bool) {
        let resting: Vec<_> = {
            let streams = self.0.lock();
            streams.values().filter(|e| e.user_id == user_id && is_meant(&e.stream)).cloned().collect()
        };
        resting.iter().for_each(|entry| entry.interrupt());
        for entry in resting {
            entry.stop(app).await;
        }
    }

    /// The content of a file from the playlist and its type, once it is there. Only the user
    /// who opened the stream gets any.
    pub async fn file(
        &self,
        app: &AppState,
        user_id: i64,
        item: ItemId,
        id: &str,
        file: &str,
    ) -> ApiResult<(&'static str, Vec<u8>)> {
        let entry = self.0.lock().get(id).cloned();
        let entry = entry.filter(|e| e.user_id == user_id && e.stream.item == item).ok_or_else(missing)?;
        *entry.last_used.lock() = Instant::now();
        let part = entry.stream.part(file).ok_or_else(missing)?;
        if matches!(part, Part::Segment(number) if number >= entry.segments) {
            return Err(missing());
        }
        Ok((entry.stream.mime(), entry.read(app, part).await?))
    }
}

/// The playlist of a stream. Its links are relative, so they also work behind a proxy that
/// serves Bopfin from a subfolder.
pub fn media_playlist(id: &str, stream: &Stream, query: String) -> ApiResult<String> {
    let playlist =
        MediaPlaylist { segments: stream.segments()?, format: stream.format, uri_prefix: format!("hls/{id}/"), query };
    Ok(playlist.render()?)
}

/// A playlist that leads to the one playlist there is.
pub fn master_playlist(bandwidth: u64, query: &str) -> ApiResult<String> {
    let variant = Variant { uri: format!("main.m3u8?{query}"), bandwidth, ..Variant::default() };
    Ok(MasterPlaylist { variants: vec![variant], subtitles: Vec::new() }.render()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{streaming::AudioCodec, transcoder::Limits};

    const MUSIC: Output =
        Output::Audio(AudioTarget { codec: AudioCodec::Aac, kbps: 192, channels: 2, sample_rate: 48_000 });

    fn stream(movie: i64, session: &str) -> Stream {
        let target = Target::within(&Limits::default(), AudioCodec::Aac, None, None).unwrap();
        Stream {
            item: ItemId::Movie(movie),
            play_session: Some(session.into()),
            device_id: None,
            output: Output::Video { audio_track: None, target },
            format: SegmentFormat::MpegTs,
            runtime_sec: 100.0,
        }
    }

    #[test]
    fn the_same_request_gets_the_same_stream() {
        let streams = Streams::default();
        let id = streams.open(1, stream(1, "a")).unwrap();
        assert_eq!(streams.open(1, stream(1, "a")).unwrap(), id);
        for (user_id, other) in [
            (2, stream(1, "a")),
            (1, stream(2, "a")),
            (1, stream(1, "b")),
            (1, Stream { format: SegmentFormat::Fmp4, ..stream(1, "a") }),
            (1, Stream { output: MUSIC, ..stream(1, "a") }),
        ] {
            assert_ne!(streams.open(user_id, other).unwrap(), id);
        }
    }

    #[test]
    fn streams_do_not_pile_up() {
        let streams = Streams::default();
        let open = |user_id, movie| streams.open(user_id, stream(movie, "a")).unwrap();
        let other = open(2, 1);
        let ids: Vec<String> = (0..80).map(|movie| open(1, movie)).collect();
        let known = streams.0.lock();
        assert_eq!(known.len(), MAX_PER_USER + 1);
        assert!(known.contains_key(&other) && known.contains_key(ids.last().unwrap()));
        assert!(!known.contains_key(&ids[0]));
    }

    #[test]
    fn segments_cover_the_file() {
        let lengths =
            |stream: &Stream| -> Vec<u128> { stream.segments().unwrap().iter().map(Duration::as_millis).collect() };
        let video = |runtime_sec| Stream { runtime_sec, ..stream(1, "a") };
        assert_eq!(lengths(&video(10.0)), [4000, 4000, 2000]);
        assert_eq!(lengths(&video(8.0)), [4000, 4000]);
        // A tail of a few frames is not worth a segment, unless it is all there is.
        assert_eq!(lengths(&video(8.2)), [4000, 4000]);
        assert_eq!(lengths(&video(0.3)), [300]);
        // The end of a track would be missed.
        assert_eq!(lengths(&Stream { output: MUSIC, ..video(8.2) }), [4000, 4000, 200]);
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(Streams::default().open(1, video(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn playlists_lead_to_segments() {
        let video = Stream { runtime_sec: 6.0, ..stream(1, "a") };
        let playlist = media_playlist("abc", &video, "api_key=x".into()).unwrap();
        assert!(playlist.contains("#EXT-X-PLAYLIST-TYPE:VOD") && playlist.ends_with("#EXT-X-ENDLIST\n"));
        assert!(playlist.contains("#EXTINF:2.000000,\nhls/abc/1.ts?api_key=x\n"), "{playlist}");
        assert!(master_playlist(6_192_000, "a=b").unwrap().contains("BANDWIDTH=6192000\nmain.m3u8?a=b\n"));

        let music = Stream { output: MUSIC, format: SegmentFormat::Fmp4, ..video.clone() };
        let playlist = media_playlist("abc", &music, "api_key=x".into()).unwrap();
        assert!(playlist.contains("#EXT-X-MAP:URI=\"hls/abc/init.mp4?api_key=x\""), "{playlist}");
        assert!(playlist.contains("\nhls/abc/1.m4s?api_key=x\n"), "{playlist}");

        assert_eq!((video.part("12.ts"), video.mime()), (Some(Part::Segment(12)), "video/mp2t"));
        assert_eq!((music.part("12.m4s"), music.mime()), (Some(Part::Segment(12)), "audio/mp4"));
        assert_eq!((music.part("init.mp4"), video.part("init.mp4")), (Some(Part::Init), None));
        for bad in ["12", "ts", ".ts", "-1.ts", "12.m4s", "../1.ts", "99999999999.ts"] {
            assert_eq!(video.part(bad), None, "{bad}");
        }
    }
}
