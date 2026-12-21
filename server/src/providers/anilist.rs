//! AniList: wide banners, covers and descriptions of anime films and series.

use serde::Deserialize;
use serde_json::json;

use super::{
    Providers,
    text::{match_score, strip_html},
};

const QUERY: &str = "query ($search: String) {
  Page(perPage: 8) {
    media(search: $search, type: ANIME) {
      title { romaji english native }
      synonyms
      format
      startDate { year }
      bannerImage
      coverImage { extraLarge large }
      description(asHtml: false)
      genres
      averageScore
    }
  }
}";

pub const MOVIE_FORMATS: &[&str] = &["MOVIE"];
pub const SHOW_FORMATS: &[&str] = &["TV", "TV_SHORT", "ONA", "OVA"];

#[derive(Deserialize)]
struct Response {
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(rename = "Page")]
    page: Page,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    media: Vec<Media>,
}

#[derive(Debug, Deserialize)]
pub struct Media {
    pub title: Titles,
    #[serde(default)]
    pub synonyms: Vec<String>,
    pub format: Option<String>,
    #[serde(rename = "startDate")]
    pub start_date: Option<StartDate>,
    #[serde(rename = "bannerImage")]
    pub banner_image: Option<String>,
    #[serde(rename = "coverImage")]
    pub cover_image: Option<Cover>,
    pub description: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(rename = "averageScore")]
    pub average_score: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct Titles {
    pub romaji: Option<String>,
    pub english: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StartDate {
    pub year: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct Cover {
    #[serde(rename = "extraLarge")]
    pub extra_large: Option<String>,
    pub large: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Anime {
    pub banner: Option<String>,
    pub cover: Option<String>,
    pub overview: Option<String>,
    pub genres: Vec<String>,
    /// Out of ten, like everything else.
    pub rating: Option<f64>,
}

/// The entry whose title (in any language) and year match, of one of `formats`.
pub fn best_media(media: Vec<Media>, title: &str, year: Option<i64>, formats: &[&str]) -> Option<Anime> {
    let mut best: Option<(i32, Media)> = None;
    for m in media {
        if !m.format.as_deref().is_some_and(|f| formats.contains(&f)) {
            continue;
        }
        let found_year = m.start_date.as_ref().and_then(|d| d.year);
        let names = [&m.title.english, &m.title.romaji, &m.title.native].into_iter().flatten().chain(&m.synonyms);
        let Some(score) = names.filter_map(|name| match_score(title, year, name, found_year)).max() else { continue };
        if best.as_ref().is_none_or(|(top, _)| score > *top) {
            best = Some((score, m));
        }
    }
    let (_, m) = best?;
    let cover = m.cover_image.and_then(|c| c.extra_large.or(c.large));
    Some(Anime {
        banner: m.banner_image,
        cover,
        overview: m.description.as_deref().and_then(strip_html),
        genres: m.genres,
        rating: m.average_score.filter(|s| *s > 0.0).map(|s| s / 10.0),
    })
}

impl Providers {
    pub fn anilist(&self, title: &str, year: Option<i64>, formats: &[&str]) -> Option<Anime> {
        self.optional(&self.anilist_down, || {
            let body = json!({ "query": QUERY, "variables": { "search": title } });
            let response: Option<Response> = self.http.post_json(&self.anilist, &body)?;
            let media = response.and_then(|r| r.data).map(|d| d.page.media).unwrap_or_default();
            Ok(best_media(media, title, year, formats))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_any_title_of_the_right_format() {
        let media = || -> Vec<Media> {
            serde_json::from_value(json!([
                { "title": { "romaji": "Kimi no Na wa.", "english": "Your Name." }, "format": "MOVIE",
                  "startDate": { "year": 2016 }, "bannerImage": "https://s4.anilist.co/banner.jpg",
                  "coverImage": { "extraLarge": "https://s4.anilist.co/cover.jpg" },
                  "description": "Mitsuha and Taki.<br><br>(Source: Crunchyroll)", "averageScore": 85 },
                { "title": { "romaji": "Kimi no Na wa." }, "format": "MUSIC", "startDate": { "year": 2016 } }
            ]))
            .unwrap()
        };
        let anime = best_media(media(), "Your Name", Some(2016), MOVIE_FORMATS).unwrap();
        assert_eq!(anime.banner.as_deref(), Some("https://s4.anilist.co/banner.jpg"));
        assert_eq!(anime.overview.as_deref(), Some("Mitsuha and Taki."));
        assert_eq!(anime.rating, Some(8.5));
        assert!(best_media(media(), "Kimi no Na wa", Some(2016), SHOW_FORMATS).is_none());
        assert!(best_media(media(), "Kimi no Na wa", Some(2010), MOVIE_FORMATS).is_none());
    }
}
