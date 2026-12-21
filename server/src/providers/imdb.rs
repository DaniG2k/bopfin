//! IMDb's public search suggestions, which carry an official poster for most titles.

use serde::Deserialize;

use super::{
    Providers,
    text::{encode, match_score},
};

pub const MOVIE_TYPES: &[&str] = &["movie", "tvMovie", "video"];
pub const SHOW_TYPES: &[&str] = &["tvSeries", "tvMiniSeries"];

#[derive(Debug, Deserialize)]
struct Suggestions {
    #[serde(default)]
    d: Vec<Suggestion>,
}

#[derive(Debug, Deserialize)]
pub struct Suggestion {
    /// Title.
    pub l: Option<String>,
    /// Kind of title; missing on editorial entries such as lists.
    pub qid: Option<String>,
    /// Year of release.
    pub y: Option<i64>,
    pub i: Option<SuggestionImage>,
}

#[derive(Debug, Deserialize)]
pub struct SuggestionImage {
    #[serde(rename = "imageUrl")]
    pub image_url: Option<String>,
}

/// What IMDb knows about a title.
#[derive(Debug, PartialEq)]
pub struct Hit {
    pub year: Option<i64>,
    pub poster: Option<String>,
}

/// The best suggestion of one of `types` for this title.
pub fn best_suggestion(suggestions: &[Suggestion], title: &str, year: Option<i64>, types: &[&str]) -> Option<Hit> {
    let mut best: Option<(i32, &Suggestion)> = None;
    for s in suggestions {
        let (Some(kind), Some(name)) = (s.qid.as_deref(), s.l.as_deref()) else { continue };
        if !types.contains(&kind) {
            continue;
        }
        let Some(score) = match_score(title, year, name, s.y) else { continue };
        if best.is_none_or(|(top, _)| score > top) {
            best = Some((score, s));
        }
    }
    best.map(|(_, s)| Hit { year: s.y, poster: s.i.as_ref().and_then(|i| i.image_url.as_deref()).map(resize) })
}

/// Amazon's image servers scale on request: a 900 pixel wide poster instead of the original,
/// which can be several thousand pixels and megabytes.
pub fn resize(url: &str) -> String {
    match url.strip_suffix("._V1_.jpg") {
        Some(base) => format!("{base}._V1_QL85_UX900_.jpg"),
        None => url.to_owned(),
    }
}

impl Providers {
    pub fn imdb(&self, title: &str, year: Option<i64>, types: &[&str]) -> anyhow::Result<Option<Hit>> {
        let queries = match year {
            Some(year) => vec![format!("{title} {year}"), title.to_owned()],
            None => vec![title.to_owned()],
        };
        for query in queries {
            let url = format!("{}/x/{}.json", self.imdb, encode(&query.to_lowercase()));
            let found: Option<Suggestions> = self.http.json(&url)?;
            if let Some(hit) = found.and_then(|s| best_suggestion(&s.d, title, year, types)) {
                return Ok(Some(hit));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_lists_and_other_kinds() {
        let suggestions: Suggestions = serde_json::from_value(serde_json::json!({ "d": [
            { "l": "Best Of", "s": "Editorial list", "i": { "imageUrl": "https://m.media-amazon.com/list._V1_.jpg" } },
            { "l": "Heat", "qid": "tvSeries", "y": 1995, "i": { "imageUrl": "https://m.media-amazon.com/show._V1_.jpg" } },
            { "l": "Heat", "qid": "movie", "y": 1986, "i": { "imageUrl": "https://m.media-amazon.com/old._V1_.jpg" } },
            { "l": "Heat", "qid": "movie", "y": 1995, "i": { "imageUrl": "https://m.media-amazon.com/heat._V1_.jpg" } }
        ]}))
        .unwrap();
        let hit = best_suggestion(&suggestions.d, "Heat", Some(1995), MOVIE_TYPES).unwrap();
        assert_eq!(hit.poster.as_deref(), Some("https://m.media-amazon.com/heat._V1_QL85_UX900_.jpg"));
        assert_eq!(best_suggestion(&suggestions.d, "Best Of", None, MOVIE_TYPES), None);
        let show = best_suggestion(&suggestions.d, "Heat", Some(1995), SHOW_TYPES).unwrap();
        assert_eq!(show.poster.as_deref(), Some("https://m.media-amazon.com/show._V1_QL85_UX900_.jpg"));
    }

    #[test]
    fn resizes_only_known_addresses() {
        assert_eq!(
            resize("https://m.media-amazon.com/a@._V1_.jpg"),
            "https://m.media-amazon.com/a@._V1_QL85_UX900_.jpg"
        );
        assert_eq!(resize("https://m.media-amazon.com/a.png"), "https://m.media-amazon.com/a.png");
    }
}
