//! String comparison, sorting, diacritic folding, filename sanitization,
//! delimited-list parsing, and process-argument escaping utilities.

use std::borrow::Cow;
use std::cmp::Ordering;
use unicode_normalization::UnicodeNormalization;

/// Default leading English articles stripped when generating sort titles.
pub const DEFAULT_SORT_ARTICLES: &[&str] = &["the", "a", "an"];

/// Natural alphanumeric comparison (`"Track 2"` < `"Track 10"`).
///
/// Compares contiguous ASCII digit runs by numeric value (supporting arbitrarily large
/// numbers without integer overflow) and non-digit runs lexicographically. Produces a
/// strict total order even when numbers differ only in leading zeroes (e.g. `"02"` vs `"2"`).
#[must_use]
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    natural_cmp_inner(a, b, false)
}

/// Case-insensitive natural alphanumeric comparison (`"track 2"` < `"Track 10"`).
///
/// Falls back to exact byte/char comparison only when case-folded values are identical,
/// guaranteeing a strict total order.
#[must_use]
pub fn natural_cmp_case_insensitive(a: &str, b: &str) -> Ordering {
    natural_cmp_inner(a, b, true).then_with(|| a.cmp(b))
}

fn natural_cmp_inner(a: &str, b: &str, case_insensitive: bool) -> Ordering {
    let mut ai = a.char_indices().peekable();
    let mut bi = b.char_indices().peekable();

    while let (Some(&(a_pos, ac)), Some(&(b_pos, bc))) = (ai.peek(), bi.peek()) {
        if ac.is_ascii_digit() && bc.is_ascii_digit() {
            let a_end = consume_digits(a, &mut ai, a_pos);
            let b_end = consume_digits(b, &mut bi, b_pos);
            let a_num = &a[a_pos..a_end];
            let b_num = &b[b_pos..b_end];

            let ord = compare_digit_runs(a_num, b_num);
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            ai.next();
            bi.next();
            let ord = if case_insensitive {
                ac.to_lowercase().cmp(bc.to_lowercase())
            } else {
                ac.cmp(&bc)
            };
            if ord != Ordering::Equal {
                return ord;
            }
        }
    }

    match (ai.peek(), bi.peek()) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(_), Some(_)) => unreachable!(),
    }
}

fn consume_digits(
    s: &str,
    iter: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    start: usize,
) -> usize {
    let mut end = start;
    while let Some(&(pos, ch)) = iter.peek() {
        if ch.is_ascii_digit() {
            end = pos + ch.len_utf8();
            iter.next();
        } else {
            break;
        }
    }
    debug_assert!(end <= s.len());
    end
}

fn compare_digit_runs(a: &str, b: &str) -> Ordering {
    let a_trimmed = a.trim_start_matches('0');
    let b_trimmed = b.trim_start_matches('0');

    a_trimmed
        .len()
        .cmp(&b_trimmed.len())
        .then_with(|| a_trimmed.cmp(b_trimmed))
        .then_with(|| a.len().cmp(&b.len()))
}

/// Strips leading English sort articles (`"The "`, `"A "`, `"An "`, case-insensitive)
/// when followed by whitespace and a non-empty remainder.
///
/// Examples:
/// - `"The Matrix"` -> `"Matrix"`
/// - `"A Clockwork Orange"` -> `"Clockwork Orange"`
/// - `"Theater"` -> `"Theater"`
/// - `"The"` -> `"The"`
#[must_use]
pub fn strip_sort_articles(title: &str) -> &str {
    strip_leading_articles(title, DEFAULT_SORT_ARTICLES)
}

/// Strips any matching leading article from `articles` (case-insensitive) when followed
/// by ASCII whitespace and a non-empty remainder.
#[must_use]
pub fn strip_leading_articles<'a>(title: &'a str, articles: &[&str]) -> &'a str {
    let trimmed = title.trim();
    for article in articles {
        if article.is_empty() {
            continue;
        }
        let art_len = article.len();
        if trimmed.len() <= art_len || !trimmed.is_char_boundary(art_len) {
            continue;
        }
        let (prefix, rest) = trimmed.split_at(art_len);
        if prefix.eq_ignore_ascii_case(article) {
            let mut rest_chars = rest.chars();
            if matches!(rest_chars.next(), Some(c) if c.is_whitespace()) {
                let candidate = rest.trim_start();
                if !candidate.is_empty() {
                    return candidate;
                }
            }
        }
    }
    trimmed
}

/// Produces a normalized sort title by stripping leading articles and folding diacritics
/// while preserving non-diacritic Unicode (such as `Ranma ½` or Korean Hangul).
#[must_use]
pub fn sort_title(title: &str) -> String {
    let stripped = strip_sort_articles(title);
    remove_diacritics(stripped)
}

/// Returns `true` if `ch` is a Unicode combining diacritical mark.
#[inline]
fn is_combining_diacritic(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F // Combining Diacritical Marks
            | 0x1AB0..=0x1AFF // Combining Diacritical Marks Extended
            | 0x1DC0..=0x1DFF // Combining Diacritical Marks Supplement
            | 0x20D0..=0x20FF // Combining Diacritical Marks for Symbols
            | 0xFE20..=0xFE2F // Combining Half Marks
    )
}

/// Explicit foldings for Latin characters/ligatures that do not decompose via canonical NFD.
#[inline]
fn special_latin_fold(ch: char) -> Option<&'static str> {
    match ch {
        'œ' => Some("oe"),
        'Œ' => Some("OE"),
        'æ' => Some("ae"),
        'Æ' => Some("AE"),
        'ß' => Some("ss"),
        'ẞ' => Some("SS"),
        'ø' => Some("o"),
        'Ø' => Some("O"),
        'ł' => Some("l"),
        'Ł' => Some("L"),
        'đ' => Some("d"),
        'Đ' => Some("D"),
        'ð' => Some("d"),
        'Ð' => Some("D"),
        'þ' => Some("th"),
        'Þ' => Some("TH"),
        'ı' => Some("i"),
        'İ' => Some("I"),
        'ħ' => Some("h"),
        'Ħ' => Some("H"),
        'ŧ' => Some("t"),
        'Ŧ' => Some("T"),
        _ => None,
    }
}

/// Removes diacritics and folds Latin ligatures (e.g. `œ -> oe`, `åäö -> aao`,
/// `Kieślowski -> Kieslowski`, `Cidadão Kane -> Cidadao Kane`, `Béla Tarr -> Bela Tarr`)
/// while preserving non-diacritic Unicode characters such as `Ranma ½`, Korean Hangul,
/// Japanese kana, and CJK ideographs.
#[must_use]
pub fn remove_diacritics(input: &str) -> String {
    if input.is_ascii() {
        return input.to_owned();
    }

    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() {
            out.push(ch);
            continue;
        }
        if is_combining_diacritic(ch) {
            continue;
        }
        if let Some(replacement) = special_latin_fold(ch) {
            out.push_str(replacement);
            continue;
        }

        // Canonical NFD decomposition: only strip combining diacritical marks when present.
        // Hangul syllables, Japanese kana with dakuten, and Unicode fractions like `½`
        // contain no combining diacritical marks in this range and are preserved verbatim.
        let mut decomposed = [0 as char; 8];
        let mut count = 0usize;
        let mut saw_diacritic = false;
        let mut overflow = false;

        for d in std::iter::once(ch).nfd() {
            if is_combining_diacritic(d) {
                saw_diacritic = true;
            } else if count < decomposed.len() {
                decomposed[count] = d;
                count += 1;
            } else {
                overflow = true;
            }
        }

        if saw_diacritic {
            if overflow {
                for d in std::iter::once(ch).nfd() {
                    if !is_combining_diacritic(d) {
                        out.push(d);
                    }
                }
            } else {
                for &d in &decomposed[..count] {
                    out.push(d);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Decodes a UTF-16 code unit slice while stripping invalid unpaired surrogates, then
/// removes diacritics (matching Jellyfin's `RemoveDiacritics` behavior on invalid UTF-16).
#[must_use]
pub fn remove_diacritics_utf16(units: &[u16]) -> String {
    let cleaned: String = std::char::decode_utf16(units.iter().copied())
        .filter_map(Result::ok)
        .collect();
    remove_diacritics(&cleaned)
}

/// Returns `true` if `remove_diacritics(input)` would modify `input`.
#[must_use]
pub fn has_diacritics(input: &str) -> bool {
    if input.is_ascii() {
        return false;
    }
    remove_diacritics(input) != input
}

/// Returns `true` if `units` contains any invalid UTF-16 surrogates or removable diacritics.
#[must_use]
pub fn has_diacritics_utf16(units: &[u16]) -> bool {
    let mut had_invalid = false;
    let mut cleaned = String::with_capacity(units.len());
    for decoded in std::char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok(ch) => cleaned.push(ch),
            Err(_) => had_invalid = true,
        }
    }
    had_invalid || has_diacritics(&cleaned)
}

/// Counts occurrences of `needle` in `s`.
#[must_use]
pub fn count_char(s: &str, needle: char) -> usize {
    s.chars().filter(|&c| c == needle).count()
}

/// Returns the substring before the first occurrence of `needle`, or the entire string
/// if `needle` is not present.
#[must_use]
pub fn left_part(s: &str, needle: char) -> &str {
    match s.find(needle) {
        Some(idx) => &s[..idx],
        None => s,
    }
}

/// Returns the substring after the last occurrence of `needle`, or the entire string
/// if `needle` is not present.
#[must_use]
pub fn right_part(s: &str, needle: char) -> &str {
    match s.rfind(needle) {
        Some(idx) => &s[idx + needle.len_utf8()..],
        None => s,
    }
}

/// Escapes an argument for embedding inside double-quoted command-line strings
/// (doubling backslashes immediately preceding a double quote or at the end of the string,
/// and escaping every double quote as `\"`).
///
/// Returns `Cow::Borrowed(input)` without allocating when no escaping is required.
#[must_use]
pub fn escape_process_argument(input: &str) -> Cow<'_, str> {
    if !input.contains('"') && !input.ends_with('\\') {
        return Cow::Borrowed(input);
    }

    let mut out = String::with_capacity(input.len() + 4);
    let mut pending_backslashes = 0usize;

    for ch in input.chars() {
        if ch == '\\' {
            pending_backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(pending_backslashes * 2) {
                out.push('\\');
            }
            pending_backslashes = 0;
            out.push('\\');
            out.push('"');
        } else {
            for _ in 0..pending_backslashes {
                out.push('\\');
            }
            pending_backslashes = 0;
            out.push(ch);
        }
    }

    for _ in 0..(pending_backslashes * 2) {
        out.push('\\');
    }

    Cow::Owned(out)
}

/// Windows reserved device filenames (case-insensitive).
const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Sanitizes an arbitrary string into a safe cross-platform single filename component.
///
/// - Replaces forbidden filesystem characters (`< > : " / \ | ? *`) and ASCII control
///   characters (`0x00..=0x1F`, `0x7F`) with `_` (collapsing consecutive replacements).
/// - Strips leading/trailing whitespace and trailing dots.
/// - Prefixes Windows reserved device names (`CON`, `NUL`, `COM1`, etc.) with `_`.
/// - Guarantees a non-empty result that is never `.` or `..` (falling back to `"_"`).
#[must_use]
pub fn sanitize_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_underscore = false;

    for ch in name.chars() {
        let forbidden = matches!(
            ch,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1F' | '\x7F'
        );
        if forbidden {
            if !prev_underscore {
                out.push('_');
                prev_underscore = true;
            }
        } else {
            out.push(ch);
            prev_underscore = false;
        }
    }

    let trimmed = out.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return "_".to_owned();
    }

    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    let is_reserved = WINDOWS_RESERVED_NAMES
        .iter()
        .any(|r| stem.eq_ignore_ascii_case(r));

    if is_reserved {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

/// Parses a delimited list using custom separator characters, trimming whitespace around
/// each token and skipping empty entries.
#[must_use]
pub fn parse_delimited_list<'a>(input: &'a str, delimiters: &[char]) -> Vec<&'a str> {
    input
        .split(delimiters)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parses a comma-delimited list (`"a, b, c"` -> `["a", "b", "c"]`), skipping empty entries.
#[must_use]
pub fn parse_comma_delimited(input: &str) -> Vec<&str> {
    parse_delimited_list(input, &[','])
}

/// Parses a pipe-delimited list (`"Rock | Jazz || Ambient"` -> `["Rock", "Jazz", "Ambient"]`).
#[must_use]
pub fn parse_pipe_delimited(input: &str) -> Vec<&str> {
    parse_delimited_list(input, &['|'])
}

/// Parses a list delimited by either commas or pipes (`"a, b | c"` -> `["a", "b", "c"]`).
#[must_use]
pub fn parse_comma_or_pipe_delimited(input: &str) -> Vec<&str> {
    parse_delimited_list(input, &[',', '|'])
}
