//! A small, hardened XML reader that builds a light element tree.
//!
//! Safety properties (the reason this exists instead of a full XML stack):
//! * no DTD processing: any `<!ENTITY` declaration is rejected, so external entities
//!   (XXE) and entity expansion bombs ("billion laughs") cannot occur;
//! * only the five predefined entities and numeric character references are expanded;
//! * input size, nesting depth and element count are all bounded;
//! * the file system and the network are never touched.
//!
//! Real-world NFO files are sloppy: several root elements in one file (multi-episode),
//! URLs before or after the XML, mixed-case tag names. The tree keeps all roots and any
//! stray text so callers can deal with that.

use crate::error::NfoError;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

pub(crate) const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;
const MAX_DEPTH: usize = 48;
const MAX_NODES: usize = 250_000;

#[derive(Debug, Default, Clone)]
pub(crate) struct Node {
    /// Local element name, lower-cased.
    pub name: String,
    /// Attributes with lower-cased keys.
    pub attrs: Vec<(String, String)>,
    /// All character data directly inside this element.
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }

    /// Trimmed text; `None` when blank.
    pub fn text(&self) -> Option<&str> {
        let t = self.text.trim();
        (!t.is_empty()).then_some(t)
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name).and_then(Node::text)
    }

    /// First non-blank text among several alternative element names.
    pub fn first_text(&self, names: &[&str]) -> Option<&str> {
        names.iter().find_map(|n| self.child_text(n))
    }

    /// Trimmed text of every direct child with this name, blanks skipped.
    pub fn texts<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.children_named(name).filter_map(Node::text)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Document {
    pub roots: Vec<Node>,
    /// Non-whitespace text found outside any element (e.g. a trailing URL line).
    pub stray_text: String,
}

/// Decode raw bytes: strips a BOM, understands UTF-16 BOMs, otherwise UTF-8 with an
/// ISO-8859-1 fallback so hand-edited legacy files still read.
pub(crate) fn decode(bytes: &[u8]) -> Result<String, NfoError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(NfoError::TooLarge {
            limit: MAX_INPUT_BYTES,
        });
    }
    let utf16 = |data: &[u8], le: bool| {
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if le {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    Ok(match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
        },
    })
}

/// Split a document into `(leading text, xml, trailing text)`. Kodi tolerates URLs
/// before/after the XML block (Radarr/Sonarr write them); everything between the first
/// `<` and the end of the last closing tag is the XML.
fn split_xml(text: &str) -> (&str, &str, &str) {
    let Some(start) = text.find('<') else {
        return (text, "", "");
    };
    let end = text
        .rfind("</")
        .and_then(|close| text[close..].find('>').map(|gt| close + gt + 1))
        .unwrap_or(text.len());
    // `<movie/>` style documents have no closing tag; fall back to the whole tail.
    let end = if end < start { text.len() } else { end };
    (&text[..start], &text[start..end], &text[end..])
}

pub(crate) fn parse(text: &str) -> Result<Document, NfoError> {
    let (head, xml, tail) = split_xml(text);
    let mut doc = Document::default();
    for part in [head, tail] {
        if !part.trim().is_empty() {
            doc.stray_text.push_str(part);
            doc.stray_text.push('\n');
        }
    }
    if xml.is_empty() {
        return Ok(doc);
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;

    let mut stack: Vec<Node> = Vec::new();
    let mut nodes = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| NfoError::Xml(e.to_string()))?;
        match event {
            Event::Start(e) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(NfoError::TooDeep { limit: MAX_DEPTH });
                }
                nodes += 1;
                if nodes > MAX_NODES {
                    return Err(NfoError::TooManyNodes { limit: MAX_NODES });
                }
                let mut node = Node {
                    name: e.local_name().as_ref().to_ascii_lowercase(),
                    ..Node::default()
                };
                for attr in e.attributes() {
                    let attr = attr.map_err(|err| NfoError::Xml(err.to_string()))?;
                    let key = attr.key.local_name().as_ref().to_ascii_lowercase();
                    let value = attr
                        .normalized_value(XmlVersion::Implicit1_0)
                        .map_or_else(|_| String::new(), |v| v.into_owned());
                    node.attrs.push((key, value));
                }
                stack.push(node);
            }
            Event::End(_) => {
                if let Some(done) = stack.pop() {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(done),
                        None => doc.roots.push(done),
                    }
                }
            }
            Event::Text(t) => push_text(
                &mut stack,
                &mut doc,
                &t.xml_content(XmlVersion::Implicit1_0),
            ),
            Event::CData(c) => push_text(
                &mut stack,
                &mut doc,
                &c.xml_content(XmlVersion::Implicit1_0),
            ),
            Event::GeneralRef(r) => {
                let resolved = if let Some(ch) = r
                    .resolve_char_ref()
                    .map_err(|e| NfoError::Xml(e.to_string()))?
                {
                    ch.to_string()
                } else if let Some(s) = quick_xml::escape::resolve_predefined_entity(&r) {
                    s.to_owned()
                } else {
                    return Err(NfoError::UnknownEntity(r.to_string()));
                };
                push_text(&mut stack, &mut doc, &resolved);
            }
            Event::DocType(d) => {
                if d.xml_content(XmlVersion::Implicit1_0)
                    .to_ascii_uppercase()
                    .contains("<!ENTITY")
                {
                    return Err(NfoError::EntityDeclaration);
                }
            }
            Event::Eof => break,
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::Empty(_) => {}
        }
    }
    if !stack.is_empty() {
        return Err(NfoError::Xml("unexpected end of document".into()));
    }
    Ok(doc)
}

fn push_text(stack: &mut [Node], doc: &mut Document, text: &str) {
    match stack.last_mut() {
        Some(node) => node.text.push_str(text),
        None if !text.trim().is_empty() => {
            doc.stray_text.push_str(text);
            doc.stray_text.push('\n');
        }
        None => {}
    }
}
