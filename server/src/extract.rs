//! Audio metadata: pure-Rust tag reading with `lofty`, falling back to `ffprobe` for
//! formats it does not know (WMA) and finally to the file path.

use std::path::Path;

use lofty::{
    config::ParseOptions,
    file::{AudioFile, FileType, TaggedFile, TaggedFileExt},
    picture::PictureType,
    probe::Probe,
    tag::{Accessor, ItemKey, Tag},
};

use crate::{
    ffmpeg::Ffmpeg,
    parser::{self, TrackName},
};

#[derive(Clone, Debug, Default)]
pub struct AudioMeta {
    pub title: String,
    pub artist: String,
    /// `None` when neither the tags nor a compilation flag say who the album is by.
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    pub duration_sec: f64,
    pub bitrate_kbps: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub codec: String,
    pub lossless: bool,
    pub cover: Option<Vec<u8>>,
}

pub const VARIOUS_ARTISTS: &str = "Various Artists";
const UNKNOWN_ARTIST: &str = "Unknown Artist";

/// Never fails: an unreadable file still yields whatever its path reveals.
pub fn read_audio(path: &Path, rel: &str, want_cover: bool, ffmpeg: &Ffmpeg) -> AudioMeta {
    let mut meta = AudioMeta::default();
    match read_lofty(path, want_cover) {
        Ok(file) => from_lofty(&mut meta, &file, want_cover),
        Err(err) => match ffmpeg.probe_available.then(|| ffmpeg.probe(path)) {
            Some(Ok(probe)) => from_probe(&mut meta, &probe),
            Some(Err(probe_err)) => tracing::warn!("cannot read {rel}: {err}; ffprobe: {probe_err:#}"),
            None => tracing::warn!("cannot read {rel}: {err}"),
        },
    }
    if meta.codec.is_empty() {
        meta.codec = codec_from_ext(&parser::split_ext(rel).1).to_owned();
    }
    meta.lossless = is_lossless(&meta.codec);
    fill_from_path(&mut meta, parser::parse_track(rel));
    meta
}

fn read_lofty(path: &Path, want_cover: bool) -> anyhow::Result<TaggedFile> {
    let mut options = ParseOptions::new();
    options.read_cover_art(want_cover);
    // Trust the content over the extension; `.alac` for one is not a known extension.
    Ok(Probe::open(path)?.options(options).guess_file_type()?.read()?)
}

fn clean(s: &str) -> Option<String> {
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.to_owned())
}

/// First of several values that were joined into one field.
fn first_value(s: &str) -> Option<String> {
    s.split([';', '\0']).find_map(clean)
}

fn year_of(s: &str) -> Option<i64> {
    s.trim().get(..4)?.parse().ok().filter(|y| (1000..=2200).contains(y))
}

fn from_lofty(meta: &mut AudioMeta, file: &TaggedFile, want_cover: bool) {
    let props = file.properties();
    meta.duration_sec = props.duration().as_secs_f64();
    meta.bitrate_kbps = props.audio_bitrate().or(props.overall_bitrate()).filter(|b| *b > 0).map(i64::from);
    meta.sample_rate = props.sample_rate().map(i64::from);
    meta.channels = props.channels().map(i64::from);
    meta.codec = match file.file_type() {
        FileType::Aac => "aac",
        FileType::Aiff | FileType::Wav => "pcm",
        FileType::Ape => "ape",
        FileType::Flac => "flac",
        FileType::Mpeg => "mp3",
        // Only lossless MP4 streams report a bit depth.
        FileType::Mp4 if props.bit_depth().is_some() => "alac",
        FileType::Mp4 => "aac",
        FileType::Opus => "opus",
        FileType::Vorbis => "vorbis",
        FileType::Speex => "speex",
        FileType::WavPack => "wavpack",
        _ => "",
    }
    .to_owned();

    // The primary tag wins, but an ID3v1 or APE tag may know something it does not.
    let primary = file.primary_tag();
    let tags: Vec<&Tag> = primary
        .into_iter()
        .chain(file.tags().iter().filter(|t| primary.is_none_or(|p| p.tag_type() != t.tag_type())))
        .collect();
    let text = |key: ItemKey| tags.iter().find_map(|t| clean(t.get_string(key)?));
    let number = |get: fn(&Tag) -> Option<u32>| tags.iter().find_map(|t| get(t)).map(i64::from).filter(|n| *n > 0);

    meta.title = text(ItemKey::TrackTitle).unwrap_or_default();
    meta.artist = text(ItemKey::TrackArtist).map(|a| a.replace('\0', "; ")).unwrap_or_default();
    meta.album = text(ItemKey::AlbumTitle);
    meta.genre = text(ItemKey::Genre).and_then(|g| first_value(&g));
    meta.album_artist = text(ItemKey::AlbumArtist).or_else(|| {
        let compilation = text(ItemKey::FlagCompilation).is_some_and(|f| f == "1" || f.eq_ignore_ascii_case("true"));
        compilation.then(|| VARIOUS_ARTISTS.to_owned())
    });
    meta.year = tags
        .iter()
        .find_map(|t| t.date())
        .map(|d| i64::from(d.year))
        .filter(|y| *y > 0)
        .or_else(|| text(ItemKey::Year).and_then(|y| year_of(&y)));
    meta.track_number = number(|t| t.track());
    meta.disc_number = number(|t| t.disk());
    if want_cover {
        let pictures = || tags.iter().flat_map(|t| t.pictures());
        meta.cover = pictures()
            .find(|p| p.pic_type() == PictureType::CoverFront)
            .or_else(|| pictures().next())
            .map(|p| p.data().to_vec());
    }
}

fn from_probe(meta: &mut AudioMeta, probe: &crate::ffmpeg::Probe) {
    let tag = |name: &str| probe.tag(name).and_then(clean);
    let leading_number = |name: &str| probe.tag(name)?.split('/').next()?.trim().parse::<i64>().ok().filter(|n| *n > 0);
    meta.title = tag("title").unwrap_or_default();
    meta.artist = tag("artist").unwrap_or_default();
    meta.album = tag("album");
    meta.album_artist = tag("album_artist").or_else(|| tag("albumartist"));
    meta.genre = tag("genre").and_then(|g| first_value(&g));
    meta.year = tag("date").or_else(|| tag("year")).and_then(|y| year_of(&y));
    meta.track_number = leading_number("track");
    meta.disc_number = leading_number("disc");
    meta.duration_sec = probe.duration_sec;
    meta.bitrate_kbps = probe.bitrate_kbps;
    if let Some(audio) = probe.audio() {
        meta.codec = if audio.codec.starts_with("pcm_") { "pcm".into() } else { audio.codec.clone() };
        meta.sample_rate = audio.sample_rate;
        meta.channels = audio.channels;
    }
}

fn fill_from_path(meta: &mut AudioMeta, name: TrackName) {
    if meta.title.is_empty() {
        meta.title = name.title;
        meta.track_number = meta.track_number.or(name.track);
    }
    if meta.artist.is_empty() {
        meta.artist = meta.album_artist.clone().or(name.artist).unwrap_or_else(|| UNKNOWN_ARTIST.into());
    }
    meta.album = meta.album.take().or(name.album);
    meta.disc_number = meta.disc_number.or(name.disc);
}

fn codec_from_ext(ext: &str) -> &'static str {
    match ext {
        "mp3" => "mp3",
        "flac" => "flac",
        "m4a" | "aac" => "aac",
        "alac" => "alac",
        "ogg" | "oga" => "vorbis",
        "opus" => "opus",
        "wav" | "aiff" | "aif" => "pcm",
        "wv" => "wavpack",
        "ape" => "ape",
        "wma" => "wma",
        _ => "unknown",
    }
}

fn is_lossless(codec: &str) -> bool {
    matches!(codec, "flac" | "alac" | "pcm" | "wavpack" | "ape" | "wmalossless" | "tta")
}
