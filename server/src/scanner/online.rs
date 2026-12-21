//! Fills metadata gaps online. Local files always win. Next comes TMDB, when an administrator
//! configured a key, and then the keyless sources in [`crate::providers`]: TVMaze for shows and
//! episodes, IMDb for movie posters, Wikipedia and AniList for what is still missing.

use std::collections::HashMap;

use rayon::prelude::*;
use rusqlite::Transaction;

use super::{Scan, pool, tree::Tree, video::has_local_thumb};
use crate::{
    artwork::Art,
    db::write_tx,
    models::LibraryKind,
    parser,
    providers::{
        Providers, anilist, imdb,
        text::{is_placeholder_episode_title, strip_html},
        tvmaze::{Episode, ImageSet},
    },
    tmdb::{Details, Kind, Tmdb},
};

const BATCH: usize = 12;
/// A bad key or a missing connection would otherwise fail for every item.
const MAX_ERRORS: usize = 3;

struct TmdbFound {
    details: Details,
    poster: Option<Art>,
    backdrop: Option<Art>,
}

/// A movie or show, with what it lacks.
struct Item {
    id: i64,
    title: String,
    year: Option<i64>,
    overview: bool,
    poster: bool,
    backdrop: bool,
}

/// What was found for a movie or a show. Only fills gaps.
#[derive(Default)]
struct Found {
    overview: Option<String>,
    year: Option<i64>,
    genres: Vec<String>,
    rating: Option<f64>,
    poster: Option<Art>,
    backdrop: Option<Art>,
}

impl Found {
    fn add_anime(&mut self, scan: &Scan, providers: &Providers, item: &Item, anime: anilist::Anime) {
        if item.poster && self.poster.is_none() {
            self.poster = scan.download(providers, anime.cover.as_deref());
        }
        if item.backdrop && self.backdrop.is_none() {
            self.backdrop = scan.download(providers, anime.banner.as_deref());
        }
        self.overview = self.overview.take().or(anime.overview);
        if self.genres.is_empty() {
            self.genres = anime.genres;
        }
        self.rating = self.rating.or(anime.rating);
    }

    /// True while AniList might still help.
    fn lacks(&self, item: &Item) -> bool {
        (item.overview && self.overview.is_none())
            || (item.poster && self.poster.is_none())
            || (item.backdrop && self.backdrop.is_none())
    }

    fn write(&self, tx: &Transaction, table: &str, id: i64) -> anyhow::Result<()> {
        for art in [&self.poster, &self.backdrop].into_iter().flatten() {
            art.record(tx)?;
        }
        let hash = |art: &Option<Art>| art.as_ref().map(|a| a.hash.clone());
        tx.prepare_cached(&format!(
            "UPDATE {table} SET overview = coalesce(overview, ?2), year = coalesce(year, ?3),
                 genres = CASE genres WHEN '[]' THEN ?4 ELSE genres END, rating = coalesce(rating, ?5),
                 poster_art = coalesce(poster_art, ?6), backdrop_art = coalesce(backdrop_art, ?7),
                 online_checked = 1
             WHERE id = ?1"
        ))?
        .execute((
            id,
            &self.overview,
            self.year,
            serde_json::to_string(&self.genres)?,
            self.rating,
            hash(&self.poster),
            hash(&self.backdrop),
        ))?;
        Ok(())
    }
}

/// An episode that was not looked up yet.
struct EpisodeTodo {
    id: i64,
    rel: String,
    title: String,
    season: Option<i64>,
    number: Option<i64>,
}

struct ShowTodo {
    item: Item,
    /// The show itself was looked up before; only some of its episodes are new.
    checked: bool,
    episodes: Vec<EpisodeTodo>,
}

#[derive(Default)]
struct ShowFound {
    show: Found,
    episodes: Vec<EpisodeFound>,
}

struct EpisodeFound {
    id: i64,
    title: Option<String>,
    overview: Option<String>,
    thumb: Option<Art>,
}

impl Scan<'_> {
    pub(super) fn fetch_online(&self, library: LibraryKind, tree: &Tree) -> anyhow::Result<()> {
        let providers = Providers::new(&self.app.config);
        self.fetch_tmdb(library, &providers)?;
        if !self.app.online_metadata() {
            return Ok(());
        }
        match library {
            LibraryKind::Tv => self.enrich_shows(&providers, tree),
            _ => self.enrich_movies(&providers),
        }
    }

    /// Looks items up in parallel and writes every batch in one transaction. Gives up after a
    /// few failures.
    fn in_batches<T: Sync, R: Send>(
        &self,
        todo: &[T],
        threads: usize,
        label: impl Fn(&T) -> &str + Sync,
        look_up: impl Fn(&T) -> anyhow::Result<R> + Sync,
        mut write: impl FnMut(&Transaction, &T, R) -> anyhow::Result<()>,
        failed: impl Fn(anyhow::Error),
    ) -> anyhow::Result<()> {
        let pool = pool(threads)?;
        let mut errors = 0;
        for batch in todo.chunks(BATCH) {
            self.app.scan.check_cancelled()?;
            let results: Vec<anyhow::Result<R>> = pool.install(|| {
                batch
                    .par_iter()
                    .map(|item| {
                        self.app.scan.visiting(label(item));
                        look_up(item)
                    })
                    .collect()
            });
            let mut conn = self.app.db.conn()?;
            let tx = write_tx(&mut conn)?;
            for (item, result) in batch.iter().zip(results) {
                match result {
                    Ok(found) => write(&tx, item, found)?,
                    Err(err) => {
                        errors += 1;
                        failed(err);
                    }
                }
            }
            tx.commit()?;
            if errors >= MAX_ERRORS {
                break;
            }
        }
        Ok(())
    }

    /// Downloads and stores a picture; one that cannot be had is simply missing.
    fn download(&self, providers: &Providers, url: Option<&str>) -> Option<Art> {
        let url = url?;
        match providers.http.image(url) {
            Ok(data) => self.app.artwork.store(&data).ok().flatten(),
            Err(err) => {
                tracing::warn!("cannot download {url}: {err:#}");
                None
            }
        }
    }

    // --- TMDB ----------------------------------------------------------------------------------

    fn fetch_tmdb(&self, library: LibraryKind, providers: &Providers) -> anyhow::Result<()> {
        let Some(key) = self.app.settings.read().tmdb_api_key.clone() else { return Ok(()) };
        let config = &self.app.config;
        let tmdb = Tmdb::new(&config.tmdb_api_url, &config.tmdb_image_url, &key);
        let (kind, table) = match library {
            LibraryKind::Tv => (Kind::Show, "shows"),
            _ => (Kind::Movie, "media_items"),
        };
        let todo: Vec<(i64, Option<i64>, String, Option<i64>)> = self
            .app
            .db
            .conn()?
            .prepare(&format!(
                "SELECT id, -tmdb_id, title, year FROM {table}
                 WHERE library_id = ?1 AND (tmdb_id IS NULL OR tmdb_id < 0)
                     AND (overview IS NULL OR poster_art IS NULL OR backdrop_art IS NULL)"
            ))?
            .query_map([self.library], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        let look_up = |(_, tmdb_id, title, year): &(i64, Option<i64>, String, Option<i64>)| {
            let Some(details) = tmdb.find(kind, *tmdb_id, title, *year)? else { return Ok(None) };
            // A missing picture is not worth giving up the rest of the metadata for.
            let image = |size: &str, path: &Option<String>| {
                self.download(providers, Some(&tmdb.image_url(size, path.as_deref()?)))
            };
            Ok(Some(TmdbFound {
                poster: image("w780", &details.poster_path),
                backdrop: image("w1280", &details.backdrop_path),
                details,
            }))
        };
        let write = |tx: &Transaction, (id, ..): &(i64, Option<i64>, String, Option<i64>), found: Option<TmdbFound>| {
            let Some(found) = found else {
                tx.execute(&format!("UPDATE {table} SET tmdb_id = 0 WHERE id = ?1"), [id])?;
                return Ok(());
            };
            for art in [&found.poster, &found.backdrop].into_iter().flatten() {
                art.record(tx)?;
            }
            let d = &found.details;
            let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
            tx.execute(
                &format!(
                    "UPDATE {table} SET tmdb_id = ?2, overview = coalesce(overview, ?3),
                         rating = coalesce(rating, ?4), year = coalesce(year, ?5),
                         genres = CASE genres WHEN '[]' THEN ?6 ELSE genres END,
                         poster_art = coalesce(poster_art, ?7), backdrop_art = coalesce(backdrop_art, ?8)
                     WHERE id = ?1"
                ),
                (
                    id,
                    d.id,
                    text(&d.overview),
                    (d.vote_average > 0.0).then_some(d.vote_average),
                    d.year(),
                    serde_json::to_string(&d.genre_names())?,
                    found.poster.map(|a| a.hash),
                    found.backdrop.map(|a| a.hash),
                ),
            )?;
            if matches!(kind, Kind::Movie) {
                tx.execute(
                    "UPDATE media_items SET tagline = coalesce(tagline, ?2) WHERE id = ?1",
                    (id, text(&d.tagline)),
                )?;
            }
            Ok(())
        };
        self.in_batches(&todo, 4, |t| &t.2, look_up, write, |err| self.app.scan.fail(format!("{err:#}")))
    }

    // --- Movies --------------------------------------------------------------------------------

    fn enrich_movies(&self, providers: &Providers) -> anyhow::Result<()> {
        let todo: Vec<Item> = self
            .app
            .db
            .conn()?
            .prepare(
                "SELECT id, title, year, overview IS NULL, poster_art IS NULL, backdrop_art IS NULL FROM media_items
                 WHERE library_id = ?1 AND kind = 'movie' AND online_checked = 0
                     AND (overview IS NULL OR poster_art IS NULL OR backdrop_art IS NULL)",
            )?
            .query_map([self.library], item_row)?
            .collect::<Result<_, _>>()?;
        self.in_batches(
            &todo,
            4,
            |item| &item.title,
            |item| self.look_up_movie(providers, item),
            |tx, item, found| found.write(tx, "media_items", item.id),
            |err| tracing::warn!("online lookup: {err:#}"),
        )
    }

    fn look_up_movie(&self, providers: &Providers, item: &Item) -> anyhow::Result<Found> {
        let mut found = Found::default();
        if item.poster
            && let Some(hit) = providers.imdb(&item.title, item.year, imdb::MOVIE_TYPES)?
        {
            found.year = hit.year;
            found.poster = self.download(providers, hit.poster.as_deref());
        }
        let year = item.year.or(found.year);
        if (item.overview || (item.poster && found.poster.is_none()))
            && let Some(film) = providers.wikipedia_film(&item.title, year)
        {
            found.overview = Some(film.overview);
            if item.poster && found.poster.is_none() {
                found.poster = self.download(providers, film.poster.as_deref());
            }
        }
        if found.lacks(item)
            && let Some(anime) = providers.anilist(&item.title, year, anilist::MOVIE_FORMATS)
        {
            found.add_anime(self, providers, item, anime);
        }
        Ok(found)
    }

    // --- Shows ---------------------------------------------------------------------------------

    fn enrich_shows(&self, providers: &Providers, tree: &Tree) -> anyhow::Result<()> {
        let todo = self.shows_todo()?;
        // TVMaze allows about twenty requests in ten seconds.
        self.in_batches(
            &todo,
            2,
            |show| &show.item.title,
            |show| self.look_up_show(providers, tree, show),
            |tx, show, found| {
                found.show.write(tx, "shows", show.item.id)?;
                let mut update = tx.prepare_cached(
                    "UPDATE media_items SET title = coalesce(?2, title), sort_title = coalesce(?3, sort_title),
                         overview = coalesce(overview, ?4), thumb_art = coalesce(?5, thumb_art), online_checked = 1
                     WHERE id = ?1",
                )?;
                for episode in found.episodes {
                    if let Some(art) = &episode.thumb {
                        art.record(tx)?;
                    }
                    let sort_title = episode.title.as_deref().map(parser::sort_title);
                    update.execute((
                        episode.id,
                        &episode.title,
                        sort_title,
                        episode.overview,
                        episode.thumb.map(|a| a.hash),
                    ))?;
                }
                let mut checked = tx.prepare_cached("UPDATE media_items SET online_checked = 1 WHERE id = ?1")?;
                for episode in &show.episodes {
                    checked.execute([episode.id])?;
                }
                Ok(())
            },
            |err| tracing::warn!("online lookup: {err:#}"),
        )
    }

    /// Shows that were not looked up yet, or have episodes that were not, with those episodes.
    fn shows_todo(&self) -> anyhow::Result<Vec<ShowTodo>> {
        let conn = self.app.db.conn()?;
        let mut episodes: HashMap<i64, Vec<EpisodeTodo>> = HashMap::new();
        let mut stmt = conn.prepare(
            "SELECT show_id, id, path, title, season_number, episode_number FROM media_items
             WHERE library_id = ?1 AND kind = 'episode' AND online_checked = 0 AND show_id IS NOT NULL",
        )?;
        let mut rows = stmt.query([self.library])?;
        while let Some(r) = rows.next()? {
            let episode =
                EpisodeTodo { id: r.get(1)?, rel: r.get(2)?, title: r.get(3)?, season: r.get(4)?, number: r.get(5)? };
            episodes.entry(r.get(0)?).or_default().push(episode);
        }
        drop(rows);
        drop(stmt);
        let todo: Vec<ShowTodo> = conn
            .prepare(
                "SELECT id, title, year, overview IS NULL, poster_art IS NULL, backdrop_art IS NULL, online_checked
                 FROM shows WHERE library_id = ?1",
            )?
            .query_map([self.library], |r| Ok((item_row(r)?, r.get::<_, bool>(6)?)))?
            .filter_map(|row| match row {
                Ok((item, checked)) => {
                    let episodes = episodes.remove(&item.id).unwrap_or_default();
                    (!checked || !episodes.is_empty()).then(|| Ok(ShowTodo { item, checked, episodes }))
                }
                Err(err) => Some(Err(err)),
            })
            .collect::<Result<_, _>>()?;
        Ok(todo)
    }

    fn look_up_show(&self, providers: &Providers, tree: &Tree, todo: &ShowTodo) -> anyhow::Result<ShowFound> {
        let item = &todo.item;
        let mut found = ShowFound::default();
        let show = providers.tvmaze_show(&item.title, item.year)?;
        if !todo.checked {
            let details = &mut found.show;
            if let Some(show) = &show {
                details.overview = show.summary.as_deref().and_then(strip_html);
                details.year = show.year();
                details.genres = show.genres.clone();
                details.rating = show.rating.average.filter(|r| *r > 0.0);
                if item.poster || item.backdrop {
                    let (poster, background) = providers.tvmaze_artwork(show);
                    if item.poster {
                        details.poster = self.download(providers, poster.as_deref());
                    }
                    if item.backdrop {
                        details.backdrop = self.download(providers, background.as_deref());
                    }
                }
            }
            if item.poster && details.poster.is_none() {
                let hit = providers.imdb(&item.title, item.year, imdb::SHOW_TYPES).unwrap_or_else(|err| {
                    tracing::warn!("IMDb: {err:#}");
                    None
                });
                details.poster = self.download(providers, hit.and_then(|hit| hit.poster).as_deref());
            }
            if details.lacks(item)
                && let Some(anime) = providers.anilist(&item.title, item.year.or(details.year), anilist::SHOW_FORMATS)
            {
                details.add_anime(self, providers, item, anime);
            }
        }
        if let Some(show) = &show
            && !todo.episodes.is_empty()
        {
            let known = providers.tvmaze_episodes(show.id)?;
            found.episodes = todo
                .episodes
                .par_iter()
                .filter_map(|episode| self.look_up_episode(providers, tree, item, episode, &known))
                .collect();
        }
        Ok(found)
    }

    fn look_up_episode(
        &self,
        providers: &Providers,
        tree: &Tree,
        show: &Item,
        episode: &EpisodeTodo,
        known: &[Episode],
    ) -> Option<EpisodeFound> {
        let number = episode.number?;
        let online = known.iter().find(|e| e.season == episode.season && e.number == Some(number))?;
        let stem = parser::split_ext(parser::split_dir(&episode.rel).1).0;
        let title = online
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty() && is_placeholder_episode_title(&episode.title, stem, &show.title));
        // A still of its own always wins; a frame FFmpeg grabbed is replaced.
        let thumb = if has_local_thumb(tree, &episode.rel) {
            None
        } else {
            self.download(providers, online.image.as_ref().and_then(ImageSet::best))
        };
        Some(EpisodeFound {
            id: episode.id,
            title: title.map(str::to_owned),
            overview: online.summary.as_deref().and_then(strip_html),
            thumb,
        })
    }
}

fn item_row(r: &rusqlite::Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        title: r.get(1)?,
        year: r.get(2)?,
        overview: r.get(3)?,
        poster: r.get(4)?,
        backdrop: r.get(5)?,
    })
}
