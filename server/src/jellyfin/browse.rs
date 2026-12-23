//! Libraries, lists of items, and everything a home screen is made of.

use std::collections::HashSet;

use axum::{
    Json,
    extract::{Path, State},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::{
    catalog::{self, Kind, MAX_ITEMS, Paging, Parent, Search, Sort},
    dto::{BaseItem, NameId, QueryResult, empty_page},
    id::ItemId,
    items::{self, Loader},
    query::Params,
};
use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult},
    models::ShowId,
    queries,
    state::AppState,
};

type Items = ApiResult<Json<QueryResult<BaseItem>>>;

/// An id in the path. Anything that is not one of Bopfin's cannot exist.
pub fn path_id(text: &str) -> ApiResult<ItemId> {
    text.parse().map_err(|_| ApiError::not_found("Item"))
}

/// Path parameters of routes that exist with and without a user id in front.
pub type ItemPath = Path<std::collections::HashMap<String, String>>;

pub fn item_in(path: &ItemPath) -> ApiResult<ItemId> {
    path_id(path.get("id").map_or("", String::as_str))
}

/// Runs a query for items on behalf of a user.
async fn with_loader<T: Send + 'static>(
    app: &AppState,
    user: &AuthUser,
    with_sources: bool,
    f: impl FnOnce(&Loader<'_>) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let (state, user_id) = (app.clone(), user.id());
    app.db.call(move |conn| f(&Loader { conn, jellyfin: &state.jellyfin, user_id, with_sources })).await
}

fn wants_sources(params: &Params) -> bool {
    params.includes("fields", "MediaSources") || params.includes("fields", "MediaStreams")
}

fn search(loader: &Loader<'_>, search: &Search) -> ApiResult<QueryResult<BaseItem>> {
    let page = catalog::find(loader.conn, loader.user_id, search)?;
    Ok(QueryResult {
        items: items::load(loader, &page.items)?,
        total_record_count: page.total,
        start_index: search.paging.start,
    })
}

// --- Parameters ---------------------------------------------------------------------

/// Rows of one table among ids of any kind.
fn rows(ids: Vec<ItemId>, pick: fn(ItemId) -> Option<i64>) -> Vec<i64> {
    ids.into_iter().filter_map(pick).collect()
}

fn artist_rows(params: &Params, name: &str) -> Option<Vec<i64>> {
    params.ids(name).map(|ids| rows(ids, |id| if let ItemId::Artist(id) = id { Some(id) } else { None }))
}

/// Everything in a request for items except what kinds of items it is about.
fn filters(loader: &Loader<'_>, params: &Params) -> ApiResult<Search> {
    let has_filter = |name: &str| params.includes("filters", name);
    let orders: Vec<bool> =
        params.list("sortorder", ',').map(|order| order.to_ascii_lowercase().starts_with("desc")).collect();
    let text = |name: &str| params.get(name).map(str::to_owned);
    Ok(Search {
        text: text("searchterm"),
        starts_with: text("namestartswith"),
        starts_at_or_after: text("namestartswithorgreater"),
        starts_before: text("namelessthan"),
        genres: genre_names(loader.conn, params)?,
        years: params.get("years").map(|_| params.list("years", ',').filter_map(|year| year.parse().ok()).collect()),
        favorite: params
            .flag("isfavorite")
            .or((has_filter("IsFavorite") || has_filter("IsFavoriteOrLikes")).then_some(true)),
        played: params
            .flag("isplayed")
            .or(has_filter("IsPlayed").then_some(true))
            .or(has_filter("IsUnplayed").then_some(false)),
        resumable: has_filter("IsResumable"),
        artists: artist_rows(params, "artistids"),
        album_artists: artist_rows(params, "albumartistids"),
        contributing_artists: artist_rows(params, "contributingartistids"),
        albums: params
            .ids("albumids")
            .map(|ids| rows(ids, |id| if let ItemId::Album(id) = id { Some(id) } else { None })),
        // The last direction applies to all the terms after it.
        sort: params
            .list("sortby", ',')
            .enumerate()
            .filter_map(|(at, name)| {
                let descending = orders.get(at).or(orders.last()).copied().unwrap_or(false);
                Some((Sort::parse(name)?, descending))
            })
            .collect(),
        paging: Paging::parse(params, MAX_ITEMS)?,
        ..Search::default()
    })
}

/// Genres by name or by id. Ids are hashes, so those need a look at the names there are.
fn genre_names(conn: &Connection, params: &Params) -> ApiResult<Option<Vec<String>>> {
    let mut names: Vec<String> = params.list("genres", '|').map(str::to_owned).collect();
    let Some(ids) = params.ids("genreids") else { return Ok((!names.is_empty()).then_some(names)) };
    names.extend(genres_with(conn, &ids)?);
    Ok(Some(names))
}

fn genres_with(conn: &Connection, ids: &[ItemId]) -> ApiResult<Vec<String>> {
    let all = catalog::genres(conn, None, true, true)?;
    Ok(all.into_iter().filter(|name| ids.contains(&ItemId::genre(name))).collect())
}

/// Whether a request is about something Bopfin knows nothing of, so that nothing matches.
fn is_hopeless(params: &Params) -> bool {
    ["personids", "studioids", "studios", "person", "tags"].iter().any(|name| params.get(name).is_some())
        || params.flag("ismissing") == Some(true)
        || params.includes("filters", "Dislikes")
}

/// The kinds of items a request asks for, out of those it would get otherwise.
fn chosen_kinds(params: &Params, default: &[Kind]) -> Vec<Kind> {
    let named = |name: &str| -> Vec<Kind> { params.list(name, ',').filter_map(Kind::parse).collect() };
    let mut kinds = if params.get("includeitemtypes").is_some() { named("includeitemtypes") } else { default.to_vec() };
    let excluded = named("excludeitemtypes");
    kinds.retain(|kind| !excluded.contains(kind));
    if params.get("mediatypes").is_some() {
        kinds.retain(|kind| params.includes("mediatypes", kind.media_type()));
    }
    if params.includes("filters", "IsFolder") {
        kinds.retain(|kind| kind.is_folder());
    }
    if params.includes("filters", "IsNotFolder") {
        kinds.retain(|kind| !kind.is_folder());
    }
    remove_repeats(&mut kinds);
    kinds
}

/// Every kind is searched once, or its items would come up twice.
fn remove_repeats(kinds: &mut Vec<Kind>) {
    let mut seen = HashSet::new();
    kinds.retain(|kind| seen.insert(*kind));
}

fn library_kind(conn: &Connection, library: i64) -> ApiResult<Option<String>> {
    Ok(conn.query_row("SELECT kind FROM libraries WHERE id = ?1", [library], |r| r.get(0)).optional()?)
}

/// Where to look for the children of an item, and what kinds of children it has.
fn scope(conn: &Connection, parent: ItemId, recursive: bool) -> ApiResult<(Parent, Vec<Kind>)> {
    Ok(match parent {
        ItemId::Library(id) => {
            let kinds = match (library_kind(conn, id)?.as_deref(), recursive) {
                (Some("movies"), _) => vec![Kind::Movie],
                (Some("tv"), false) => vec![Kind::Series],
                (Some("tv"), true) => vec![Kind::Series, Kind::Season, Kind::Episode],
                (Some("music"), false) => vec![Kind::Album],
                (Some("music"), true) => vec![Kind::Album, Kind::Track],
                _ => vec![],
            };
            (Parent::Library(id), kinds)
        }
        ItemId::Show(id) if recursive => (Parent::Show(id), vec![Kind::Season, Kind::Episode]),
        ItemId::Show(id) => (Parent::Show(id), vec![Kind::Season]),
        ItemId::Season { show_id, season_number } => (Parent::Season(show_id, season_number), vec![Kind::Episode]),
        ItemId::Artist(id) if recursive => (Parent::Artist(id), vec![Kind::Album, Kind::Track]),
        ItemId::Artist(id) => (Parent::Artist(id), vec![Kind::Album]),
        ItemId::Album(id) => (Parent::Album(id), vec![Kind::Track]),
        ItemId::Playlist(id) => (Parent::Playlist(id), vec![Kind::Track]),
        // Everything there is.
        ItemId::RootFolder | ItemId::Genre(_) => (Parent::Anywhere, Kind::ALL.to_vec()),
        _ => (Parent::Anywhere, vec![]),
    })
}

/// A parent that is not a library, for lists that can only be limited to one.
fn library_in(params: &Params) -> ApiResult<Option<i64>> {
    Ok(match params.id("parentid")? {
        None | Some(ItemId::RootFolder) => None,
        Some(ItemId::Library(id)) => Some(id),
        Some(_) => return Err(ApiError::bad_request("parentId is not a library")),
    })
}

fn library_parent(library: Option<i64>) -> Parent {
    library.map_or(Parent::Anywhere, Parent::Library)
}

// --- Items --------------------------------------------------------------------------

pub async fn views(State(app): State<AppState>) -> Items {
    let state = app.clone();
    let views = app.db.call(move |conn| items::views(conn, &state.jellyfin)).await?;
    Ok(Json(QueryResult::all(views)))
}

pub async fn list(user: AuthUser, State(app): State<AppState>, params: Params) -> Items {
    with_loader(&app, &user, wants_sources(&params), move |loader| list_items(loader, &params)).await.map(Json)
}

fn list_items(loader: &Loader<'_>, params: &Params) -> ApiResult<QueryResult<BaseItem>> {
    if is_hopeless(params) {
        return Ok(QueryResult::all(Vec::new()));
    }
    let mut wanted = filters(loader, params)?;
    if let Some(ids) = params.ids("ids") {
        return by_ids(loader, params, ids, &wanted);
    }
    let parent = params.id("parentid")?.unwrap_or(ItemId::RootFolder);
    let recursive = params.flag("recursive").unwrap_or(false);
    let is_plain = params.get("includeitemtypes").is_none() && wanted.text.is_none() && !recursive;
    if parent == ItemId::RootFolder && is_plain {
        return Ok(QueryResult::all(items::views(loader.conn, loader.jellyfin)?));
    }
    if let ItemId::Genre(_) = parent {
        wanted.genres = Some(genres_with(loader.conn, &[parent])?);
    }
    let (place, kinds) = scope(loader.conn, parent, recursive)?;
    wanted.parent = place;
    wanted.kinds = chosen_kinds(params, &kinds);
    search(loader, &wanted)
}

/// Items in exactly the order they were asked for.
fn by_ids(
    loader: &Loader<'_>,
    params: &Params,
    mut ids: Vec<ItemId>,
    wanted: &Search,
) -> ApiResult<QueryResult<BaseItem>> {
    let kinds = chosen_kinds(params, &Kind::ALL);
    let is_filtered = ["includeitemtypes", "excludeitemtypes", "mediatypes"].iter().any(|p| params.get(p).is_some());
    ids.retain(|id| !is_filtered || Kind::of(*id).is_some_and(|kind| kinds.contains(&kind)));
    ids.truncate(MAX_ITEMS);
    let found = items::load(loader, &ids)?;
    let total_record_count = found.len() as i64;
    Ok(QueryResult { items: wanted.paging.slice(found), total_record_count, start_index: wanted.paging.start })
}

pub async fn item(user: AuthUser, State(app): State<AppState>, path: ItemPath) -> ApiResult<Json<BaseItem>> {
    let id = item_in(&path)?;
    with_loader(&app, &user, true, move |loader| items::load_one(loader, id)).await.map(Json)
}

pub async fn root(user: AuthUser, State(app): State<AppState>) -> ApiResult<Json<BaseItem>> {
    with_loader(&app, &user, false, |loader| items::load_one(loader, ItemId::RootFolder)).await.map(Json)
}

/// The latest additions, as a bare list. New episodes and tracks appear as their show or
/// album, unless the client wants them one by one.
pub async fn latest(user: AuthUser, State(app): State<AppState>, params: Params) -> ApiResult<Json<Vec<BaseItem>>> {
    let find = move |loader: &Loader<'_>| {
        let library = library_in(&params)?;
        let kind = library.map(|id| library_kind(loader.conn, id)).transpose()?.flatten();
        let default: &[Kind] = match (library, kind.as_deref()) {
            (None, _) => &[Kind::Movie, Kind::Series, Kind::Album],
            (_, Some("movies")) => &[Kind::Movie],
            (_, Some("tv")) => &[Kind::Series],
            (_, Some("music")) => &[Kind::Album],
            _ => &[],
        };
        let mut kinds = chosen_kinds(&params, default);
        let is_grouped = params.flag("groupitems").unwrap_or(true);
        for kind in &mut kinds {
            *kind = match *kind {
                Kind::Episode | Kind::Season if is_grouped => Kind::Series,
                Kind::Series if !is_grouped => Kind::Episode,
                Kind::Track if is_grouped => Kind::Album,
                Kind::Album if !is_grouped => Kind::Track,
                kind => kind,
            };
        }
        remove_repeats(&mut kinds);
        let wanted = Search {
            kinds,
            parent: library_parent(library),
            sort: vec![(Sort::LastContent, true)],
            paging: Paging::parse(&params, 20)?,
            ..filters(loader, &params)?
        };
        Ok(search(loader, &wanted)?.items)
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

/// Films and episodes that were started and not finished, the latest first.
pub async fn resume(user: AuthUser, State(app): State<AppState>, params: Params) -> Items {
    let find = move |loader: &Loader<'_>| {
        let (parent, _) = scope(loader.conn, params.id("parentid")?.unwrap_or_default(), true)?;
        let mut kinds = chosen_kinds(&params, &[Kind::Movie, Kind::Episode]);
        kinds.retain(|kind| matches!(kind, Kind::Movie | Kind::Episode));
        let wanted = Search {
            kinds,
            parent,
            resumable: true,
            sort: vec![(Sort::DatePlayed, true)],
            ..filters(loader, &params)?
        };
        search(loader, &wanted)
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

pub async fn similar(user: AuthUser, State(app): State<AppState>, path: ItemPath, params: Params) -> Items {
    let id = item_in(&path)?;
    let limit = i64::try_from(Paging::parse(&params, 12)?.limit.min(100))?;
    let find = move |loader: &Loader<'_>| {
        let ids = match id {
            ItemId::Movie(id) => queries::id_list(loader.conn, queries::SIMILAR_MOVIES, (id, limit))?,
            _ => Vec::new(),
        };
        let ids: Vec<ItemId> = ids.into_iter().map(ItemId::Movie).collect();
        Ok(QueryResult::all(items::load(loader, &ids)?))
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

/// Libraries above an item, for clients that show where they are.
pub async fn ancestors(user: AuthUser, State(app): State<AppState>, path: ItemPath) -> ApiResult<Json<Vec<BaseItem>>> {
    let id = item_in(&path)?;
    let find = move |loader: &Loader<'_>| {
        let mut found: Vec<BaseItem> = Vec::new();
        let mut next = items::load_one(loader, id)?.parent_id;
        // Never more than an episode has: season, show, library and root.
        while let Some(parent) = next.filter(|_| found.len() < 4) {
            let item = items::load_one(loader, parent)?;
            next = item.parent_id;
            found.push(item);
        }
        Ok(found)
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

// --- Shows --------------------------------------------------------------------------

/// For each show that was started, the episode to go on with.
pub async fn next_up(user: AuthUser, State(app): State<AppState>, params: Params) -> Items {
    let find = move |loader: &Loader<'_>| {
        let (conn, user_id) = (loader.conn, loader.user_id);
        let show = match params.id("seriesid")? {
            None => None,
            Some(ItemId::Show(id)) => Some(id),
            Some(_) => return Err(ApiError::not_found("Show")),
        };
        let library = if show.is_some() { None } else { library_in(&params)? };
        let with_started = params.flag("enableresumable").unwrap_or(true);
        // In the right order, but films are among them.
        let candidates = queries::id_list(conn, queries::CONTINUE_WATCHING, (user_id, i64::MAX))?;
        let eligible: HashSet<i64> = queries::id_list(
            conn,
            "SELECT m.id FROM media_items m
             WHERE m.kind = 'episode' AND m.id IN (SELECT value FROM json_each(?2))
                 AND (?3 IS NULL OR m.show_id = ?3) AND (?4 IS NULL OR m.library_id = ?4)
                 AND (?5 OR NOT EXISTS (SELECT 1 FROM media_progress p WHERE p.user_id = ?1 AND p.media_id = m.id
                                            AND p.completed = 0 AND p.position_sec > 0))",
            params![user_id, serde_json::to_string(&candidates)?, show, library, with_started],
        )?
        .into_iter()
        .collect();
        let mut ids: Vec<i64> = candidates.into_iter().filter(|id| eligible.contains(id)).collect();
        if let (Some(show), true) = (show, ids.is_empty()) {
            // Asked about one show, the answer is where to begin with it. Specials come last.
            ids = queries::id_list(
                conn,
                "SELECT m.id FROM media_items m WHERE m.show_id = ?2
                     AND NOT EXISTS (SELECT 1 FROM media_progress p WHERE p.user_id = ?1 AND p.media_id = m.id)
                 ORDER BY coalesce(m.season_number, 0) = 0, m.season_number, m.episode_number, m.id LIMIT 1",
                (user_id, show),
            )?;
        }
        page_of_ids(loader, &params, ids.into_iter().map(ItemId::Episode).collect())
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

/// The part of a list that a request asks for. Only that is loaded.
fn page_of_ids(loader: &Loader<'_>, params: &Params, ids: Vec<ItemId>) -> ApiResult<QueryResult<BaseItem>> {
    let paging = Paging::parse(params, MAX_ITEMS)?;
    let total_record_count = i64::try_from(ids.len())?;
    let items = items::load(loader, &paging.slice(ids))?;
    Ok(QueryResult { items, total_record_count, start_index: paging.start })
}

fn require_show(loader: &Loader<'_>, id: ItemId) -> ApiResult<ShowId> {
    match (id, items::load(loader, &[id])?.is_empty()) {
        (ItemId::Show(show), false) => Ok(ShowId(show)),
        _ => Err(ApiError::not_found("Show")),
    }
}

pub async fn seasons(user: AuthUser, State(app): State<AppState>, path: ItemPath, params: Params) -> Items {
    let id = item_in(&path)?;
    let find = move |loader: &Loader<'_>| {
        let show = require_show(loader, id)?;
        let wanted = Search {
            kinds: vec![Kind::Season],
            parent: Parent::Show(show.0),
            sort: vec![(Sort::Index, false)],
            ..Search::default()
        };
        let mut found = search(loader, &wanted)?;
        if let Some(is_special) = params.flag("isspecialseason") {
            found.items.retain(|season| (season.index_number == Some(0)) == is_special);
            found.total_record_count = found.items.len() as i64;
        }
        Ok(found)
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

pub async fn episodes(user: AuthUser, State(app): State<AppState>, path: ItemPath, params: Params) -> Items {
    let id = item_in(&path)?;
    let with_sources = wants_sources(&params);
    let find = move |loader: &Loader<'_>| {
        let show = require_show(loader, id)?;
        let season = match params.id("seasonid")? {
            Some(ItemId::Season { show_id, season_number }) if show_id == show.0 => Some(season_number),
            Some(_) => return Err(ApiError::not_found("Season")),
            None => params.number("season")?,
        };
        let mut ids: Vec<ItemId> =
            items::playable(loader.conn, season.map_or(id, |n| ItemId::Season { show_id: show.0, season_number: n }))
                .or_else(|err| if err.status == 404 { Ok(Vec::new()) } else { Err(err) })?;
        let position = |ids: &[ItemId], id: Option<ItemId>| id.map(|id| ids.iter().position(|other| *other == id));
        // The episodes before and after one, for the buttons of a player.
        if let Some(at) = position(&ids, params.id("adjacentto")?) {
            ids = at.map_or_else(Vec::new, |at| ids[at.saturating_sub(1)..ids.len().min(at + 2)].to_vec());
        }
        if let Some(at) = position(&ids, params.id("startitemid")?) {
            ids = at.map_or_else(Vec::new, |at| ids.split_off(at));
        }
        page_of_ids(loader, &params, ids)
    };
    with_loader(&app, &user, with_sources, find).await.map(Json)
}

// --- Music --------------------------------------------------------------------------

pub async fn artists(user: AuthUser, State(app): State<AppState>, params: Params) -> Items {
    list_artists(user, app, params, false).await
}

pub async fn album_artists(user: AuthUser, State(app): State<AppState>, params: Params) -> Items {
    list_artists(user, app, params, true).await
}

async fn list_artists(user: AuthUser, app: AppState, params: Params, only_album_artists: bool) -> Items {
    let find = move |loader: &Loader<'_>| {
        if is_hopeless(&params) {
            return Ok(QueryResult::all(Vec::new()));
        }
        let wanted = Search {
            kinds: vec![Kind::Artist],
            parent: library_parent(library_in(&params)?),
            only_album_artists,
            ..filters(loader, &params)?
        };
        search(loader, &wanted)
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

pub async fn artist(
    user: AuthUser,
    State(app): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<BaseItem>> {
    let find = move |loader: &Loader<'_>| {
        if let Ok(id @ ItemId::Artist(_)) = name.parse() {
            return items::load_one(loader, id);
        }
        let sql = "SELECT id FROM artists WHERE name = ?1 COLLATE NOCASE ORDER BY id LIMIT 1";
        let id = queries::id_list(loader.conn, sql, [&name])?.pop().ok_or_else(|| ApiError::not_found("Artist"))?;
        items::load_one(loader, ItemId::Artist(id))
    };
    with_loader(&app, &user, false, find).await.map(Json)
}

pub async fn playlist_items(user: AuthUser, State(app): State<AppState>, path: ItemPath, params: Params) -> Items {
    let ItemId::Playlist(id) = item_in(&path)? else { return Err(ApiError::not_found("Playlist")) };
    let with_sources = wants_sources(&params);
    let find = move |loader: &Loader<'_>| {
        queries::require_playlist(loader.conn, loader.user_id, crate::models::Id(id))?;
        let wanted = Search { kinds: vec![Kind::Track], parent: Parent::Playlist(id), ..filters(loader, &params)? };
        let mut found = search(loader, &wanted)?;
        // A track is in a playlist only once, so its own id tells entries apart.
        for item in &mut found.items {
            item.playlist_item_id = Some(item.id);
        }
        Ok(found)
    };
    with_loader(&app, &user, with_sources, find).await.map(Json)
}

// --- Genres and filters -------------------------------------------------------------

/// Which genres a request is about: those of music, and those of films and shows.
fn genre_scope(conn: &Connection, params: &Params) -> ApiResult<(Option<i64>, bool, bool)> {
    let library = library_in(params)?;
    let is_music = |kind: &Kind| matches!(kind, Kind::Track | Kind::Album | Kind::Artist);
    let kinds = chosen_kinds(params, &Kind::ALL);
    let library_kind = library.map(|id| library_kind(conn, id)).transpose()?.flatten();
    Ok(match library_kind.as_deref() {
        Some("music") => (library, true, false),
        Some(_) => (library, false, true),
        None => (library, kinds.iter().any(is_music), kinds.iter().any(|kind| !is_music(kind))),
    })
}

fn page_of(names: Vec<String>, app: &AppState, params: &Params, music: bool) -> ApiResult<QueryResult<BaseItem>> {
    let text = params.get("searchterm").map(str::to_lowercase);
    let names: Vec<String> =
        names.into_iter().filter(|name| text.as_ref().is_none_or(|text| name.to_lowercase().contains(text))).collect();
    let paging = Paging::parse(params, MAX_ITEMS)?;
    let total_record_count = names.len() as i64;
    let items = items::genre_items(&app.jellyfin, paging.slice(names), music);
    Ok(QueryResult { items, total_record_count, start_index: paging.start })
}

pub async fn genres(State(app): State<AppState>, params: Params) -> Items {
    let state = app.clone();
    let find = move |conn: &mut Connection| {
        let (library, music, video) = genre_scope(conn, &params)?;
        page_of(catalog::genres(conn, library, music, video)?, &state, &params, music && !video)
    };
    app.db.call(find).await.map(Json)
}

pub async fn music_genres(State(app): State<AppState>, params: Params) -> Items {
    let state = app.clone();
    let find = move |conn: &mut Connection| {
        page_of(catalog::genres(conn, library_in(&params)?, true, false)?, &state, &params, true)
    };
    app.db.call(find).await.map(Json)
}

pub async fn filter_values(State(app): State<AppState>, params: Params) -> ApiResult<Json<Value>> {
    let find = move |conn: &mut Connection| {
        let (library, music, video) = genre_scope(conn, &params)?;
        Ok(Json(json!({
            "Genres": catalog::genres(conn, library, music, video)?,
            "Tags": [],
            "OfficialRatings": [],
            "Years": catalog::years(conn, library)?,
        })))
    };
    app.db.call(find).await
}

pub async fn filter_items(State(app): State<AppState>, params: Params) -> ApiResult<Json<Value>> {
    let find = move |conn: &mut Connection| {
        let (library, music, video) = genre_scope(conn, &params)?;
        let genres = catalog::genres(conn, library, music, video)?;
        Ok(Json(json!({ "Genres": genres.into_iter().map(NameId::genre).collect::<Vec<_>>(), "Tags": [] })))
    };
    app.db.call(find).await
}

// --- Search -------------------------------------------------------------------------

pub async fn search_hints(user: AuthUser, State(app): State<AppState>, params: Params) -> ApiResult<Json<Value>> {
    let find = move |loader: &Loader<'_>| {
        if params.get("searchterm").is_none() || is_hopeless(&params) {
            return Ok(QueryResult::all(Vec::new()));
        }
        let default =
            [Kind::Movie, Kind::Series, Kind::Episode, Kind::Artist, Kind::Album, Kind::Track, Kind::Playlist];
        let parent = library_parent(library_in(&params)?);
        search(loader, &Search { kinds: chosen_kinds(&params, &default), parent, ..filters(loader, &params)? })
    };
    let found = with_loader(&app, &user, false, find).await?;
    let hints: Vec<Value> = found.items.iter().map(hint).collect();
    Ok(Json(json!({ "SearchHints": hints, "TotalRecordCount": found.total_record_count })))
}

fn hint(item: &BaseItem) -> Value {
    json!({
        "ItemId": item.id,
        "Id": item.id,
        "Name": item.name,
        "Type": item.r#type,
        "MediaType": item.media_type,
        "IsFolder": item.is_folder,
        "IndexNumber": item.index_number,
        "ParentIndexNumber": item.parent_index_number,
        "ProductionYear": item.production_year,
        "RunTimeTicks": item.run_time_ticks,
        "PrimaryImageTag": item.image_tags.get("Primary"),
        "PrimaryImageAspectRatio": item.primary_image_aspect_ratio,
        "ThumbImageTag": item.image_tags.get("Thumb"),
        "ThumbImageItemId": item.image_tags.get("Thumb").map(|_| item.id),
        "BackdropImageTag": item.backdrop_image_tags.first(),
        "BackdropImageItemId": item.backdrop_image_tags.first().map(|_| item.id),
        "Series": item.series_name,
        "Album": item.album,
        "AlbumId": item.album_id,
        "AlbumArtist": item.album_artist,
        "Artists": item.artists.as_deref().unwrap_or_default(),
    })
}

pub async fn counts(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let count = |conn: &mut Connection| {
        let sql = "SELECT (SELECT count(*) FROM media_items WHERE kind = 'movie'), (SELECT count(*) FROM shows),
                 (SELECT count(*) FROM media_items WHERE kind = 'episode'), (SELECT count(*) FROM artists),
                 (SELECT count(*) FROM tracks), (SELECT count(*) FROM albums)";
        let counts: [i64; 6] =
            conn.query_row(sql, [], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?]))?;
        let [movies, shows, episodes, artists, songs, albums] = counts;
        Ok(Json(json!({
            "MovieCount": movies, "SeriesCount": shows, "EpisodeCount": episodes, "ArtistCount": artists,
            "SongCount": songs, "AlbumCount": albums, "ProgramCount": 0, "TrailerCount": 0, "MusicVideoCount": 0,
            "BoxSetCount": 0, "BookCount": 0, "ItemCount": counts.iter().sum::<i64>(),
        })))
    };
    app.db.call(count).await
}

/// For lists below an item that are always empty: 404 if there is no such item, though.
pub async fn nothing_below(user: AuthUser, State(app): State<AppState>, path: ItemPath) -> ApiResult<Json<Value>> {
    let id = item_in(&path)?;
    with_loader(&app, &user, false, move |loader| items::load_one(loader, id)).await?;
    Ok(Json(empty_page()))
}
