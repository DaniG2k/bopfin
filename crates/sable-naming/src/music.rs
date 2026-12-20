//! Audio extensions, album discs and track prefixes.
use crate::{has_extension, leaf, parent, stem};

pub fn is_audio(path: &str) -> bool {
    has_extension(
        path,
        &[
            "aa", "aax", "aac", "ac3", "aif", "aiff", "alac", "ape", "dff", "dsf", "dts", "eac3",
            "flac", "m4a", "m4b", "mka", "mp2", "mp3", "mpc", "oga", "ogg", "opus", "wav", "wma",
            "wv",
        ],
    )
}

pub fn disc_number(path: &str) -> Option<u16> {
    let d = pattern!(r"(?i)^(?:cd|disc|disk|vol(?:ume)?)\s*-?\s*([0-9]+)\s*(?:\(.*\))?$");
    d.captures(leaf(path))?[1].parse().ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track<'a> {
    pub disc: Option<u16>,
    pub track: Option<u16>,
    pub title: &'a str,
}

/// An explicit disc-track prefix wins over the album folder.
pub fn parse_track(path: &str) -> Option<Track<'_>> {
    let name = stem(path).trim();
    if !is_audio(path) || name.is_empty() {
        return None;
    }
    let mut disc = disc_number(parent(path));
    let mut track = None;
    let mut title = name;
    if let Some(c) = pattern!(r"^(?:([0-9]+)-)?([0-9]+)(?:[ ._-]+(.+)|$)").captures(name) {
        disc = c.get(1).and_then(|m| m.as_str().parse().ok()).or(disc);
        track = c[2].parse().ok();
        title = c.get(3).map_or("", |m| m.as_str());
    }
    Some(Track { disc, track, title })
}
