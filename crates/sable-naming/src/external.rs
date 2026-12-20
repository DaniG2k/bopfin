//! Sidecar subtitles and audio tracks.
use crate::{has_extension, leaf, music, stem, video};
use isolang::Language;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExternalPathParser {
    Subtitle,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalTrack<'a> {
    pub path: &'a str,
    pub title: Option<String>,
    pub language: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
    pub is_hearing_impaired: bool,
}

impl ExternalPathParser {
    /// Match a media filename or stem exactly before parsing its dot-delimited suffix.
    pub fn parse<'a>(self, path: &'a str, media: &str) -> Option<ExternalTrack<'a>> {
        let base = if video::is_video(media) {
            stem(media)
        } else {
            leaf(media)
        };
        let name = stem(path);
        if base.is_empty() || !name.get(..base.len())?.eq_ignore_ascii_case(base) {
            return None;
        }
        let suffix = &name[base.len()..];
        if !suffix.is_empty() && !suffix.starts_with('.') {
            return None;
        }
        self.parse_file(path, suffix)
    }

    /// Parse a known suffix (e.g. ".commentary.en.default") after matching a sidecar.
    pub fn parse_file<'a>(self, path: &'a str, suffix: &str) -> Option<ExternalTrack<'a>> {
        let valid = match self {
            Self::Audio => music::is_audio(path),
            Self::Subtitle => has_extension(
                path,
                &[
                    "ass", "ssa", "srt", "vtt", "sub", "idx", "smi", "sami", "sup", "mks", "ttml",
                ],
            ),
        };
        if !valid || stem(path).is_empty() {
            return None;
        }
        let mut track = ExternalTrack {
            path,
            title: None,
            language: None,
            is_default: false,
            is_forced: false,
            is_hearing_impaired: false,
        };
        let mut title = Vec::new();
        let mut hi = false;
        for token in suffix.split('.').rev().filter(|s| !s.is_empty()) {
            match token.to_ascii_lowercase().as_str() {
                "default" => track.is_default = true,
                "forced" | "foreign" => track.is_forced = true,
                "sdh" | "cc" => track.is_hearing_impaired = true,
                "hi" => hi = true,
                code if track.language.is_none() => {
                    if let Some(lang) = language(code) {
                        track.language = Some(lang);
                    } else {
                        title.push(token);
                    }
                }
                _ => title.push(token),
            }
        }
        if hi {
            if track.language.is_some() {
                track.is_hearing_impaired = true;
            } else {
                track.language = Some("hin".into());
            }
        }
        if !title.is_empty() {
            title.reverse();
            track.title = Some(title.join("."));
        }
        Some(track)
    }
}

fn language(tag: &str) -> Option<String> {
    let (base, variant) = tag.split_once('-').unwrap_or((tag, ""));
    let code = match base {
        "ze" | "chi" => "zho",
        "gre" => "ell",
        "fr" | "fre" | "fra" => "fre",
        "ger" => "deu",
        "dut" => "nld",
        _ => Language::from_639_1(base)
            .or_else(|| Language::from_639_3(base))?
            .to_639_3(),
    };
    if tag == base {
        return Some(code.to_owned());
    }
    pattern!(r"^(?:[a-z]{4}-)?(?:[a-z]{2,4}|[0-9]{3})$")
        .is_match(variant)
        .then(|| tag.to_owned())
}
