//! Filename-only media resolution. Paths may use either Windows or Unix separators.
//! Parsers never access the filesystem.
#![forbid(unsafe_code)]

macro_rules! pattern {
    ($expr:literal) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($expr).expect("invalid naming pattern"));
        &*RE
    }};
}

pub mod audiobook;
pub mod book;
mod clean;
pub mod external;
pub mod music;
pub mod tv;
pub mod video;

pub use clean::{clean_datetime, clean_string, try_clean_string};

fn leaf(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
}

fn parent(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit_once(['/', '\\'])
        .map_or("", |(p, _)| p)
}

fn stem(path: &str) -> &str {
    let file = leaf(path);
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

fn extension(path: &str) -> &str {
    leaf(path).rsplit_once('.').map_or("", |(_, s)| s)
}

fn has_extension(path: &str, choices: &[&str]) -> bool {
    let ext = extension(path);
    choices.iter().any(|s| ext.eq_ignore_ascii_case(s))
}

const SEPARATORS: [char; 5] = [' ', '.', '_', '-', '–'];
