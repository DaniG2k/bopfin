//! SubRip and (Advanced) SubStation Alpha parsing, and conversion to WebVTT.
//!
//! Parsers are lenient: a malformed cue is skipped, never an error, because a
//! track with one bad line is still worth showing.

use std::{borrow::Cow, collections::HashSet, fmt::Write, time::Duration};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::Encoding;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    /// The number in the file for SubRip, otherwise a 1-based position.
    pub number: u32,
    pub start: Duration,
    pub end: Duration,
    /// Source text with inline markup intact and `\n` line breaks.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleFormat {
    Srt,
    Ass,
    Ssa,
    Vtt,
}

impl SubtitleFormat {
    /// From a file extension or ffprobe codec name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "srt" | "subrip" => Some(Self::Srt),
            "ass" => Some(Self::Ass),
            "ssa" => Some(Self::Ssa),
            "vtt" | "webvtt" => Some(Self::Vtt),
            _ => None,
        }
    }
}

/// Parsed cues in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrack {
    pub format: SubtitleFormat,
    pub cues: Vec<Cue>,
}

pub trait SubtitleParser {
    fn parse(&self, input: &str) -> SubtitleTrack;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SrtParser;
#[derive(Debug, Clone, Copy, Default)]
pub struct AssParser;
#[derive(Debug, Clone, Copy, Default)]
pub struct SsaParser;

impl SubtitleParser for SrtParser {
    fn parse(&self, input: &str) -> SubtitleTrack {
        SubtitleTrack {
            format: SubtitleFormat::Srt,
            cues: parse_srt(&normalize(input)),
        }
    }
}

impl SubtitleParser for AssParser {
    fn parse(&self, input: &str) -> SubtitleTrack {
        SubtitleTrack {
            format: SubtitleFormat::Ass,
            cues: parse_events(&normalize(input)),
        }
    }
}

impl SubtitleParser for SsaParser {
    fn parse(&self, input: &str) -> SubtitleTrack {
        SubtitleTrack {
            format: SubtitleFormat::Ssa,
            cues: parse_events(&normalize(input)),
        }
    }
}

/// Decodes a subtitle file and converts it to WebVTT.
pub fn convert_to_webvtt(bytes: &[u8], format: SubtitleFormat) -> String {
    let text = decode(bytes);
    match format {
        SubtitleFormat::Srt => SrtParser.parse(&text).to_webvtt(),
        SubtitleFormat::Ass => AssParser.parse(&text).to_webvtt(),
        SubtitleFormat::Ssa => SsaParser.parse(&text).to_webvtt(),
        SubtitleFormat::Vtt => normalize(&text).into_owned(),
    }
}

/// Decodes subtitle bytes: by byte order mark, then as UTF-8, then by
/// guessing the legacy code page.
pub fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((encoding, bom)) = Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[bom..]).0;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    detector
        .guess(None, Utf8Detection::Deny)
        .decode_without_bom_handling(bytes)
        .0
}

/// Drops a byte order mark and settles on `\n` line endings.
fn normalize(input: &str) -> Cow<'_, str> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    if input.contains('\r') {
        Cow::Owned(input.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(input)
    }
}

// -------------------------------------------------------------------- SubRip

fn parse_srt(input: &str) -> Vec<Cue> {
    let timing = pattern!(
        r"^\s*((?:\d+:)?\d{1,2}:\d{1,2}(?:[,.]\d{1,9})?)\s*--?>\s*((?:\d+:)?\d{1,2}:\d{1,2}(?:[,.]\d{1,9})?)(?:\s|$)"
    );
    let number = |line: &str| line.trim().parse::<u32>().ok();
    let mut cues: Vec<Cue> = Vec::new();
    let mut text: Vec<&str> = Vec::new();

    // Blank lines occur inside cues, so only a timing line starts a new one.
    for line in input.lines() {
        let times = timing
            .captures(line)
            .and_then(|c| Some((timestamp(&c[1])?, timestamp(&c[2])?)));
        let Some((start, end)) = times else {
            text.push(line);
            continue;
        };
        // The counter sits right above the timing line.
        let index = text.last().and_then(|line| number(line));
        if index.is_some() {
            text.pop();
        }
        finish(&mut cues, &mut text);
        let number = index.unwrap_or(cues.len() as u32 + 1);
        cues.push(Cue {
            number,
            start,
            end,
            text: String::new(),
        });
    }
    finish(&mut cues, &mut text);
    cues.retain(|cue| !cue.text.is_empty());
    cues
}

/// Gives the collected lines to the open cue. Lines before the first cue are dropped.
fn finish(cues: &mut [Cue], text: &mut Vec<&str>) {
    if let Some(cue) = cues.last_mut() {
        cue.text = text.join("\n").trim().to_string();
    }
    text.clear();
}

// --------------------------------------------------------------- SubStation

const DEFAULT_EVENT_FIELDS: usize = 10;

fn parse_events(input: &str) -> Vec<Cue> {
    let mut in_events = false;
    // Column count and positions of Start, End and Text.
    let mut columns = (DEFAULT_EVENT_FIELDS, 1, 2, DEFAULT_EVENT_FIELDS - 1);
    let mut cues = Vec::new();

    for line in input.lines().map(str::trim_start) {
        if line.starts_with('[') {
            in_events = line.trim_end().eq_ignore_ascii_case("[events]");
            continue;
        }
        let Some((key, value)) = line.split_once(':').filter(|_| in_events) else {
            continue;
        };
        if key.eq_ignore_ascii_case("format") {
            let names: Vec<&str> = value.split(',').map(str::trim).collect();
            let find = |name: &str| names.iter().position(|n| n.eq_ignore_ascii_case(name));
            if let (Some(start), Some(end), Some(text)) = (find("start"), find("end"), find("text"))
            {
                columns = (names.len(), start, end, text);
            }
        } else if key.eq_ignore_ascii_case("dialogue") {
            let (count, start, end, text) = columns;
            // Text comes last and may itself contain commas.
            let fields: Vec<&str> = value.splitn(count, ',').collect();
            let time = |column: usize| fields.get(column).and_then(|f| timestamp(f.trim()));
            if let (Some(start), Some(end), Some(text)) = (time(start), time(end), fields.get(text))
            {
                let text = text.trim_end().replace("\\N", "\n").replace("\\n", "\n");
                cues.push(Cue {
                    number: cues.len() as u32 + 1,
                    start,
                    end,
                    text,
                });
            }
        }
    }
    cues
}

/// `[H:]MM:SS[.,]fraction`. The fraction is decimal, so `.5` is half a second.
fn timestamp(value: &str) -> Option<Duration> {
    let (clock, fraction) = value.split_once(['.', ',']).unwrap_or((value, ""));
    let mut seconds = 0u64;
    for part in clock.split(':') {
        seconds = seconds
            .checked_mul(60)?
            .checked_add(part.trim().parse().ok()?)?;
    }
    let nanos = match fraction.trim() {
        "" => 0,
        digits => format!("{digits:0<9}").get(..9)?.parse().ok()?,
    };
    Some(Duration::new(seconds, nanos))
}

// -------------------------------------------------------------------- WebVTT

impl SubtitleTrack {
    /// Renders WebVTT that a browser `<track>` accepts as is.
    ///
    /// Cues are ordered by start time as the format requires. Overlapping cues
    /// stay separate so that players can stack them.
    pub fn to_webvtt(&self) -> String {
        let mut cues: Vec<(Duration, Duration, String)> = self
            .cues
            .iter()
            .map(|cue| (cue.start, cue.end, self.cue_text(&cue.text)))
            .filter(|(start, end, text)| end > start && !text.is_empty())
            .collect();
        cues.sort_by_key(|(start, ..)| *start);

        let mut out = String::from("WEBVTT\n\n");
        // Layered ASS effects repeat a line; showing it twice would stack it.
        let mut shown = HashSet::new();
        for cue in &cues {
            if shown.insert(cue) {
                let (start, end, text) = cue;
                let _ = write!(
                    out,
                    "{} --> {}\n{text}\n\n",
                    Timestamp(*start),
                    Timestamp(*end)
                );
            }
        }
        out
    }

    fn cue_text(&self, text: &str) -> String {
        let html = match self.format {
            SubtitleFormat::Ass | SubtitleFormat::Ssa => return tidy(&ass_to_vtt(text)),
            SubtitleFormat::Srt | SubtitleFormat::Vtt => text,
        };
        // Some SubRip files borrow ASS overrides such as `{\an8}`.
        tidy(&srt_to_vtt(&pattern!(r"\{\\[^}]*\}").replace_all(html, "")))
    }
}

struct Timestamp(Duration);

impl std::fmt::Display for Timestamp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let seconds = self.0.as_secs();
        let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
        write!(
            f,
            "{hours:02}:{minutes:02}:{:02}.{:03}",
            seconds % 60,
            self.0.subsec_millis()
        )
    }
}

/// Keeps `<i>`, `<b>` and `<u>`, drops other tags and escapes the rest.
fn srt_to_vtt(text: &str) -> String {
    let tag = pattern!(r"(?i)</?([a-z][a-z0-9]*)(?:\s[^<>]*)?/?>");
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for found in tag.captures_iter(text) {
        let whole = found.get(0).expect("group 0 always matches");
        escape(&text[at..whole.start()], &mut out);
        at = whole.end();
        let name = found[1].to_ascii_lowercase();
        if matches!(name.as_str(), "i" | "b" | "u") {
            let slash = if whole.as_str().starts_with("</") {
                "/"
            } else {
                ""
            };
            let _ = write!(out, "<{slash}{name}>");
        } else if name == "br" {
            out.push('\n');
        }
    }
    escape(&text[at..], &mut out);
    out
}

/// Interprets override blocks. Italic, bold and underline become tags, vector
/// drawings vanish, and everything else (position, colour, karaoke) is dropped.
fn ass_to_vtt(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut wanted = [false; 3];
    let mut open: Vec<usize> = Vec::new();
    let mut drawing = false;
    let mut rest = text;

    while !rest.is_empty() {
        if let Some((block, after)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            for command in block.split('\\').skip(1).map(str::trim) {
                apply_override(command, &mut wanted, &mut drawing);
            }
            rest = after;
            continue;
        }
        // An unterminated `{` is literal, so always consume one character.
        let first = rest.chars().next().map_or(0, char::len_utf8);
        let end = rest[first..].find('{').map_or(rest.len(), |i| i + first);
        if !drawing {
            switch_tags(&wanted, &mut open, &mut out);
            escape(&rest[..end].replace("\\h", "\u{a0}"), &mut out);
        }
        rest = &rest[end..];
    }
    switch_tags(&[false; 3], &mut open, &mut out);
    out
}

const STYLE_TAGS: [char; 3] = ['i', 'b', 'u'];

fn apply_override(command: &str, wanted: &mut [bool; 3], drawing: &mut bool) {
    let name_end = command
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(command.len());
    let (name, value) = command.split_at(name_end);
    let value = value.trim();
    if name.starts_with('r') {
        // `\r` or `\rStyleName` resets to a style.
        *wanted = [false; 3];
        return;
    }
    // A missing value resets to the style. Bold also takes weights, e.g. `\b700`.
    let level: i32 = value.parse().unwrap_or(0);
    match name {
        "i" => wanted[0] = level != 0,
        "b" => wanted[1] = level == 1 || level >= 600,
        "u" => wanted[2] = level != 0,
        "p" => *drawing = level > 0,
        _ => {}
    }
}

/// Closes and opens tags so they always nest properly.
fn switch_tags(wanted: &[bool; 3], open: &mut Vec<usize>, out: &mut String) {
    while open.iter().any(|style| !wanted[*style]) {
        let style = open.pop().expect("checked by the loop condition");
        let _ = write!(out, "</{}>", STYLE_TAGS[style]);
    }
    for (style, tag) in STYLE_TAGS.iter().enumerate() {
        if wanted[style] && !open.contains(&style) {
            open.push(style);
            let _ = write!(out, "<{tag}>");
        }
    }
}

/// Escapes markup characters, leaving entities WebVTT already understands.
fn escape(text: &str, out: &mut String) {
    let known = ["&amp;", "&lt;", "&gt;", "&nbsp;", "&lrm;", "&rlm;"];
    for (at, c) in text.char_indices() {
        match c {
            '&' if !known.iter().any(|entity| text[at..].starts_with(entity)) => {
                out.push_str("&amp;")
            }
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

/// A blank line would end the cue, so blank lines are removed.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}
