//! Extension to MIME type registry.

use crate::extension;

/// Extension (without dot) and its MIME type. When several extensions share a
/// type, the first one listed is the canonical answer for [`to_extension`].
#[rustfmt::skip]
const TYPES: &[(&str, &str)] = &[
    // Video
    ("3gp", "video/3gpp"),
    ("3g2", "video/3gpp2"),
    ("asf", "video/x-ms-asf"),
    ("avi", "video/x-msvideo"),
    ("divx", "video/x-msvideo"),
    ("flv", "video/x-flv"),
    ("m4s", "video/iso.segment"),
    ("m4v", "video/x-m4v"),
    ("mkv", "video/x-matroska"),
    ("mk3d", "video/x-matroska"),
    ("mov", "video/quicktime"),
    ("qt", "video/quicktime"),
    ("mp4", "video/mp4"),
    ("f4v", "video/mp4"),
    ("mpg", "video/mpeg"),
    ("mpeg", "video/mpeg"),
    ("m2v", "video/mpeg"),
    ("vob", "video/mpeg"),
    ("mxf", "application/mxf"),
    ("ogv", "video/ogg"),
    ("ogm", "video/ogg"),
    ("rm", "application/vnd.rn-realmedia"),
    ("rmvb", "application/vnd.rn-realmedia-vbr"),
    ("ts", "video/mp2t"),
    ("m2ts", "video/mp2t"),
    ("mpegts", "video/mp2t"),
    ("mts", "video/mp2t"),
    ("webm", "video/webm"),
    ("wmv", "video/x-ms-wmv"),
    // Audio
    ("aac", "audio/aac"),
    ("ac3", "audio/ac3"),
    ("aif", "audio/aiff"),
    ("aiff", "audio/aiff"),
    ("amr", "audio/amr"),
    ("ape", "audio/x-ape"),
    ("dff", "audio/x-dff"),
    ("dsf", "audio/dsf"),
    ("dsp", "audio/dsp"),
    ("dts", "audio/vnd.dts"),
    ("eac3", "audio/eac3"),
    ("flac", "audio/flac"),
    ("m4a", "audio/mp4"),
    ("m4b", "audio/mp4"),
    ("mid", "audio/midi"),
    ("midi", "audio/midi"),
    ("mka", "audio/x-matroska"),
    ("mp3", "audio/mpeg"),
    ("mp2", "audio/mpeg"),
    ("mpc", "audio/x-musepack"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("spx", "audio/ogg"),
    ("tta", "audio/x-tta"),
    ("vorbis", "audio/vorbis"),
    ("wav", "audio/wav"),
    ("webma", "audio/webm"),
    ("wma", "audio/x-ms-wma"),
    ("wv", "audio/x-wavpack"),
    ("xsp", "audio/xsp"),
    // Images
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("gif", "image/gif"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("ico", "image/vnd.microsoft.icon"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("tbn", "image/jpeg"),
    ("jxl", "image/jxl"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("svgz", "image/svg+xml"),
    ("tiff", "image/tiff"),
    ("tif", "image/tiff"),
    ("webp", "image/webp"),
    // Subtitles
    ("srt", "application/x-subrip"),
    ("ssa", "text/x-ssa"),
    ("ass", "text/x-ssa"),
    ("sup", "application/x-pgs"),
    ("ttml", "application/ttml+xml"),
    ("vtt", "text/vtt"),
    // Playlists
    ("m3u8", "application/vnd.apple.mpegurl"),
    ("mpd", "application/dash+xml"),
    // Text, fonts and web assets
    ("txt", "text/plain"),
    ("edl", "text/plain"),
    ("log", "text/plain"),
    ("css", "text/css"),
    ("csv", "text/csv"),
    ("html", "text/html; charset=UTF-8"),
    ("htm", "text/html; charset=UTF-8"),
    ("js", "text/javascript"),
    ("json", "application/json"),
    ("rtf", "text/rtf"),
    ("wasm", "application/wasm"),
    ("xml", "application/xml"),
    ("nfo", "application/xml"),
    ("eot", "application/vnd.ms-fontobject"),
    ("otf", "font/otf"),
    ("ttf", "font/ttf"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    // Books and archives
    ("azw", "application/vnd.amazon.ebook"),
    ("azw3", "application/vnd.amazon.ebook"),
    ("epub", "application/epub+zip"),
    ("mobi", "application/x-mobipocket-ebook"),
    ("opf", "application/oebps-package+xml"),
    ("pdf", "application/pdf"),
    ("cb7", "application/x-cb7"),
    ("cba", "application/x-cba"),
    ("cbr", "application/vnd.comicbook-rar"),
    ("cbt", "application/x-cbt"),
    ("cbz", "application/vnd.comicbook+zip"),
    ("7z", "application/x-7z-compressed"),
    ("rar", "application/vnd.rar"),
    ("zip", "application/zip"),
    ("bin", "application/octet-stream"),
    ("dll", "application/octet-stream"),
];

/// Non-canonical MIME types seen in the wild, resolved by [`to_extension`].
const ALIASES: &[(&str, &str)] = &[
    ("application/javascript", "js"),
    ("application/x-cbr", "cbr"),
    ("application/x-cbz", "cbz"),
    ("application/x-javascript", "js"),
    ("application/x-mpegurl", "m3u8"),
    ("audio/m4b", "m4b"),
    ("audio/mp3", "mp3"),
    ("audio/opus", "opus"),
    ("audio/x-aac", "aac"),
    ("audio/x-flac", "flac"),
    ("audio/x-m4a", "m4a"),
    ("audio/x-wav", "wav"),
    ("image/jpg", "jpg"),
    ("image/x-icon", "ico"),
    ("image/x-png", "png"),
    ("text/xml", "xml"),
    ("video/avi", "avi"),
    ("video/vnd.mpeg.dash.mpd", "mpd"),
];

/// MIME type for a path, file name, `.ext` or bare `ext`.
pub fn mime_type(path: &str) -> Option<&'static str> {
    let ext = extension(path)?;
    TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(ext))
        .map(|(_, mime)| *mime)
}

/// Like [`mime_type`], falling back to `application/octet-stream`.
pub fn mime_type_or_default(path: &str) -> &'static str {
    mime_type(path).unwrap_or("application/octet-stream")
}

/// Canonical extension, with leading dot. Parameters such as `charset` are ignored.
pub fn to_extension(mime: &str) -> Option<String> {
    let wanted = essence(mime);
    if wanted.is_empty() {
        return None;
    }
    let canonical = TYPES
        .iter()
        .find(|(_, known)| essence(known).eq_ignore_ascii_case(wanted));
    let alias = || {
        ALIASES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(wanted))
    };
    canonical
        .map(|(ext, _)| *ext)
        .or_else(|| alias().map(|(_, ext)| *ext))
        .map(|ext| format!(".{ext}"))
}

/// Number of registered extensions.
pub fn registered_extensions() -> usize {
    TYPES.len()
}

fn essence(mime: &str) -> &str {
    mime.split(';').next().unwrap_or_default().trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_entry_is_shadowed_by_an_earlier_one() {
        for (index, (ext, _)) in TYPES.iter().enumerate() {
            assert!(
                !TYPES[..index].iter().any(|(other, _)| other == ext),
                "duplicate extension {ext}"
            );
        }
        for (alias, ext) in ALIASES {
            assert!(
                !TYPES.iter().any(|(_, mime)| essence(mime) == *alias),
                "redundant alias {alias}"
            );
            assert!(
                TYPES.iter().any(|(known, _)| known == ext),
                "alias to unknown extension {ext}"
            );
        }
    }
}
