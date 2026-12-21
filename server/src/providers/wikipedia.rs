//! Wikipedia's page summaries: a clean description of a film, and its poster as a last resort.

use serde::Deserialize;

use super::{
    Providers,
    text::{encode, normalize_title},
};

#[derive(Debug, Default, Deserialize)]
pub struct Summary {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub extract: Option<String>,
    pub originalimage: Option<Picture>,
    pub thumbnail: Option<Picture>,
}

#[derive(Debug, Deserialize)]
pub struct Picture {
    pub source: String,
}

#[derive(Deserialize)]
struct SearchResult {
    query: SearchQuery,
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    search: Vec<SearchHit>,
}

#[derive(Deserialize)]
struct SearchHit {
    title: String,
}

#[derive(Debug, PartialEq)]
pub struct Film {
    pub overview: String,
    pub poster: Option<String>,
}

/// The film itself, not a disambiguation page or an article about something else of that name.
pub fn film(summary: Summary, title: &str, year: Option<i64>) -> Option<Film> {
    if summary.kind.as_deref() != Some("standard") {
        return None;
    }
    let page = summary.title.as_deref()?;
    let page = page.split(" (").next().unwrap_or(page);
    if normalize_title(page) != normalize_title(title) {
        return None;
    }
    let extract = summary.extract.filter(|e| !e.trim().is_empty())?;
    let about = format!("{} {}", summary.description.as_deref().unwrap_or(""), extract).to_lowercase();
    let is_film = ["film", "movie", "animated feature"].iter().any(|word| about.contains(word));
    if !is_film || year.is_some_and(|year| !about.contains(&year.to_string())) {
        return None;
    }
    let poster = summary.originalimage.or(summary.thumbnail).map(|p| p.source);
    Some(Film { overview: extract.trim().to_owned(), poster })
}

impl Providers {
    pub fn wikipedia_film(&self, title: &str, year: Option<i64>) -> Option<Film> {
        self.optional(&self.wikipedia_down, || {
            let mut pages = Vec::new();
            if let Some(year) = year {
                pages.push(format!("{title} ({year} film)"));
            }
            pages.extend([format!("{title} (film)"), title.to_owned()]);
            for page in &pages {
                if let Some(film) = self.wikipedia_summary(page)?.and_then(|s| film(s, title, year)) {
                    return Ok(Some(film));
                }
            }
            let words = match year {
                Some(year) => format!("{title} {year} film"),
                None => format!("{title} film"),
            };
            let url = format!(
                "{}/w/api.php?action=query&list=search&format=json&srlimit=5&srsearch={}",
                self.wikipedia,
                encode(&words)
            );
            let hits = self.http.json::<SearchResult>(&url)?.map(|r| r.query.search).unwrap_or_default();
            for hit in hits.iter().filter(|hit| !pages.contains(&hit.title)) {
                if let Some(film) = self.wikipedia_summary(&hit.title)?.and_then(|s| film(s, title, year)) {
                    return Ok(Some(film));
                }
            }
            Ok(None)
        })
    }

    fn wikipedia_summary(&self, page: &str) -> anyhow::Result<Option<Summary>> {
        let url = format!("{}/api/rest_v1/page/summary/{}", self.wikipedia, encode(&page.replace(' ', "_")));
        self.http.json(&url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(title: &str, description: &str, extract: &str) -> Summary {
        Summary {
            kind: Some("standard".into()),
            title: Some(title.into()),
            description: Some(description.into()),
            extract: Some(extract.into()),
            originalimage: Some(Picture { source: "https://upload.wikimedia.org/heat.jpg".into() }),
            thumbnail: None,
        }
    }

    #[test]
    fn accepts_only_the_film() {
        let heat = || summary("Heat (1995 film)", "1995 film by Michael Mann", "Heat is a 1995 American crime film.");
        let film = film(heat(), "Heat", Some(1995)).unwrap();
        assert_eq!(film.poster.as_deref(), Some("https://upload.wikimedia.org/heat.jpg"));
        assert!(super::film(heat(), "Heat", Some(1986)).is_none());
        assert!(super::film(summary("Heat", "Energy in transfer", "In thermodynamics..."), "Heat", None).is_none());
        let disambiguation = Summary { kind: Some("disambiguation".into()), ..heat() };
        assert!(super::film(disambiguation, "Heat", None).is_none());
        assert!(super::film(heat(), "Cold", None).is_none());
    }
}
