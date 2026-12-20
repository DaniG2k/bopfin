use crate::{SEPARATORS, leaf, music, stem, video};

/// Extract the year, keeping punctuation and the original basename if no year was found.
/// An explicit year in parentheses takes precedence over numbers in the title or edition.
pub fn clean_datetime(path: &str) -> (&str, Option<u16>) {
    let file = leaf(path);
    let bracket = pattern!(r"[\[(]\s*((?:18|19|20)[0-9]{2})\s*[\])]");
    let plain = pattern!(r"[ ._-]((?:18|19|20)[0-9]{2})\b");
    let date_tail = pattern!(r"^[-._ ][0-9]{1,2}[-._ ][0-9]{1,2}\b");
    for cap in bracket.captures_iter(file).chain(plain.captures_iter(file)) {
        let year = cap.get(1).unwrap();
        let title = file[..cap.get(0).unwrap().start()].trim_end_matches(SEPARATORS);
        if !title.is_empty() && !date_tail.is_match(&file[year.end()..]) {
            return (title, year.as_str().parse().ok());
        }
    }
    (file, None)
}

pub(crate) fn drop_group(name: &str) -> &str {
    if let Some((_, rest)) = name.strip_prefix('[').and_then(|s| s.split_once(']'))
        && !rest.is_empty()
        && !rest.starts_with(['.', '['])
    {
        return rest.trim_start();
    }
    name
}

/// Remove release metadata without changing punctuation inside the title.
/// Returns None if nothing other than the extension would change.
pub fn try_clean_string(path: &str) -> Option<&str> {
    let file = media_stem(path);
    let name = drop_group(file);
    let metadata = pattern!(
        r"(?ix)
        (?:[\x20._\-]+|\s*[\[(])
        (?:
          (?:360|480|540|576|720|1080|1440|2160|4320)[pi]|[248]k|[0-9]{3,4}x[0-9]{3,4}
          |ultra[\x20.-]?hd|uhd|hdr(?:10)?|hdc|multi|remastered|remux|unrated
          |blu[\x20.-]?ray|b[dr]rip|dvd(?:rip)?|web[\x20.-]?(?:dl|rip)|hdtv|pdtv
          |[hx][.\x20]?26[45]|hevc|av1|xvid|divx|aac|ac3|dts|flac
          |3d|[fh]?(?:sbs|tab)|mvc|sbs3d|e[0-9]+
          |yify|yts|rarbg
        )(?:$|[^a-z0-9])"
    );
    let tags = pattern!(r"(?:\s*\[[^\]]*\])+\s*$");
    let mut title = metadata.find(name).map_or(name, |m| &name[..m.start()]);
    if let Some(m) = tags.find(title) {
        title = &title[..m.start()];
    }
    if name != file {
        title = title.trim_end();
        if let Some(m) = pattern!(r"\s+-\s+[0-9]{1,4}$").find(title) {
            title = &title[..m.start()];
        }
    }
    title = title.trim_end_matches(SEPARATORS);
    (!title.is_empty() && title != file).then_some(title)
}

fn media_stem(path: &str) -> &str {
    if video::is_video(path) || music::is_audio(path) {
        stem(path)
    } else {
        leaf(path)
    }
}

/// Display form, with media extensions, release tags and separator noise removed.
pub fn clean_string(path: &str) -> String {
    normalize(try_clean_string(path).unwrap_or_else(|| media_stem(path)))
}

// Keep dotted initialisms intact, including a final period when present.
pub(crate) fn normalize(name: &str) -> String {
    let mut out = String::new();
    for word in name.split([' ', '_']).filter(|w| !w.is_empty()) {
        let mut previous_initial = false;
        for token in word.split('.') {
            let initial = token.len() == 1 && token.as_bytes()[0].is_ascii_uppercase();
            if !token.is_empty() {
                if !out.is_empty() {
                    out.push(if previous_initial && initial {
                        '.'
                    } else {
                        ' '
                    });
                }
                out.push_str(token);
            } else if previous_initial && out.contains('.') {
                out.push('.');
            }
            previous_initial = initial;
        }
    }
    out
}
