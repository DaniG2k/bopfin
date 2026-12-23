//! Signing in and out, users and sessions.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    auth::{Client, Credentials, is_user, other_user},
    dto::date,
    id::ItemId,
    query::Body,
};
use crate::{
    auth::{self, AuthUser, ClientIp, SignIn},
    db,
    error::{ApiError, ApiResult, OrNotFound},
    models::User,
    state::AppState,
};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Login {
    username: String,
    pw: Option<String>,
}

pub async fn authenticate_by_name(
    State(app): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Body(login): Body<Login>,
) -> ApiResult<Json<Value>> {
    let (user, token) = auth::sign_in(&app, ip, &login.username, login.pw.unwrap_or_default()).await?;
    let session = session(&app, &user, &SignIn::of_token(&token), &Client::from_headers(&headers));
    Ok(Json(json!({
        "User": user_dto(&app, &user),
        "SessionInfo": session,
        "AccessToken": token,
        "ServerId": app.jellyfin.server_id,
    })))
}

pub async fn logout(
    State(app): State<AppState>,
    Extension(credentials): Extension<Credentials>,
) -> ApiResult<StatusCode> {
    app.db.call(move |conn| Ok(auth::delete_session(conn, &credentials.token)?)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Meant for a list of accounts on the sign-in screen, which would tell strangers whose
/// password to guess. Clients then ask for a username.
pub async fn public_users() -> Json<Value> {
    Json(json!([]))
}

pub async fn me(State(app): State<AppState>, AuthUser(user): AuthUser) -> Json<Value> {
    Json(user_dto(&app, &user))
}

pub async fn list(State(app): State<AppState>, AuthUser(user): AuthUser) -> ApiResult<Json<Value>> {
    let users = if user.role == "admin" {
        let all = |conn: &mut rusqlite::Connection| {
            let mut stmt = conn.prepare_cached("SELECT id, username, role, created_at FROM users ORDER BY id")?;
            Ok(stmt.query_map([], auth::user_from_row)?.collect::<Result<Vec<_>, _>>()?)
        };
        app.db.call(all).await?
    } else {
        vec![user]
    };
    Ok(Json(users.iter().map(|user| user_dto(&app, user)).collect()))
}

/// Users can look at themselves, administrators at everybody.
pub async fn show(
    State(app): State<AppState>,
    AuthUser(caller): AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if is_user(&id, &caller) {
        return Ok(Json(user_dto(&app, &caller)));
    }
    if caller.role != "admin" {
        return Err(other_user());
    }
    let Ok(ItemId::User(id)) = id.parse() else { return Err(ApiError::not_found("User")) };
    let find = move |conn: &mut rusqlite::Connection| {
        conn.query_row("SELECT id, username, role, created_at FROM users WHERE id = ?1", [id], auth::user_from_row)
            .or_not_found("User")
    };
    let user = app.db.call(find).await?;
    Ok(Json(user_dto(&app, &user)))
}

/// Only the caller's own session: other ones are nobody's business, and cannot be controlled.
pub async fn sessions(
    State(app): State<AppState>,
    AuthUser(user): AuthUser,
    Extension(sign_in): Extension<SignIn>,
    Extension(client): Extension<Client>,
) -> Json<Value> {
    Json(json!([session(&app, &user, &sign_in, &client)]))
}

/// Everything Kotlin and Swift clients insist on is there, even if it means nothing here.
fn user_dto(app: &AppState, user: &User) -> Value {
    json!({
        "Name": user.username,
        "ServerId": app.jellyfin.server_id,
        "Id": ItemId::User(user.id.0),
        "HasPassword": true,
        "HasConfiguredPassword": true,
        "HasConfiguredEasyPassword": false,
        "EnableAutoLogin": false,
        "Configuration": {
            "PlayDefaultAudioTrack": true,
            "SubtitleLanguagePreference": "",
            "DisplayMissingEpisodes": false,
            "GroupedFolders": [],
            "SubtitleMode": "Default",
            "DisplayCollectionsView": false,
            "EnableLocalPassword": false,
            "OrderedViews": [],
            "LatestItemsExcludes": [],
            "MyMediaExcludes": [],
            "HidePlayedInLatest": true,
            "RememberAudioSelections": true,
            "RememberSubtitleSelections": true,
            "EnableNextEpisodeAutoPlay": true,
        },
        "Policy": policy(app, user.role == "admin"),
    })
}

/// Nothing on this server can be managed with Jellyfin's API, whoever asks.
fn policy(app: &AppState, is_admin: bool) -> Value {
    let refused = [
        "IsDisabled",
        "EnableCollectionManagement",
        "EnableSubtitleManagement",
        "EnableLyricManagement",
        "EnableContentDeletion",
        "EnableRemoteControlOfOtherUsers",
        "EnableSharedDeviceControl",
        "EnableLiveTvManagement",
        "EnableLiveTvAccess",
        "EnablePublicSharing",
        "ForceRemoteSourceTranscoding",
        "EnableSyncTranscoding",
        "EnableMediaConversion",
        "EnableAllChannels",
    ];
    let empty = [
        "EnableContentDeletionFromFolders",
        "EnabledDevices",
        "EnabledChannels",
        "EnabledFolders",
        "BlockedTags",
        "AllowedTags",
        "AccessSchedules",
        "BlockUnratedItems",
        "BlockedMediaFolders",
        "BlockedChannels",
    ];
    let mut policy = json!({
        "IsAdministrator": is_admin,
        "IsHidden": true,
        "EnableUserPreferenceAccess": true,
        "EnableRemoteAccess": true,
        "EnableMediaPlayback": true,
        "EnableAudioPlaybackTranscoding": app.ffmpeg.available,
        "EnableVideoPlaybackTranscoding": app.ffmpeg.available,
        "EnablePlaybackRemuxing": app.ffmpeg.available,
        "EnableContentDownloading": true,
        "EnableAllDevices": true,
        "EnableAllFolders": true,
        "InvalidLoginAttemptCount": 0,
        "LoginAttemptsBeforeLockout": -1,
        "MaxActiveSessions": 0,
        "RemoteClientBitrateLimit": 0,
        "AuthenticationProviderId": "Jellyfin.Server.Implementations.Users.DefaultAuthenticationProvider",
        "PasswordResetProviderId": "Jellyfin.Server.Implementations.Users.DefaultPasswordResetProvider",
        "SyncPlayAccess": "None",
    });
    for (names, value) in [(&refused[..], json!(false)), (&empty[..], json!([]))] {
        for name in names {
            policy[*name] = value.clone();
        }
    }
    policy
}

fn session(app: &AppState, user: &User, SignIn(hash): &SignIn, client: &Client) -> Value {
    let now = date(&db::now());
    json!({
        // Tells sessions apart without revealing what is stored about them.
        "Id": hex::encode(&Sha256::digest(format!("session {hash}"))[..16]),
        "ServerId": app.jellyfin.server_id,
        "UserId": ItemId::User(user.id.0),
        "UserName": user.username,
        "Client": client.name,
        "ApplicationVersion": client.version,
        "DeviceName": client.device,
        "DeviceId": client.device_id,
        "LastActivityDate": now,
        "LastPlaybackCheckIn": now,
        "IsActive": true,
        "SupportsMediaControl": false,
        "SupportsRemoteControl": false,
        "HasCustomDeviceName": false,
        "PlayableMediaTypes": [],
        "SupportedCommands": [],
        "AdditionalUsers": [],
        "NowPlayingQueue": [],
        "NowPlayingQueueFullItems": [],
        "PlayState": {
            "CanSeek": false,
            "IsPaused": false,
            "IsMuted": false,
            "RepeatMode": "RepeatNone",
            "PlaybackOrder": "Default",
        },
        "Capabilities": {
            "PlayableMediaTypes": [],
            "SupportedCommands": [],
            "SupportsMediaControl": false,
            "SupportsPersistentIdentifier": true,
        },
    })
}
