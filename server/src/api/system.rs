//! Status, setup, sessions, users and settings.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

use super::{
    extract::{Body, Params, PathId, RawBody},
    libraries::{NewLibrary, insert_library},
};
use crate::{
    artwork,
    auth::{self, Admin, AuthUser, ClientIp},
    db::write_tx,
    error::{ApiError, ApiResult},
    models::{Id, User},
    scanner,
    settings::{BackgroundPreset, PublicSettings, Settings, SettingsPatch},
    state::AppState,
    streaming, supporter,
    web::IMMUTABLE,
};

/// Uploaded backdrops are full-screen photos, not posters: 8 MiB is plenty.
pub const MAX_BACKDROP_BYTES: usize = 8 * 1024 * 1024;

/// Setup is open to anyone, so once completed it stays closed, even without any users left.
fn is_initialized(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM settings WHERE key = 'initialized' AND value = '1')
             OR EXISTS (SELECT 1 FROM users)",
    )?
    .query_row([], |r| r.get(0))
}

#[derive(Serialize)]
struct Counts {
    movies: i64,
    shows: i64,
    episodes: i64,
    tracks: i64,
    albums: i64,
    artists: i64,
    libraries: i64,
}

pub async fn status(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let (initialized, counts) = app
        .db
        .call(|conn| {
            let counts = conn
                .prepare_cached(
                    "SELECT (SELECT count(*) FROM media_items WHERE kind = 'movie'), (SELECT count(*) FROM shows),
                         (SELECT count(*) FROM media_items WHERE kind = 'episode'), (SELECT count(*) FROM tracks),
                         (SELECT count(*) FROM albums), (SELECT count(*) FROM artists), (SELECT count(*) FROM libraries)",
                )?
                .query_row([], |r| {
                    Ok(Counts {
                        movies: r.get(0)?,
                        shows: r.get(1)?,
                        episodes: r.get(2)?,
                        tracks: r.get(3)?,
                        albums: r.get(4)?,
                        artists: r.get(5)?,
                        libraries: r.get(6)?,
                    })
                })?;
            Ok((is_initialized(conn)?, counts))
        })
        .await?;
    let (server_name, background_preset, background_url, supporter_tier) = {
        let settings = app.settings.read();
        let tier = settings.supporter.as_ref().map(|s| s.tier);
        (settings.server_name.clone(), settings.background_preset, settings.background_url(), tier)
    };
    Ok(Json(json!({
        "initialized": initialized,
        "version": crate::VERSION,
        "server_name": server_name,
        "background_preset": background_preset,
        "background_url": background_url,
        "hw_accel": app.known_hw_accel().as_str(),
        "ffmpeg_available": app.ffmpeg.available,
        // Only the tier: who supported is for administrators to see.
        "supporter_tier": supporter_tier,
        "counts": counts,
    })))
}

/// `{ user, token }` plus the session cookie.
fn signed_in(status: StatusCode, user: &User, token: &str, headers: &HeaderMap) -> Response {
    (status, auth::session_cookies(token, headers), Json(json!({ "user": user, "token": token }))).into_response()
}

#[derive(Deserialize)]
pub struct SetupRequest {
    username: String,
    password: String,
    server_name: Option<String>,
    #[serde(default)]
    libraries: Vec<NewLibrary>,
}

pub async fn setup(
    State(app): State<AppState>,
    headers: HeaderMap,
    Body(request): Body<SetupRequest>,
) -> ApiResult<Response> {
    let done = || ApiError::conflict("already_initialized", "This server has already been set up");
    if app.db.call(|conn| Ok(is_initialized(conn)?)).await? {
        return Err(done());
    }
    let username = auth::validate_credentials(&request.username, &request.password)?;
    let mut settings = app.settings.read().clone();
    if let Some(name) = request.server_name.as_deref().filter(|n| !n.trim().is_empty()) {
        settings.set_server_name(name)?;
    }
    let hash = auth::hash_password(&app, request.password).await?;
    let saved = settings.clone();
    let has_libraries = !request.libraries.is_empty();
    let (user, token) = app
        .db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            // Checked again under the write lock: only one request can win.
            if is_initialized(&tx)? {
                return Err(done());
            }
            let user = auth::insert_user(&tx, &username, &hash, "admin")?;
            tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('initialized', '1')", [])?;
            for library in &request.libraries {
                insert_library(&tx, library)?;
            }
            saved.save(&tx)?;
            let token = auth::create_session(&tx, user.id.0)?;
            tx.commit()?;
            Ok((user, token))
        })
        .await?;
    *app.settings.write() = settings;
    if has_libraries {
        scanner::start(&app, None);
    }
    Ok(signed_in(StatusCode::CREATED, &user, &token, &headers))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    username: String,
    password: String,
}

pub async fn login(
    State(app): State<AppState>,
    ClientIp(client): ClientIp,
    headers: HeaderMap,
    Body(request): Body<LoginRequest>,
) -> ApiResult<Response> {
    app.login_limiter.attempt(client, &request.username)?;
    let username = request.username.trim().to_owned();
    let found = app
        .db
        .call(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT id, username, role, created_at, password_hash FROM users WHERE username = ?1",
                    [username],
                    |r| Ok((auth::user_from_row(r)?, r.get::<_, String>(4)?)),
                )
                .optional()?)
        })
        .await?;
    let (user, hash) = found.unzip();
    let valid = auth::verify_password(&app, request.password, hash).await?;
    let Some(user) = user.filter(|_| valid) else {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid_credentials", "Wrong username or password"));
    };
    app.login_limiter.succeeded(client, &request.username);
    let id = user.id.0;
    let token = app.db.call(move |conn| Ok(auth::create_session(conn, id)?)).await?;
    Ok(signed_in(StatusCode::OK, &user, &token, &headers))
}

pub async fn logout(State(app): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let tokens = auth::tokens_from_headers(&headers);
    app.db.call(move |conn| Ok(tokens.iter().try_for_each(|token| auth::delete_session(conn, token))?)).await?;
    Ok((StatusCode::NO_CONTENT, auth::session_cookies("", &headers)).into_response())
}

pub async fn me(AuthUser(user): AuthUser) -> Json<Value> {
    Json(json!({ "user": user }))
}

pub async fn list_users(_: Admin, State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let users: Vec<User> = app
        .db
        .call(|conn| {
            let mut stmt = conn.prepare_cached("SELECT id, username, role, created_at FROM users ORDER BY id")?;
            Ok(stmt.query_map([], auth::user_from_row)?.collect::<Result<_, _>>()?)
        })
        .await?;
    Ok(Json(json!({ "users": users })))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    Admin,
    #[default]
    Member,
}

#[derive(Deserialize)]
pub struct NewUser {
    username: String,
    password: String,
    #[serde(default)]
    role: Role,
}

pub async fn create_user(
    _: Admin,
    State(app): State<AppState>,
    Body(request): Body<NewUser>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let username = auth::validate_credentials(&request.username, &request.password)?;
    let hash = auth::hash_password(&app, request.password).await?;
    let role = match request.role {
        Role::Admin => "admin",
        Role::Member => "member",
    };
    let user = app.db.call(move |conn| auth::insert_user(conn, &username, &hash, role)).await?;
    Ok((StatusCode::CREATED, Json(json!({ "user": user }))))
}

pub async fn delete_user(
    Admin(admin): Admin,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
) -> ApiResult<StatusCode> {
    if admin.id == id {
        return Err(ApiError::conflict("cannot_delete_self", "You cannot delete your own account"));
    }
    app.db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            // Checked again under the write lock: two administrators may be deleting each
            // other, and then the second request comes from an account that is gone.
            let is_admin = "SELECT EXISTS (SELECT 1 FROM users WHERE id = ?1 AND role = 'admin')";
            if !tx.query_row(is_admin, [admin.id], |r| r.get(0))? {
                return Err(ApiError::conflict("not_admin", "You are no longer an administrator"));
            }
            let admin_left = "SELECT EXISTS (SELECT 1 FROM users WHERE id != ?1 AND role = 'admin')";
            if !tx.query_row(admin_left, [id], |r| r.get(0))? {
                return Err(ApiError::conflict("last_admin", "The last administrator cannot be deleted"));
            }
            if tx.execute("DELETE FROM users WHERE id = ?1", [id])? == 0 {
                return Err(ApiError::not_found("User"));
            }
            tx.commit()?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

pub async fn get_settings(_: Admin, State(app): State<AppState>) -> Json<PublicSettings> {
    Json(app.settings.read().public())
}

/// Changes the stored settings under the write lock and publishes the result. An uploaded
/// backdrop that is no longer used afterwards is removed right away.
async fn change_settings(
    app: &AppState,
    change: impl FnOnce(&Connection, &mut Settings) -> ApiResult<()> + Send + 'static,
) -> ApiResult<Settings> {
    let app = app.clone();
    app.db
        .clone()
        .call(move |conn| {
            let tx = write_tx(conn)?;
            let mut settings = Settings::load(&tx)?;
            let old_backdrop = settings.background_hash.clone();
            change(&tx, &mut settings)?;
            settings.verify_supporter(&app.config.supporter_pubkey);
            settings.save(&tx)?;
            {
                // Held across the commit: concurrent updates are published in the order in
                // which they are stored, and nothing is published that failed to be stored.
                let mut published = app.settings.write();
                tx.commit()?;
                *published = settings.clone();
            }
            if let Some(old) = old_backdrop.filter(|old| settings.background_hash.as_ref() != Some(old))
                && let Err(err) = app.artwork.release(conn, &old)
            {
                // A later scan collects it.
                tracing::warn!("cannot remove the previous backdrop: {err}");
            }
            Ok(settings)
        })
        .await
}

pub async fn update_settings(
    _: Admin,
    State(app): State<AppState>,
    Body(patch): Body<SettingsPatch>,
) -> ApiResult<Json<PublicSettings>> {
    let settings = change_settings(&app, move |tx, settings| {
        let old_key = settings.tmdb_api_key.clone();
        settings.apply(patch)?;
        if settings.tmdb_api_key.is_some() && settings.tmdb_api_key != old_key {
            // Items that were looked up in vain get another chance.
            tx.execute_batch(
                "UPDATE media_items SET tmdb_id = NULL WHERE tmdb_id = 0;
                 UPDATE shows SET tmdb_id = NULL WHERE tmdb_id = 0;",
            )?;
        }
        Ok(())
    })
    .await?;
    Ok(Json(settings.public()))
}

#[derive(Deserialize)]
pub struct SupporterRequest {
    key: String,
}

/// Verifies a Supporter Key offline and keeps it. It unlocks nothing: it only says thanks.
pub async fn activate_supporter(
    _: Admin,
    State(app): State<AppState>,
    Body(request): Body<SupporterRequest>,
) -> ApiResult<Json<Value>> {
    let verified = supporter::verify(&request.key, &app.config.supporter_pubkey)
        .map_err(|err| ApiError::new(StatusCode::BAD_REQUEST, "invalid_supporter_key", err.to_string()))?;
    let settings = change_settings(&app, move |_, settings| {
        settings.supporter_key = Some(verified.key);
        Ok(())
    })
    .await?;
    Ok(Json(json!({ "supporter": settings.supporter })))
}

pub async fn remove_supporter(_: Admin, State(app): State<AppState>) -> ApiResult<StatusCode> {
    change_settings(&app, |_, settings| {
        settings.supporter_key = None;
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stores a JPEG, PNG or WebP image and makes it the server's background.
pub async fn upload_backdrop(_: Admin, State(app): State<AppState>, RawBody(data): RawBody) -> ApiResult<Json<Value>> {
    if artwork::sniff(&data).is_none() {
        return Err(invalid_backdrop());
    }
    let store = app.artwork.clone();
    let settings = change_settings(&app, move |tx, settings| {
        // Written under the write lock, so that a garbage collection cannot remove an
        // identical image that is on disk already before this refers to it.
        let art = store.store(&data)?.ok_or_else(invalid_backdrop)?;
        // Recorded like any other artwork, so that it is collected once nothing refers to it.
        art.record(tx)?;
        settings.background_hash = Some(art.hash);
        settings.background_preset = BackgroundPreset::Custom;
        Ok(())
    })
    .await?;
    Ok(Json(json!({
        "background_preset": settings.background_preset,
        "background_url": settings.background_url(),
        "custom_background_url": settings.custom_background_url(),
    })))
}

fn invalid_backdrop() -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, "invalid_image", "The backdrop must be a JPEG, PNG or WebP image")
}

/// Removes the uploaded image. Only when it was the chosen background does that fall back
/// to the default; a chosen preset stays.
pub async fn delete_backdrop(_: Admin, State(app): State<AppState>) -> ApiResult<StatusCode> {
    change_settings(&app, |_, settings| {
        settings.remove_backdrop();
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct BackdropQuery {
    v: Option<String>,
}

/// The uploaded backdrop while it is the chosen background, for everybody who may see the
/// login page.
pub async fn backdrop(
    State(app): State<AppState>,
    Params(query): Params<BackdropQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let hash = {
        let settings = app.settings.read();
        settings.background_url().and(settings.background_hash.clone())
    };
    let cache = if query.v.is_some() && query.v == hash { IMMUTABLE } else { "no-cache" };
    send_backdrop(&app, hash, cache, &headers).await
}

/// The uploaded backdrop whichever background is chosen, for the settings page.
pub async fn custom_backdrop(
    _: Admin,
    State(app): State<AppState>,
    Params(query): Params<BackdropQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let hash = app.settings.read().background_hash.clone();
    let cache = if query.v.is_some() && query.v == hash { PRIVATE_IMMUTABLE } else { "private, no-cache" };
    send_backdrop(&app, hash, cache, &headers).await
}

const PRIVATE_IMMUTABLE: &str = "private, max-age=31536000, immutable";
/// An uploaded image is only ever shown as an image: never sniffed as, or run as, anything else.
const BACKDROP_HEADERS: [(header::HeaderName, &str); 3] = [
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin"),
    (header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'"),
];

/// Streams an image from the artwork store; only its first bytes are read up front, to
/// tell its type.
async fn send_backdrop(
    app: &AppState,
    hash: Option<String>,
    cache: &'static str,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let missing = || ApiError::not_found("Backdrop");
    let hash = hash.ok_or_else(missing)?;
    let mut file = tokio::fs::File::open(app.artwork.path(&hash)).await.map_err(|_| missing())?;
    let mut head = Vec::with_capacity(12);
    (&mut file).take(12).read_to_end(&mut head).await?;
    let mime = artwork::sniff(&head).ok_or_else(missing)?;
    let mut response = streaming::serve_open(file, mime, cache, Some(format!("\"{hash}\"")), headers).await?;
    for (name, value) in BACKDROP_HEADERS {
        response.headers_mut().insert(name, HeaderValue::from_static(value));
    }
    Ok(response)
}
