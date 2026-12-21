//! TVMaze: shows, their posters and backgrounds, and episode names, synopses and stills.

use serde::Deserialize;

use super::{
    Providers,
    text::{encode, match_score, year_of},
};

#[derive(Clone, Debug, Deserialize)]
pub struct Show {
    pub id: i64,
    pub name: String,
    pub premiered: Option<String>,
    pub image: Option<ImageSet>,
    pub summary: Option<String>,
    #[serde(default)]
    pub rating: Rating,
    #[serde(default)]
    pub genres: Vec<String>,
}

impl Show {
    pub fn year(&self) -> Option<i64> {
        year_of(self.premiered.as_deref())
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Rating {
    pub average: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ImageSet {
    pub medium: Option<String>,
    pub original: Option<String>,
}

impl ImageSet {
    pub fn best(&self) -> Option<&str> {
        self.original.as_deref().or(self.medium.as_deref())
    }
}

#[derive(Debug, Deserialize)]
pub struct Episode {
    pub name: Option<String>,
    pub season: Option<i64>,
    pub number: Option<i64>,
    pub summary: Option<String>,
    pub image: Option<ImageSet>,
}

#[derive(Deserialize)]
struct SearchHit {
    show: Show,
}

#[derive(Debug, Deserialize)]
pub struct Image {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub main: bool,
    pub resolutions: Resolutions,
}

#[derive(Debug, Deserialize)]
pub struct Resolutions {
    pub original: Option<Resolution>,
    pub medium: Option<Resolution>,
}

#[derive(Debug, Deserialize)]
pub struct Resolution {
    pub url: String,
    pub width: Option<u32>,
}

/// The show that is meant, out of what a search returned. A matching year beats TVMaze's own
/// ranking, which is what tells `Ranma ½ (1989)` from its 2024 remake.
pub fn best_show(hits: Vec<Show>, title: &str, year: Option<i64>) -> Option<Show> {
    let mut best: Option<(i32, Show)> = None;
    for show in hits {
        let Some(score) = match_score(title, year, &show.name, show.year()) else { continue };
        if best.as_ref().is_none_or(|(top, _)| score > *top) {
            best = Some((score, show));
        }
    }
    best.map(|(_, show)| show)
}

/// Address of the best picture of a kind: the main one, then the largest.
pub fn pick_image(images: &[Image], kind: &str) -> Option<String> {
    let candidates = images.iter().filter(|image| image.kind.as_deref() == Some(kind));
    let best = candidates.max_by_key(|image| {
        let width = image.resolutions.original.as_ref().and_then(|r| r.width).unwrap_or(0);
        (image.main, width)
    })?;
    let resolution = best.resolutions.original.as_ref().or(best.resolutions.medium.as_ref())?;
    Some(resolution.url.clone())
}

impl Providers {
    pub fn tvmaze_show(&self, title: &str, year: Option<i64>) -> anyhow::Result<Option<Show>> {
        let url = format!("{}/search/shows?q={}", self.tvmaze, encode(title));
        let hits: Vec<SearchHit> = self.http.json(&url)?.unwrap_or_default();
        Ok(best_show(hits.into_iter().map(|hit| hit.show).collect(), title, year))
    }

    /// Poster and background of a show. Without the image list, the show's own poster.
    pub fn tvmaze_artwork(&self, show: &Show) -> (Option<String>, Option<String>) {
        let url = format!("{}/shows/{}/images", self.tvmaze, show.id);
        let images: Vec<Image> = match self.http.json(&url) {
            Ok(images) => images.unwrap_or_default(),
            Err(err) => {
                tracing::warn!("no TVMaze images for {}: {err:#}", show.name);
                Vec::new()
            }
        };
        let fallback = show.image.as_ref().and_then(ImageSet::best).map(str::to_owned);
        (pick_image(&images, "poster").or(fallback), pick_image(&images, "background"))
    }

    pub fn tvmaze_episodes(&self, id: i64) -> anyhow::Result<Vec<Episode>> {
        Ok(self.http.json(&format!("{}/shows/{id}/episodes", self.tvmaze))?.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(id: i64, name: &str, premiered: &str) -> Show {
        let json = serde_json::json!({ "id": id, "name": name, "premiered": premiered });
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn the_year_picks_the_original_over_the_remake() {
        let hits = || vec![show(78213, "Ranma1/2", "2024-10-06"), show(2072, "Ranma ½", "1989-04-15")];
        assert_eq!(best_show(hits(), "Ranma ½", Some(1989)).unwrap().id, 2072);
        assert_eq!(best_show(hits(), "Ranma ½", Some(2024)).unwrap().id, 78213);
        // Without a year, TVMaze's ranking decides.
        assert_eq!(best_show(hits(), "Ranma ½", None).unwrap().id, 78213);
        assert!(best_show(hits(), "Urusei Yatsura", None).is_none());
    }

    #[test]
    fn picks_the_main_and_largest_picture() {
        let images: Vec<Image> = serde_json::from_value(serde_json::json!([
            { "type": "poster", "main": false, "resolutions": { "original": { "url": "a", "width": 2000 } } },
            { "type": "poster", "main": true, "resolutions": { "original": { "url": "b", "width": 680 } } },
            { "type": "background", "main": false, "resolutions": { "original": { "url": "c", "width": 1280 } } },
            { "type": "background", "main": false, "resolutions": { "original": { "url": "d", "width": 1920 } } },
            { "type": "banner", "main": true, "resolutions": { "medium": { "url": "e" } } }
        ]))
        .unwrap();
        assert_eq!(pick_image(&images, "poster").as_deref(), Some("b"));
        assert_eq!(pick_image(&images, "background").as_deref(), Some("d"));
        assert_eq!(pick_image(&images, "banner").as_deref(), Some("e"));
        assert_eq!(pick_image(&images, "typography"), None);
    }
}
