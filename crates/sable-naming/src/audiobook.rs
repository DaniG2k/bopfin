//! Group audiobook parts and alternate encodings within their own folder.
use crate::{clean_datetime, extension, leaf, music, parent, stem};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AudioBookFile<'a> {
    pub part: Option<u32>,
    pub chapter: Option<u32>,
    pub path: &'a str,
    pub container: &'a str,
}

pub fn resolve(path: &str) -> Option<AudioBookFile<'_>> {
    let name = stem(path);
    if name.is_empty() || !music::is_audio(path) {
        return None;
    }
    let mut file = AudioBookFile {
        path,
        container: extension(path),
        part: None,
        chapter: None,
    };
    for c in pattern!(r"(?i)\b(part|chapter)[ ._-]*([0-9]+)\b").captures_iter(name) {
        let n = c[2].parse().ok();
        if c[1].eq_ignore_ascii_case("part") {
            file.part = n;
        } else {
            file.chapter = n;
        }
    }
    Some(file)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioBook<'a> {
    pub name: &'a str,
    pub year: Option<u16>,
    pub files: Vec<AudioBookFile<'a>>,
    pub extras: Vec<AudioBookFile<'a>>,
    pub alternate_versions: Vec<AudioBookFile<'a>>,
}

pub fn resolve_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<AudioBook<'a>> {
    let mut groups = Vec::new();
    let mut positions = HashMap::new();
    for file in paths.into_iter().filter_map(resolve) {
        let dir = parent(file.path);
        let index = if dir.is_empty() {
            groups.len()
        } else {
            *positions.entry(dir).or_insert(groups.len())
        };
        if index == groups.len() {
            let raw = if dir.is_empty() {
                stem(file.path)
            } else {
                leaf(dir)
            };
            let (name, year) = clean_datetime(if raw.trim().is_empty() {
                raw
            } else {
                raw.trim()
            });
            groups.push(AudioBook {
                name,
                year,
                files: vec![],
                extras: vec![],
                alternate_versions: vec![],
            });
        }
        let group = &mut groups[index];
        if !dir.is_empty()
            && pattern!(r"(?i)(?:^|[ ._-])(extra|trailer)$").is_match(stem(file.path))
        {
            group.extras.push(file);
        } else {
            group.files.push(file);
        }
    }
    for book in &mut groups {
        let mut slots = BTreeMap::new();
        // Prefer a plain folder-named recording, then an unmodified generic filename.
        book.files.sort_by_key(|file| {
            let s = stem(file.path).trim();
            (
                !s.eq_ignore_ascii_case(book.name),
                !s.eq_ignore_ascii_case("audiobook"),
                s.contains('['),
            )
        });
        for file in book.files.drain(..) {
            let base = stem(file.path).split('[').next().unwrap_or_default().trim();
            let label = if base.eq_ignore_ascii_case("audiobook")
                || file.chapter.is_some()
                || file.part.is_some()
            {
                book.name
            } else {
                base
            };
            let key = (file.part, file.chapter, label.to_lowercase());
            match slots.entry(key) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(file);
                }
                std::collections::btree_map::Entry::Occupied(_) => {
                    book.alternate_versions.push(file)
                }
            }
        }
        book.files.extend(slots.into_values());
    }
    groups
}
