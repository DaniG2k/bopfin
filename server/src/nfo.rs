//! Kodi/Jellyfin `.nfo` metadata.
//!
//! `sable-metadata` does the parsing: it bounds size and depth, and rejects documents that
//! declare entities. It is strict about syntax though, and real-world files are frequently
//! malformed, so they are tidied up first.

use std::fmt::Write;

use quick_xml::{
    Reader, XmlVersion,
    escape::{escape, resolve_predefined_entity},
    events::{BytesStart, Event},
};
use sable_encoding::subtitles::decode;
use sable_metadata::{
    NfoError, ProviderKind, model::NfoCommon, parse_episode_nfo_blocks, parse_movie_nfo, parse_series_nfo,
};

/// Files larger than this are ignored. Real ones rarely reach a tenth of it.
pub const MAX_BYTES: u64 = 1024 * 1024;
/// The first two are the limits of `sable-metadata`, which would refuse the result anyway.
const MAX_DEPTH: usize = 48;
const MAX_ELEMENTS: usize = 250_000;
const MAX_ATTRIBUTES: usize = 64;
const MAX_GENRES: usize = 100;
const MAX_GENRE_BYTES: usize = 4096;
/// Lists nothing here is taken from. `sable-metadata` compares each entry with all the ones
/// before it, which takes minutes for a file full of them.
const UNUSED: [&str; 11] =
    ["actor", "art", "country", "credits", "director", "fanart", "poster", "studio", "tag", "thumb", "writer"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nfo {
    pub title: Option<String>,
    pub sort_title: Option<String>,
    pub overview: Option<String>,
    pub tagline: Option<String>,
    pub year: Option<i64>,
    pub rating: Option<f64>,
    pub content_rating: Option<String>,
    pub genres: Vec<String>,
    pub runtime_min: Option<f64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub tmdb_id: Option<i64>,
}

/// Reads whatever can be understood. Files that are no NFO at all give an empty result.
pub fn parse(bytes: &[u8]) -> Nfo {
    let parsed = if bytes.len() as u64 > MAX_BYTES {
        Err(NfoError::TooLarge { limit: MAX_BYTES as usize })
    } else {
        try_parse(&decode(bytes))
    };
    parsed.unwrap_or_else(|err| {
        tracing::debug!("ignoring an NFO file: {err}");
        Nfo::default()
    })
}

fn try_parse(text: &str) -> Result<Nfo, NfoError> {
    let (xml, root) = tidy(text)?;
    Ok(match root.as_deref() {
        Some("tvshow") => Nfo::from_common(&parse_series_nfo(xml)?.common),
        Some("episodedetails") => {
            // Multi-episode files hold several root elements. A file is listed as its first
            // episode, so that is the one to describe.
            let blocks = parse_episode_nfo_blocks(xml)?;
            let Some(episode) = blocks.first() else { return Ok(Nfo::default()) };
            Nfo {
                season: episode.season_number.map(i64::from),
                episode: episode.episode_number.map(i64::from),
                ..Nfo::from_common(episode)
            }
        }
        // Also takes files that contain nothing but a link to a movie database.
        _ => Nfo::from_common(&parse_movie_nfo(xml)?.common),
    })
}

impl Nfo {
    fn from_common(nfo: &NfoCommon) -> Self {
        let mut genres: Vec<String> = Vec::new();
        for genre in nfo.genres.iter().flat_map(|g| g.split(['/', '|', ','])).map(str::trim) {
            if genres.len() == MAX_GENRES {
                break;
            }
            if !genre.is_empty() && !genres.iter().any(|known| known.eq_ignore_ascii_case(genre)) {
                genres.push(genre.to_owned());
            }
        }
        Self {
            title: nfo.title.clone(),
            sort_title: nfo.sort_title.clone(),
            overview: nfo.overview.clone().or_else(|| nfo.outline.clone()),
            tagline: nfo.tagline.clone(),
            year: nfo.production_year.map(i64::from).filter(|y| (1870..=2200).contains(y)),
            // Through text, because 8.4_f32 as f64 is 8.399999618530273.
            rating: nfo.community_rating.filter(|r| *r > 0.0).and_then(|r| r.to_string().parse().ok()),
            content_rating: nfo.official_rating.clone(),
            genres,
            runtime_min: nfo.runtime_seconds.filter(|s| *s > 0).map(|s| s as f64 / 60.0),
            season: None,
            episode: None,
            tmdb_id: nfo.provider_ids.get(ProviderKind::Tmdb).and_then(|id| id.parse().ok()),
        }
    }
}

/// Rewrites sloppy markup as well-formed XML: closes what was left open, drops stray end
/// tags, broken attributes and [`UNUSED`] elements, and escapes lone ampersands. Also returns
/// the name of the first element. A document type is passed on as it is, for the parser to
/// judge.
///
/// Takes time in proportion to the length of the text, because the number of open elements
/// and of attributes, each of which is compared with the ones before it, is limited.
fn tidy(text: &str) -> Result<(String, Option<String>), NfoError> {
    let mut reader = Reader::from_str(text);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;
    config.expand_empty_elements = true;

    let mut xml = String::with_capacity(text.len() + 64);
    let mut open: Vec<String> = Vec::new();
    let mut root = None;
    let mut elements = 0;
    let mut genre_bytes = 0;
    // Position in `open` of an unused element. Neither it nor anything in it is written.
    let mut unused: Option<usize> = None;
    // Links are often put before or after the document.
    let mut outside = String::new();
    loop {
        let content = match reader.read_event() {
            Ok(Event::Start(e)) => {
                elements += 1;
                if elements > MAX_ELEMENTS {
                    return Err(NfoError::TooManyNodes { limit: MAX_ELEMENTS });
                }
                if open.len() == MAX_DEPTH {
                    return Err(NfoError::TooDeep { limit: MAX_DEPTH });
                }
                let name = e.name().as_ref().to_ascii_lowercase();
                if unused.is_none() && UNUSED.contains(&name.as_str()) {
                    unused = Some(open.len());
                }
                if unused.is_none() {
                    start_tag(&mut xml, &name, &e)?;
                }
                root.get_or_insert_with(|| name.clone());
                open.push(name);
                continue;
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().to_ascii_lowercase();
                if let Some(depth) = open.iter().rposition(|n| *n == name) {
                    if let Some(position) = unused {
                        open.truncate(position.max(depth));
                        unused = unused.filter(|position| depth > *position);
                    }
                    close(&mut xml, &mut open, depth);
                }
                continue;
            }
            Ok(Event::Text(e)) => e.xml_content(XmlVersion::Implicit1_0).into_owned(),
            Ok(Event::CData(e)) => e.xml_content(XmlVersion::Implicit1_0).into_owned(),
            Ok(Event::GeneralRef(e)) => match e.resolve_char_ref() {
                Ok(Some(c)) => c.to_string(),
                _ if &*e == "nbsp" => " ".to_owned(),
                _ => resolve_predefined_entity(&e).unwrap_or_default().to_owned(),
            },
            Ok(Event::DocType(e)) => {
                let _ = write!(xml, "<!DOCTYPE {}>", &*e);
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        match open.last().map(String::as_str) {
            None => outside.push_str(&content),
            _ if unused.is_some() => {}
            Some("genre") if genre_bytes >= MAX_GENRE_BYTES => {}
            Some("genre") => {
                genre_bytes += content.len();
                let start: String = content.chars().take(MAX_GENRE_BYTES).collect();
                xml.push_str(&escape(start));
            }
            // "94 min"
            Some("runtime") => xml.extend(content.trim_start().chars().take_while(char::is_ascii_digit)),
            Some(_) => xml.push_str(&escape(content)),
        }
    }
    open.truncate(unused.unwrap_or(open.len()));
    close(&mut xml, &mut open, 0);
    xml.push('\n');
    xml.push_str(&outside);
    Ok((xml, root))
}

fn start_tag(xml: &mut String, name: &str, element: &BytesStart) -> Result<(), NfoError> {
    let _ = write!(xml, "<{name}");
    let mut seen = Vec::new();
    for (index, attribute) in element.attributes().with_checks(false).flatten().enumerate() {
        if index == MAX_ATTRIBUTES {
            return Err(NfoError::Xml(format!("more than {MAX_ATTRIBUTES} attributes in one element")));
        }
        let key = attribute.key.as_ref().to_ascii_lowercase();
        if !seen.contains(&key) {
            let value = attribute.normalized_value(XmlVersion::Implicit1_0).unwrap_or_default();
            let _ = write!(xml, " {key}=\"{}\"", escape(value));
            seen.push(key);
        }
    }
    xml.push('>');
    Ok(())
}

/// Closes open elements until only `depth` of them are left.
fn close(xml: &mut String, open: &mut Vec<String>, depth: usize) {
    for name in open.drain(depth..).rev() {
        let _ = write!(xml, "</{name}>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_nfo() {
        let nfo = parse(
            br#"<?xml version="1.0" encoding="UTF-8"?>
            <movie>
              <title>Tom &amp; Jerry&#39;s &#189;</title>
              <plot><![CDATA[A <b>cat</b>.]]></plot><outline>short</outline>
              <ratings><rating name="imdb" max="10"><value>7.8</value><votes>9</votes></rating></ratings>
              <genre>Action / Sci-Fi</genre><genre>action</genre>
              <premiered>1992-05-01</premiered><mpaa>PG</mpaa><runtime>94 min</runtime>
              <uniqueid type="imdb">tt1</uniqueid><uniqueid type="tmdb" default="true">603</uniqueid>
              <actor><name>X</name><title>wrong</title></actor>
            </movie>"#,
        );
        assert_eq!(nfo.title.as_deref(), Some("Tom & Jerry's ½"));
        assert_eq!(nfo.overview.as_deref(), Some("A <b>cat</b>."));
        assert_eq!((nfo.year, nfo.rating, nfo.runtime_min), (Some(1992), Some(7.8), Some(94.0)));
        assert_eq!(nfo.genres, ["Action", "Sci-Fi"]);
        assert_eq!(nfo.tmdb_id, Some(603));
    }

    #[test]
    fn tolerates_garbage_and_multi_episode_files() {
        let nfo = parse(
            b"<episodedetails><title>One</title><season>0</season><episode>1</episode></episodedetails>\n\
              <episodedetails><title>Two</title><episode>2</episode></episodedetails>\n\
              https://www.themoviedb.org/tv/1",
        );
        assert_eq!((nfo.title.as_deref(), nfo.season, nfo.episode), (Some("One"), Some(0), Some(1)));
        assert_eq!(parse(b"<movie><title>Cut off</title><plot>never").title.as_deref(), Some("Cut off"));
        assert_eq!(parse(b"<html><title>No</title></html>"), Nfo::default());
        assert_eq!(parse(b""), Nfo::default());
        // Latin-1 encoded file.
        assert_eq!(parse(b"<movie><title>Am\xe9lie</title></movie>").title.as_deref(), Some("Am\u{e9}lie"));
        let sloppy = parse(
            b"<Movie a=b a=\"1\" a=\"2\"><Title>Rock & Roll&nbsp;High</Title></i><set><name>S</set><rating>7,5</rating></movie>",
        );
        assert_eq!((sloppy.title.as_deref(), sloppy.rating), (Some("Rock & Roll High"), Some(7.5)));
    }

    #[test]
    fn reads_ids_from_links() {
        let only = |id| Nfo { tmdb_id: Some(id), ..Nfo::default() };
        assert_eq!(parse(b"https://www.themoviedb.org/movie/603"), only(603));
        let nfo = parse(b"<movie><title>Heat</title></movie>\nhttps://www.themoviedb.org/movie/949?a=1&b=2\n");
        assert_eq!(nfo, Nfo { title: Some("Heat".into()), ..only(949) });
    }

    #[test]
    fn entity_declarations_are_rejected() {
        for declaration in [r#"<!ENTITY x SYSTEM "file:///etc/passwd">"#, r#"<!ENTITY x "&y;&y;">"#] {
            let nfo = format!("<!DOCTYPE movie [{declaration}]><movie><title>&x;</title><plot>p</plot></movie>");
            assert_eq!(parse(nfo.as_bytes()), Nfo::default(), "{nfo}");
        }
        let harmless = "<!DOCTYPE movie><movie><title>Fine</title></movie>";
        assert_eq!(parse(harmless.as_bytes()).title.as_deref(), Some("Fine"));
    }
}
