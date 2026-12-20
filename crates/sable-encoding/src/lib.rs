//! Pure decision-making and text processing for media playback.
//!
//! Nothing here spawns a process or touches the filesystem: callers hand in
//! `ffprobe`/`ffmpeg` output or subtitle bytes and get plain values back.
#![forbid(unsafe_code)]

macro_rules! pattern {
    ($expr:literal) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($expr).expect("invalid pattern"));
        &*RE
    }};
}

pub mod encoder_validator;
pub mod hls;
pub mod media_stream;
pub mod mime_types;
pub mod probe;
pub mod stream_builder;
pub mod subtitles;

/// The text after the last dot of the final path component, or the whole
/// input when it has neither a dot nor a separator (a bare `mkv`).
fn extension(path: &str) -> Option<&str> {
    let leaf = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match leaf.rsplit_once('.') {
        Some((_, ext)) => Some(ext),
        None if leaf.len() == path.len() => Some(leaf),
        None => None,
    }
    .filter(|ext| !ext.is_empty())
}
