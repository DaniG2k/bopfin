use sable_encoding::mime_types::{
    mime_type, mime_type_or_default, registered_extensions, to_extension,
};

#[test]
fn extensions_map_to_mime_types() {
    for (extension, expected) in [
        (".3g2", "video/3gpp2"),
        (".3gp", "video/3gpp"),
        (".7z", "application/x-7z-compressed"),
        (".aac", "audio/aac"),
        (".ac3", "audio/ac3"),
        (".ape", "audio/x-ape"),
        (".asf", "video/x-ms-asf"),
        (".ass", "text/x-ssa"),
        (".avi", "video/x-msvideo"),
        (".avif", "image/avif"),
        (".azw", "application/vnd.amazon.ebook"),
        (".azw3", "application/vnd.amazon.ebook"),
        (".bmp", "image/bmp"),
        (".cb7", "application/x-cb7"),
        (".cba", "application/x-cba"),
        (".cbr", "application/vnd.comicbook-rar"),
        (".cbt", "application/x-cbt"),
        (".cbz", "application/vnd.comicbook+zip"),
        (".css", "text/css"),
        (".csv", "text/csv"),
        (".dll", "application/octet-stream"),
        (".dsf", "audio/dsf"),
        (".dsp", "audio/dsp"),
        (".edl", "text/plain"),
        (".eot", "application/vnd.ms-fontobject"),
        (".epub", "application/epub+zip"),
        (".flac", "audio/flac"),
        (".flv", "video/x-flv"),
        (".gif", "image/gif"),
        (".htm", "text/html; charset=UTF-8"),
        (".html", "text/html; charset=UTF-8"),
        (".ico", "image/vnd.microsoft.icon"),
        (".jpeg", "image/jpeg"),
        (".jpg", "image/jpeg"),
        (".json", "application/json"),
        (".log", "text/plain"),
        (".m2ts", "video/mp2t"),
        (".m3u8", "application/vnd.apple.mpegurl"),
        (".m4a", "audio/mp4"),
        (".m4b", "audio/mp4"),
        (".m4s", "video/iso.segment"),
        (".m4v", "video/x-m4v"),
        (".mid", "audio/midi"),
        (".midi", "audio/midi"),
        (".mka", "audio/x-matroska"),
        (".mkv", "video/x-matroska"),
        (".mobi", "application/x-mobipocket-ebook"),
        (".mov", "video/quicktime"),
        (".mp3", "audio/mpeg"),
        (".mp4", "video/mp4"),
        (".mpd", "application/dash+xml"),
        (".mpegts", "video/mp2t"),
        (".mpg", "video/mpeg"),
        (".oga", "audio/ogg"),
        (".ogg", "audio/ogg"),
        (".ogm", "video/ogg"),
        (".ogv", "video/ogg"),
        (".opf", "application/oebps-package+xml"),
        (".opus", "audio/ogg"),
        (".pdf", "application/pdf"),
        (".png", "image/png"),
        (".rar", "application/vnd.rar"),
        (".srt", "application/x-subrip"),
        (".ssa", "text/x-ssa"),
        (".svg", "image/svg+xml"),
        (".svgz", "image/svg+xml"),
        (".tbn", "image/jpeg"),
        (".tif", "image/tiff"),
        (".tiff", "image/tiff"),
        (".ts", "video/mp2t"),
        (".ttf", "font/ttf"),
        (".ttml", "application/ttml+xml"),
        (".txt", "text/plain"),
        (".vorbis", "audio/vorbis"),
        (".vtt", "text/vtt"),
        (".wasm", "application/wasm"),
        (".wav", "audio/wav"),
        (".webm", "video/webm"),
        (".webma", "audio/webm"),
        (".webp", "image/webp"),
        (".wma", "audio/x-ms-wma"),
        (".wmv", "video/x-ms-wmv"),
        (".woff", "font/woff"),
        (".woff2", "font/woff2"),
        (".wv", "audio/x-wavpack"),
        (".xml", "application/xml"),
        (".xsp", "audio/xsp"),
        (".zip", "application/zip"),
    ] {
        assert_eq!(mime_type(extension), Some(expected), "{extension}");
    }
}

#[test]
fn mime_types_map_to_canonical_extensions() {
    for (mime, expected) in [
        ("application/epub+zip", ".epub"),
        ("application/json", ".json"),
        ("application/oebps-package+xml", ".opf"),
        ("application/pdf", ".pdf"),
        ("application/ttml+xml", ".ttml"),
        ("application/vnd.amazon.ebook", ".azw"),
        ("application/vnd.apple.mpegurl", ".m3u8"),
        ("application/vnd.comicbook+zip", ".cbz"),
        ("application/vnd.comicbook-rar", ".cbr"),
        ("application/vnd.ms-fontobject", ".eot"),
        ("application/vnd.rar", ".rar"),
        ("application/wasm", ".wasm"),
        ("application/x-7z-compressed", ".7z"),
        ("application/x-cb7", ".cb7"),
        ("application/x-cba", ".cba"),
        ("application/x-cbr", ".cbr"),
        ("application/x-cbt", ".cbt"),
        ("application/x-cbz", ".cbz"),
        ("application/x-javascript", ".js"),
        ("application/x-mobipocket-ebook", ".mobi"),
        ("application/x-mpegURL", ".m3u8"),
        ("application/x-subrip", ".srt"),
        ("application/xml", ".xml"),
        ("application/zip", ".zip"),
        ("audio/aac", ".aac"),
        ("audio/ac3", ".ac3"),
        ("audio/dsf", ".dsf"),
        ("audio/dsp", ".dsp"),
        ("audio/flac", ".flac"),
        ("audio/m4b", ".m4b"),
        ("audio/mp4", ".m4a"),
        ("audio/mpeg", ".mp3"),
        ("audio/ogg", ".ogg"),
        ("audio/vorbis", ".vorbis"),
        ("audio/wav", ".wav"),
        ("audio/x-aac", ".aac"),
        ("audio/x-ape", ".ape"),
        ("audio/x-ms-wma", ".wma"),
        ("audio/x-wavpack", ".wv"),
        ("audio/xsp", ".xsp"),
        ("font/ttf", ".ttf"),
        ("font/woff", ".woff"),
        ("font/woff2", ".woff2"),
        ("image/bmp", ".bmp"),
        ("image/gif", ".gif"),
        ("image/jpeg", ".jpg"),
        ("image/png", ".png"),
        ("image/svg+xml", ".svg"),
        ("image/tiff", ".tiff"),
        ("image/vnd.microsoft.icon", ".ico"),
        ("image/webp", ".webp"),
        ("image/x-icon", ".ico"),
        ("image/x-png", ".png"),
        ("text/css", ".css"),
        ("text/csv", ".csv"),
        ("text/html", ".html"),
        ("text/plain", ".txt"),
        ("text/rtf", ".rtf"),
        ("text/vtt", ".vtt"),
        ("text/x-ssa", ".ssa"),
        ("video/3gpp", ".3gp"),
        ("video/3gpp2", ".3g2"),
        ("video/mp2t", ".ts"),
        ("video/mp4", ".mp4"),
        ("video/mpeg", ".mpg"),
        ("video/ogg", ".ogv"),
        ("video/quicktime", ".mov"),
        ("video/vnd.mpeg.dash.mpd", ".mpd"),
        ("video/webm", ".webm"),
        ("video/x-flv", ".flv"),
        ("video/x-m4v", ".m4v"),
        ("video/x-matroska", ".mkv"),
        ("video/x-ms-asf", ".asf"),
        ("video/x-ms-wmv", ".wmv"),
        ("video/x-msvideo", ".avi"),
    ] {
        assert_eq!(to_extension(mime).as_deref(), Some(expected), "{mime}");
    }
}

#[test]
fn lookups_accept_paths_and_any_case() {
    for path in [
        "mkv",
        ".mkv",
        "film.mkv",
        "FILM.MKV",
        "/srv/a.b/film.mkv",
        r"C:\media\film.mkv",
    ] {
        assert_eq!(mime_type(path), Some("video/x-matroska"), "{path}");
    }
    assert_eq!(to_extension("VIDEO/MP4").as_deref(), Some(".mp4"));
    assert_eq!(
        to_extension("text/html; charset=utf-8").as_deref(),
        Some(".html")
    );
}

#[test]
fn unknown_types_are_reported_as_such() {
    for path in ["", ".", "film.", "film.unknownext", "/srv/mkv"] {
        assert_eq!(mime_type(path), None, "{path:?}");
        assert_eq!(mime_type_or_default(path), "application/octet-stream");
    }
    assert_eq!(to_extension(""), None);
    assert_eq!(to_extension("made/up"), None);
}

#[test]
fn the_registry_covers_at_least_80_extensions() {
    assert!(registered_extensions() >= 80);
}
