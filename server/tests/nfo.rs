//! NFO files come with downloads, so they may have been written to keep the scanner busy.

use std::{
    fmt::Write,
    time::{Duration, Instant},
};

use bopfin_server::nfo::{self, Nfo};

/// As large as a file may be.
const MAX: usize = 1_000_000;
/// For what has to be read to the end. Debug builds are slow, but still take seconds rather
/// than milliseconds for this much if the time is not proportional to the size.
const SOME: usize = 128 * 1024;

/// `before`, many different pieces up to a size, and `after`.
fn fill(size: usize, before: &str, piece: fn(usize) -> String, after: &str) -> String {
    let mut text = before.to_owned();
    for i in 0.. {
        if text.len() >= size {
            break;
        }
        let _ = write!(text, "{}", piece(i));
    }
    text + after
}

/// The best of a few runs, so that a busy machine does not matter.
fn parse(text: &str) -> (Nfo, Duration) {
    let run = || {
        let started = Instant::now();
        let nfo = nfo::parse(text.as_bytes());
        (nfo, started.elapsed())
    };
    (0..3).map(|_| run()).min_by_key(|(_, time)| *time).unwrap()
}

#[test]
fn adversarial_files_are_dealt_with_quickly() {
    for (name, text) in [
        ("nested", fill(MAX, "", |_| "<a>".into(), "")),
        ("nested, all different", fill(MAX, "<movie>", |i| format!("<a{i}>"), "</movie>")),
        ("attributes", fill(SOME, "<movie ", |i| format!("a{i}=\"\" "), "></movie>")),
        ("genres in one list", fill(MAX, "<movie><genre>", |i| format!("{i:x} / "), "</genre></movie>")),
        ("actors", fill(SOME, "<movie>", |i| format!("<actor><name>{i:x}</name></actor>"), "</movie>")),
        ("tags", fill(SOME, "<movie>", |i| format!("<tag>{i:x}</tag>"), "</movie>")),
    ] {
        let (_, time) = parse(&text);
        assert!(time < Duration::from_millis(100), "{name}: {time:?}");
    }
}

#[test]
fn files_beyond_the_limits_are_ignored() {
    let movie = |inner: &str| format!("<movie><title>Heat</title>{inner}</movie>");
    let title = |text: &str| nfo::parse(text.as_bytes()).title;
    let nested = |n: usize| movie(&("<a>".repeat(n) + &"</a>".repeat(n)));
    assert_eq!(title(&nested(47)).as_deref(), Some("Heat"));
    assert_eq!(title(&nested(48)), None);
    let attributes = |n: usize| movie(&format!("<a {}/>", (0..n).map(|i| format!("a{i}='' ")).collect::<String>()));
    assert_eq!(title(&attributes(64)).as_deref(), Some("Heat"));
    assert_eq!(title(&attributes(65)), None);
    let sized = |n: usize| movie(&format!("<plot>{}</plot>", "x".repeat(n)));
    assert_eq!(title(&sized(1_000_000)).as_deref(), Some("Heat"));
    assert_eq!(title(&sized(1024 * 1024)), None);
    assert_eq!(title(&movie(&"<a/>".repeat(250_001))), None);
}

#[test]
fn unused_elements_do_not_take_anything_with_them() {
    let nfo = nfo::parse(
        b"<movie><actor><name>X<role>Y</actor><title>Heat</title><thumb>/a.jpg</thumb><tag>t</tag>\
          <fanart><thumb>b</thumb></fanart><genre>Crime</genre><studio>S</studio><year>1995</year></movie>\n\
          https://www.themoviedb.org/movie/949",
    );
    assert_eq!((nfo.title.as_deref(), nfo.year, nfo.tmdb_id), (Some("Heat"), Some(1995), Some(949)));
    assert_eq!(nfo.genres, ["Crime"]);
    // Long lists are cut off, wherever that happens to be.
    for padding in 0..8 {
        let genres = format!("{}{}", "x".repeat(padding), "a<![CDATA[&]]>b / ".repeat(1000));
        let cdata = format!("{}{}", "x".repeat(padding), "a&b / ".repeat(1000));
        for list in [genres, format!("<![CDATA[{cdata}]]>")] {
            let nfo = nfo::parse(format!("<movie><title>Heat</title><genre>{list}</genre></movie>").as_bytes());
            assert_eq!(nfo.title.as_deref(), Some("Heat"));
            assert!(nfo.genres.contains(&"a&b".to_owned()), "{:?}", nfo.genres);
        }
    }
    let open = nfo::parse(b"<movie><title>Heat</title><actor><name>X</movie>");
    assert_eq!(open.title.as_deref(), Some("Heat"));
}
