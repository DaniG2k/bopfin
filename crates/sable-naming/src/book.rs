//! Book and comic stems, with optional series and publication markers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Book<'a> {
    pub name: Option<&'a str>,
    pub series: Option<&'a str>,
    pub index: Option<u32>,
    pub volume: Option<u32>,
    pub year: Option<u16>,
}

pub fn parse(input: &str) -> Book<'_> {
    let mut book = Book::default();
    let mut title = input.trim();
    if let Some(c) = pattern!(r" \(([0-9]{4})\)$").captures(title) {
        book.year = c[1].parse().ok();
        title = &title[..c.get(0).unwrap().start()];
    }
    if let Some(c) =
        pattern!(r"^(.+?) (?:\([0-9]{4}\) )?#([0-9]+)(?: \(of [0-9]+\))?$").captures(title)
    {
        book.series = c.get(1).map(|m| m.as_str());
        book.index = c[2].parse().ok();
        return book;
    }
    if let Some(c) = pattern!(r" \((.+), #([0-9]+)\)$").captures(title) {
        book.series = c.get(1).map(|m| m.as_str());
        book.index = c[2].parse().ok();
        title = &title[..c.get(0).unwrap().start()];
    } else if let Some(c) = pattern!(r"^([0-9]+)(?:\.0+)? - ").captures(title) {
        book.index = c[1].parse().ok();
        title = &title[c.get(0).unwrap().end()..];
    } else {
        for c in pattern!(r"(?i) ([vc])([0-9]+)\b").captures_iter(title) {
            let number = c[2].parse().ok();
            if c[1].eq_ignore_ascii_case("v") {
                book.volume = number;
            } else {
                book.index = number;
            }
        }
    }
    book.name = Some(title);
    book
}
