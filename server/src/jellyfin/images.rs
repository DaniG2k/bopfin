//! Artwork.
//!
//! Many clients load images without any credentials: in Jellyfin they are public. Here, a
//! request needs either the token of a session or the image's `tag`, which only signed-in
//! clients learn. A tag is derived from the content of the image *and a secret of this
//! server*: hashes of the images alone could be computed by anyone who has the same poster,
//! and would reveal which films are in the library.

use std::collections::HashMap;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, Method, Uri},
    response::Response,
};
use rusqlite::{Connection, Row};
use sha2::{Digest, Sha256};

use super::{auth, id::ItemId, query::Params};
use crate::{
    api::stream::{VERSIONED_ARTWORK, serve_artwork},
    error::{ApiError, ApiResult, OrNotFound},
    state::AppState,
};

/// Without a matching tag, the same URL may show a different image later on.
const UNVERSIONED_ARTWORK: &str = "private, max-age=3600";

/// The secret that goes into tags.
pub struct TagKey(pub String);

impl TagKey {
    pub fn tag(&self, hash: &str) -> String {
        // Both parts have a fixed length, and only half of the digest is ever shown.
        hex::encode(&Sha256::digest(format!("{}{hash}", self.0))[..16])
    }

    fn matches(&self, hash: &str, tag: &str) -> bool {
        let want = self.tag(hash);
        // Takes the same time wherever the first difference is.
        want.len() == tag.len()
            && want.bytes().zip(tag.bytes()).fold(0, |acc, (a, b)| acc | (a ^ b.to_ascii_lowercase())) == 0
    }
}

/// Content hashes of the images that represent an item.
#[derive(Clone, Debug, Default)]
pub struct Art {
    pub primary: Option<String>,
    pub backdrop: Option<String>,
    pub thumb: Option<String>,
}

/// Films show their poster, episodes a still. A frame of the video is better than nothing, and
/// so is what belongs to the show.
fn media_art(r: &Row<'_>) -> rusqlite::Result<(i64, Art)> {
    let get = |at: usize| r.get::<_, Option<String>>(at);
    let is_episode: bool = r.get(1)?;
    let (poster, backdrop, still) = (get(2)?, get(3)?, get(4)?);
    let (show_poster, show_backdrop) = (get(5)?, get(6)?);
    let any_backdrop = backdrop.or(show_backdrop);
    let art = Art {
        primary: if is_episode { still.clone().or(poster).or(show_poster) } else { poster.or(still.clone()) },
        thumb: still.clone().or(any_backdrop.clone()),
        backdrop: any_backdrop.or(still),
    };
    Ok((r.get(0)?, art))
}

fn show_art(r: &Row<'_>) -> rusqlite::Result<(i64, Art)> {
    let backdrop: Option<String> = r.get(2)?;
    Ok((r.get(0)?, Art { primary: r.get(1)?, thumb: backdrop.clone(), backdrop }))
}

fn cover(r: &Row<'_>) -> rusqlite::Result<(i64, Art)> {
    Ok((r.get(0)?, Art { primary: r.get(1)?, ..Art::default() }))
}

const MEDIA: &str = "SELECT m.id, m.kind = 'episode', m.poster_art, m.backdrop_art, nullif(m.thumb_art, ''),
         s.poster_art, s.backdrop_art
     FROM media_items m LEFT JOIN shows s ON s.id = m.show_id";
const SHOWS: &str = "SELECT m.id, m.poster_art, m.backdrop_art FROM shows m";
const ARTISTS: &str = "SELECT m.id, m.art_hash FROM artists m";
const ALBUMS: &str = "SELECT m.id, m.art_hash FROM albums m";
const TRACKS: &str =
    "SELECT m.id, coalesce(a.art_hash, m.art_hash) FROM tracks m LEFT JOIN albums a ON a.id = m.album_id";

/// The table with the images of an item, and its row. `None` for what has no images.
fn source(id: ItemId) -> Option<(&'static str, i64)> {
    match id {
        ItemId::Movie(id) | ItemId::Episode(id) => Some((MEDIA, id)),
        ItemId::Show(id) | ItemId::Season { show_id: id, .. } => Some((SHOWS, id)),
        ItemId::Artist(id) => Some((ARTISTS, id)),
        ItemId::Album(id) => Some((ALBUMS, id)),
        ItemId::Track(id) => Some((TRACKS, id)),
        _ => None,
    }
}

/// The images of many items, with one query per kind.
pub fn art(conn: &Connection, items: &[ItemId]) -> ApiResult<HashMap<ItemId, Art>> {
    let mut rows: HashMap<&'static str, Vec<i64>> = HashMap::new();
    for (sql, id) in items.iter().copied().filter_map(source) {
        rows.entry(sql).or_default().push(id);
    }
    let mut found: HashMap<(&'static str, i64), Art> = HashMap::new();
    for (sql, ids) in rows {
        let map = match sql {
            MEDIA => media_art,
            SHOWS => show_art,
            _ => cover,
        };
        let mut stmt = conn.prepare_cached(&format!("{sql} WHERE m.id IN (SELECT value FROM json_each(?1))"))?;
        for row in stmt.query_map([serde_json::to_string(&ids)?], map)? {
            let (id, art) = row?;
            found.insert((sql, id), art);
        }
    }
    let art_of = |id: &ItemId| Some((*id, found.get(&source(*id)?)?.clone()));
    Ok(items.iter().filter_map(art_of).collect())
}

pub async fn image(
    State(app): State<AppState>,
    Path(path): Path<HashMap<String, String>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let part = |name: &str| path.get(name).map_or("", String::as_str);
    let id = part("id").parse::<ItemId>().ok();
    let (kind, is_first) = (part("type").to_owned(), matches!(part("index"), "" | "0"));
    let tag = Params::from_uri(&uri).get("tag").map(str::to_owned);

    let identified = auth::identify(&app, &method, &uri, &headers).await?.is_some();
    if !identified && tag.is_none() {
        return Err(ApiError::unauthorized("Please sign in"));
    }
    let find = move |conn: &mut Connection| {
        let Some(id) = id else { return Ok(None) };
        let art = art(conn, &[id])?.remove(&id).unwrap_or_default();
        Ok(match kind.as_str() {
            "primary" => art.primary,
            "backdrop" => art.backdrop,
            "thumb" => art.thumb,
            _ => None,
        }
        .filter(|_| is_first))
    };
    let hash = app.db.call(find).await?;
    let is_versioned = matches!((&hash, &tag), (Some(hash), Some(tag)) if app.jellyfin.tags.matches(hash, tag));
    // The same answer whether an item exists or not: strangers learn nothing from guessing.
    if !identified && !is_versioned {
        return Err(ApiError::unauthorized("Please sign in"));
    }
    let hash = hash.ok_or_else(|| ApiError::not_found("Image"))?;
    let wanted = hash.clone();
    let mime: String = app
        .db
        .call(move |conn| {
            conn.query_row("SELECT mime FROM artwork WHERE hash = ?1", [wanted], |r| r.get(0)).or_not_found("Image")
        })
        .await?;
    let cache = if is_versioned { VERSIONED_ARTWORK } else { UNVERSIONED_ARTWORK };
    serve_artwork(&app, &hash, mime, cache, &headers).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_depend_on_the_image_and_the_server() {
        let (here, there) = (TagKey("a".repeat(64)), TagKey("b".repeat(64)));
        let (one, two) = ("1".repeat(64), "2".repeat(64));
        let tag = here.tag(&one);
        assert_eq!(tag.len(), 32);
        assert!(here.matches(&one, &tag) && here.matches(&one, &tag.to_uppercase()));
        assert!(!here.matches(&two, &tag) && !there.matches(&one, &tag));
        // Neither the hash of the image nor any part of the tag will do.
        for bad in ["", &one[..32], &tag[..31], &format!("{tag}0")] {
            assert!(!here.matches(&one, bad), "{bad}");
        }
    }
}
