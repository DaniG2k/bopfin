//! Fills metadata gaps from TMDB when a key is configured. Local files always win.

use rayon::prelude::*;

use super::{Scan, pool};
use crate::{
    artwork::Art,
    db::write_tx,
    models::LibraryKind,
    tmdb::{Details, Kind, Tmdb},
};

const BATCH: usize = 12;
const MAX_ERRORS: usize = 3;

struct Found {
    details: Details,
    poster: Option<Art>,
    backdrop: Option<Art>,
}

impl Scan<'_> {
    pub(super) fn fetch_online(&self, library: LibraryKind) -> anyhow::Result<()> {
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

        let pool = pool(4)?;
        let mut errors = 0;
        for batch in todo.chunks(BATCH) {
            self.app.scan.check_cancelled()?;
            let results: Vec<(i64, anyhow::Result<Option<Found>>)> = pool.install(|| {
                batch
                    .par_iter()
                    .map(|(id, tmdb_id, title, year)| {
                        self.app.scan.visiting(title);
                        (*id, self.look_up(&tmdb, kind, *tmdb_id, title, *year))
                    })
                    .collect()
            });
            let mut conn = self.app.db.conn()?;
            let tx = write_tx(&mut conn)?;
            for (id, result) in results {
                match result {
                    Ok(Some(found)) => {
                        for art in [&found.poster, &found.backdrop].into_iter().flatten() {
                            art.record(&tx)?;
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
                    }
                    Ok(None) => {
                        tx.execute(&format!("UPDATE {table} SET tmdb_id = 0 WHERE id = ?1"), [id])?;
                    }
                    Err(err) => {
                        errors += 1;
                        self.app.scan.fail(format!("{err:#}"));
                    }
                }
            }
            tx.commit()?;
            // A bad key or a missing connection would otherwise fail for every item.
            if errors >= MAX_ERRORS {
                break;
            }
        }
        Ok(())
    }

    fn look_up(
        &self,
        tmdb: &Tmdb,
        kind: Kind,
        id: Option<i64>,
        title: &str,
        year: Option<i64>,
    ) -> anyhow::Result<Option<Found>> {
        let Some(details) = tmdb.find(kind, id, title, year)? else { return Ok(None) };
        // A missing picture is not worth giving up the rest of the metadata for.
        let image = |size: &str, path: &Option<String>| {
            let data = tmdb.image(size, path.as_deref()?).ok()?;
            self.app.artwork.store(&data).ok().flatten()
        };
        Ok(Some(Found {
            poster: image("w780", &details.poster_path),
            backdrop: image("w1280", &details.backdrop_path),
            details,
        }))
    }
}
