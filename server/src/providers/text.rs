//! Comparing titles and cleaning up what online sources return.

use std::sync::LazyLock;

use regex::Regex;

/// Lowercase letters and digits only: `Ranma ½`, `Ranma1/2` and `RANMA 1/2` all become
/// `ranma12`, and `Tom & Jerry` matches `Tom and Jerry`.
pub fn normalize_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for c in title.chars() {
        match c {
            '½' => out.push_str("12"),
            '⅓' => out.push_str("13"),
            '¼' => out.push_str("14"),
            '¾' => out.push_str("34"),
            '&' => out.push_str("and"),
            c if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

/// How well a title found online matches the one Bopfin has: 100 for the same title, 60 when
/// one starts with the other (`Heat` and `Heat: Director's Cut`), otherwise 0.
pub fn title_score(wanted: &str, found: &str) -> i32 {
    let (wanted, found) = (normalize_title(wanted), normalize_title(found));
    if wanted.is_empty() || found.is_empty() {
        0
    } else if wanted == found {
        100
    } else if wanted.len().min(found.len()) >= 4 && (wanted.starts_with(&found) || found.starts_with(&wanted)) {
        60
    } else {
        0
    }
}

/// Score of a candidate, or `None` when it cannot be the item. Titles have to match; when both
/// years are known they may differ by one at most (release dates vary between countries), and a
/// title that only partly matches needs the exact year.
pub fn match_score(title: &str, year: Option<i64>, found_title: &str, found_year: Option<i64>) -> Option<i32> {
    let title = title_score(title, found_title);
    if title == 0 {
        return None;
    }
    let year = match (year, found_year) {
        (Some(a), Some(b)) if a == b => 50,
        (Some(a), Some(b)) if (a - b).abs() == 1 && title == 100 => 20,
        (Some(_), Some(_)) => return None,
        _ if title < 100 => return None,
        _ => 0,
    };
    Some(title + year)
}

/// The year at the start of a date such as `1989-04-15`.
pub fn year_of(date: Option<&str>) -> Option<i64> {
    date?.get(..4)?.parse().ok().filter(|y| *y > 1800)
}

/// Plain text from the bit of HTML that TVMaze and AniList put into descriptions. Paragraphs
/// and line breaks are kept as blank lines, everything else is dropped.
pub fn strip_html(html: &str) -> Option<String> {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            // A lone `<` is text.
            text.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end].trim_start_matches('/').trim();
        let name: String = tag.chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
        if matches!(name.as_str(), "p" | "br" | "div" | "li" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4") {
            text.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    text.push_str(rest);
    let text = decode_entities(&text);
    let paragraphs: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        // AniList ends many descriptions with their source.
        .filter(|line| !(line.starts_with("(Source:") || line.starts_with("[Written by")))
        .collect();
    let text = paragraphs.join("\n\n");
    (!text.is_empty()).then_some(text)
}

/// Decodes the named entities that occur in practice, and all numeric ones.
pub fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';').filter(|end| *end <= 10);
        let decoded = end.and_then(|end| entity(&rest[1..end]).map(|c| (c, end)));
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).filter(|c| !c.is_control() || c.is_whitespace());
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        _ => return None,
    })
}

static NUMBERED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ix) ^(?:episode|ep)\s*\.?\s*\d+$ | \bs\d{1,4}\s*[._-]?\s*e\d{1,4} | \b\d{1,2}x\d{1,4}\b")
        .expect("valid pattern")
});

/// True for an episode title that was made up from the file name rather than known: empty,
/// `Episode 4`, anything with `S01E02` or `7x16` in it, the file name itself or the show's title.
pub fn is_placeholder_episode_title(title: &str, file_stem: &str, show_title: &str) -> bool {
    let title = title.trim();
    title.is_empty()
        || NUMBERED.is_match(title)
        || title.eq_ignore_ascii_case(file_stem.trim())
        || normalize_title(title) == normalize_title(show_title)
}

/// Percent-encodes everything but unreserved characters, for paths and query values.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_titles() {
        assert_eq!(normalize_title("Ranma ½"), "ranma12");
        assert_eq!(normalize_title("Ranma1/2"), "ranma12");
        assert_eq!(normalize_title("Star Wars: Episode IV - A New Hope"), "starwarsepisodeivanewhope");
        assert_eq!(normalize_title("Tom & Jerry"), normalize_title("Tom and Jerry"));
        assert_eq!(normalize_title("Amélie"), "amélie");
    }

    #[test]
    fn scores_candidates() {
        assert_eq!(match_score("Ranma ½", Some(1989), "Ranma ½", Some(1989)), Some(150));
        assert_eq!(match_score("Ranma ½", Some(1989), "Ranma1/2", Some(2024)), None);
        assert_eq!(match_score("Heat", Some(1995), "Heat", Some(1996)), Some(120));
        assert_eq!(match_score("Heat", None, "Heat", Some(1995)), Some(100));
        assert_eq!(match_score("Heat", Some(1995), "Cold", Some(1995)), None);
        // Partial titles need the exact year.
        assert_eq!(match_score("Alien", None, "Aliens", Some(1986)), None);
        assert_eq!(match_score("Blade Runner", Some(1982), "Blade Runner: The Final Cut", Some(1982)), Some(110));
    }

    #[test]
    fn strips_html() {
        let html =
            "<p><b>Ranma Saotome</b> is a martial artist &amp; heir.</p><p>He&#39;s cursed&nbsp;&mdash; badly.</p>";
        assert_eq!(strip_html(html).unwrap(), "Ranma Saotome is a martial artist & heir.\n\nHe's cursed — badly.");
        assert_eq!(strip_html("Line<br>next<br><br>(Source: Somewhere)").unwrap(), "Line\n\nnext");
        assert_eq!(strip_html("1 < 2 &unknown; &#x41;").unwrap(), "1 < 2 &unknown; A");
        assert_eq!(strip_html("<p> </p>"), None);
    }

    #[test]
    fn recognises_placeholder_episode_titles() {
        for title in
            ["", "Episode 4", "episode 12", "Show.Name.S01E02.720p", "S01 E02", "7x16", "Ranma 1-2 - 03", "Ep. 3"]
        {
            assert!(is_placeholder_episode_title(title, "Ranma 1-2 - 03", "Ranma ½"), "{title}");
        }
        assert!(is_placeholder_episode_title("Ranma ½", "x", "Ranma ½"));
        for title in ["Pilot", "The One Where 7 Friends Meet", "1984"] {
            assert!(!is_placeholder_episode_title(title, "x", "Show"), "{title}");
        }
    }

    #[test]
    fn encodes() {
        assert_eq!(encode("Ranma ½ 1989"), "Ranma%20%C2%BD%201989");
        assert_eq!(encode("a/b?c&d"), "a%2Fb%3Fc%26d");
    }
}
