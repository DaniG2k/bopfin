//! What Jellyfin's apps do, request by request, against a running server.

mod common;

use std::{
    collections::HashSet,
    io::Write,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[cfg(unix)]
use common::fake_ffmpeg;
use common::{JPEG, PASSWORD, PNG, Server, ffmpeg, find, has_ffmpeg, str, wav};
use futures_util::future::join_all;
use reqwest::{Method, RequestBuilder, Response, header};
use serde_json::{Value, json};

const CLIENT: &str =
    r#"MediaBrowser Client="Swiftfin iOS", Device="Test, \"phone\"", DeviceId="device-1", Version="1.3""#;
const SRT: &str = "1\n00:00:01,000 --> 00:00:02,500\nBonjour & <i>salut</i>\n";
const TICKS: f64 = 10_000_000.0;

/// A signed-in Jellyfin app.
struct App<'a> {
    server: &'a Server,
    token: String,
    user: String,
}

impl<'a> App<'a> {
    async fn sign_in(server: &'a Server, username: &str) -> Self {
        let response = login(server, json!({ "Username": username, "Pw": PASSWORD })).await;
        assert_eq!(response.status(), 200);
        let body: Value = response.json().await.unwrap();
        let (token, user) = (str(&body["AccessToken"]).to_owned(), str(&body["User"]["Id"]).to_owned());
        Self { server, token, user }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let path = path.replace("{me}", &self.user);
        let authorization = format!("{CLIENT}, Token=\"{}\"", self.token);
        self.server.http.request(method, format!("{}{path}", self.server.url)).header("Authorization", authorization)
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let mut request = self.request(method, path);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        (status, serde_json::from_slice(&response.bytes().await.unwrap()).unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> Value {
        let (status, body) = self.call(Method::GET, path, None).await;
        assert_eq!(status, 200, "{path}: {body}");
        body
    }

    async fn status(&self, method: Method, path: &str) -> u16 {
        self.call(method, path, None).await.0
    }

    async fn report(&self, path: &str, body: Value) {
        assert_eq!(self.call(Method::POST, path, Some(body.clone())).await.0, 204, "{path}: {body}");
    }

    /// The one item of this type and name.
    async fn item(&self, kind: &str, name: &str) -> Value {
        let list = self.get(&format!("/Items?Recursive=true&IncludeItemTypes={kind}")).await;
        named(&list, name).clone()
    }
}

async fn login(s: &Server, body: Value) -> Response {
    let request = s.http.post(format!("{}/Users/AuthenticateByName", s.url));
    request.header("X-Emby-Authorization", CLIENT).json(&body).send().await.unwrap()
}

/// Without any credentials, unless they are in the path.
async fn plain(s: &Server, method: Method, path: &str) -> Response {
    s.http.request(method, format!("{}{path}", s.url)).send().await.unwrap()
}

fn header(response: &Response, name: header::HeaderName) -> &str {
    response.headers().get(name).map_or("", |value| value.to_str().unwrap())
}

fn names(list: &Value) -> Vec<&str> {
    list["Items"].as_array().unwrap_or_else(|| panic!("{list}")).iter().map(|item| str(&item["Name"])).collect()
}

fn named<'a>(list: &'a Value, name: &str) -> &'a Value {
    let found = list["Items"].as_array().unwrap().iter().find(|item| item["Name"] == name);
    found.unwrap_or_else(|| panic!("{name} is not in {list}"))
}

/// Files without real content: names and sidecars have to be enough.
async fn collection() -> Server {
    let s = Server::new().await;
    s.write("films/Alien (1979)/alien.1979.mkv", "0123456789");
    s.write("films/Alien (1979)/alien.1979.fr.srt", SRT);
    s.write("films/Alien (1979)/poster.jpg", JPEG);
    s.write("films/Alien (1979)/fanart.jpg", PNG);
    s.write(
        "films/Alien (1979)/movie.nfo",
        "<movie><title>Alien</title><plot>In space.</plot><genre>Sci-Fi</genre><genre>Horror</genre>
         <rating>8.5</rating><mpaa>R</mpaa><runtime>117</runtime><uniqueid type=\"tmdb\">348</uniqueid></movie>",
    );
    s.write("films/Aliens (1986).mp4", "x");
    s.write(
        "films/Aliens (1986).nfo",
        "<movie><title>Aliens</title><genre>Sci-Fi</genre><runtime>137</runtime></movie>",
    );
    s.write("films/Heat (1995).mp4", "x");
    s.library("movies", "films").await;
    s.write("tv/Ranma (1989)/Season 00/Ranma - S00E01 - Special.mkv", "x");
    for e in 1..=3 {
        s.write(&format!("tv/Ranma (1989)/Season 01/Ranma - S01E0{e} - Part {e}.avi"), "x");
    }
    s.write("tv/Ranma (1989)/Season 02/Ranma - S02E01 - Later.mkv", "x");
    s.write("tv/Ranma (1989)/poster.jpg", JPEG);
    s.library("tv", "tv").await;
    s.write("music/Björk/Post/01 - Army of Me.wav", wav());
    s.write("music/Björk/Post/02 - Hyperballad.wav", wav());
    s.write("music/Björk/Post/cover.jpg", JPEG);
    s.write("music/Air/Moon Safari/01 - La femme d'argent.wav", wav());
    s.library("music", "music").await;
    s
}

// --- Discovery and signing in -------------------------------------------------------

#[tokio::test]
async fn servers_are_found_and_recognized() {
    let s = Server::new().await;
    let public = plain(&s, Method::GET, "/System/Info/Public").await;
    assert_eq!(header(&public, header::CACHE_CONTROL), "no-store");
    let info: Value = public.json().await.unwrap();
    assert_eq!((&info["ServerName"], &info["StartupWizardCompleted"]), (&json!("Test"), &json!(true)));
    // The official Android apps insist on this name, and all of them on a recent version:
    // Jellyfin for Android TV on 10.11 at least, since its release 0.20.
    assert_eq!(info["ProductName"], "Jellyfin Server");
    let version: Vec<u32> = str(&info["Version"]).split('.').map(|part| part.parse().unwrap()).collect();
    assert!(version >= vec![10, 11, 0] && version.len() == 3, "{version:?}");
    let id = str(&info["Id"]);
    assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()), "{id}");
    // It is kept in the database, so the next start has the same.
    let again = bopfin_server::jellyfin::Jellyfin::load(&s.app.db.conn().unwrap()).unwrap();
    assert_eq!(again.server_id, id);

    for path in ["/system/info/public", "/SYSTEM/INFO/PUBLIC/", "/emby/System/Info/Public"] {
        assert_eq!(plain(&s, Method::GET, path).await.json::<Value>().await.unwrap()["Id"], id, "{path}");
    }
    for method in [Method::GET, Method::POST] {
        let ping = plain(&s, method, "/System/Ping").await;
        assert_eq!((ping.status().as_u16(), ping.text().await.unwrap()), (200, "\"Jellyfin Server\"".into()));
    }
    let json = async |path: &str| plain(&s, Method::GET, path).await.json::<Value>().await.unwrap();
    assert_eq!(json("/QuickConnect/Enabled").await, false);
    assert_eq!(json("/Branding/Configuration").await["SplashscreenEnabled"], false);
    for path in ["/Branding/Css", "/Branding/Css.css"] {
        assert!(header(&plain(&s, Method::GET, path).await, header::CONTENT_TYPE).starts_with("text/css"), "{path}");
    }
    // Nobody learns whose password to guess.
    assert_eq!(json("/Users/Public").await, json!([]));

    for path in ["/System/Info", "/Users", "/Users/Me", "/Items", "/Sessions", "/Localization/Cultures", "/UserViews"] {
        assert_eq!(plain(&s, Method::GET, path).await.status(), 401, "{path}");
    }
    assert_eq!(plain(&s, Method::GET, "/Items/a/b/c/d").await.status(), 404);
    let app = App::sign_in(&s, "admin").await;
    let private = app.get("/System/Info").await;
    assert_eq!(private["Id"], id);
    assert!(!private.to_string().contains(s.dir.path().to_str().unwrap()), "{private}");
    for path in ["/Localization/Options", "/Localization/Cultures", "/Localization/Countries"] {
        assert!(!app.get(path).await.as_array().unwrap().is_empty(), "{path}");
    }
    let preferences = "/DisplayPreferences/usersettings?client=emby&userId={me}";
    assert_eq!(app.get(preferences).await["Client"], "emby");
    app.report(preferences, json!({ "CustomPrefs": {} })).await;
}

/// The apps for Android refuse an answer in which any of these is missing. They are the properties
/// without a default value in version 1.8.12 of Jellyfin's SDK for Kotlin, which is for 10.11.
#[tokio::test]
async fn answers_contain_everything_that_clients_insist_on() {
    const LIST: &[&str] = &["Items", "TotalRecordCount", "StartIndex"];
    const ITEM: &[&str] = &["Id", "Type", "MediaType", "Name", "ServerId"];
    const USER_DATA: &[&str] = &["PlaybackPositionTicks", "PlayCount", "IsFavorite", "Played", "Key", "ItemId"];
    #[rustfmt::skip]
    const SOURCE: &[&str] = &[
        "Protocol", "Type", "IsRemote", "ReadAtNativeFramerate", "IgnoreDts", "IgnoreIndex", "GenPtsInput",
        "SupportsTranscoding", "SupportsDirectStream", "SupportsDirectPlay", "IsInfiniteStream", "RequiresOpening",
        "RequiresClosing", "RequiresLooping", "SupportsProbing", "TranscodingSubProtocol", "HasSegments",
    ];
    #[rustfmt::skip]
    const STREAM: &[&str] = &[
        "IsInterlaced", "IsDefault", "IsForced", "IsHearingImpaired", "Type", "Index", "IsExternal",
        "IsTextSubtitleStream", "SupportsExternalStream", "VideoRange", "VideoRangeType", "AudioSpatialFormat",
    ];
    #[rustfmt::skip]
    const POLICY: &[&str] = &[
        "IsAdministrator", "IsHidden", "IsDisabled", "EnableUserPreferenceAccess", "EnableRemoteControlOfOtherUsers",
        "EnableSharedDeviceControl", "EnableRemoteAccess", "EnableLiveTvManagement", "EnableLiveTvAccess",
        "EnableMediaPlayback", "EnableAudioPlaybackTranscoding", "EnableVideoPlaybackTranscoding",
        "EnablePlaybackRemuxing", "ForceRemoteSourceTranscoding", "EnableContentDeletion", "EnableContentDownloading",
        "EnableSyncTranscoding", "EnableMediaConversion", "EnableAllDevices", "EnableAllChannels", "EnableAllFolders",
        "InvalidLoginAttemptCount", "LoginAttemptsBeforeLockout", "MaxActiveSessions", "EnablePublicSharing",
        "RemoteClientBitrateLimit", "AuthenticationProviderId", "PasswordResetProviderId", "SyncPlayAccess",
    ];
    #[rustfmt::skip]
    const CONFIGURATION: &[&str] = &[
        "PlayDefaultAudioTrack", "DisplayMissingEpisodes", "GroupedFolders", "SubtitleMode", "DisplayCollectionsView",
        "EnableLocalPassword", "OrderedViews", "LatestItemsExcludes", "MyMediaExcludes", "HidePlayedInLatest",
        "RememberAudioSelections", "RememberSubtitleSelections", "EnableNextEpisodeAutoPlay",
    ];
    #[rustfmt::skip]
    const SESSION: &[&str] = &[
        "PlayableMediaTypes", "UserId", "LastActivityDate", "LastPlaybackCheckIn", "IsActive", "SupportsMediaControl",
        "SupportsRemoteControl", "HasCustomDeviceName", "SupportedCommands",
    ];
    #[rustfmt::skip]
    const PREFERENCES: &[&str] = &[
        "RememberIndexing", "PrimaryImageHeight", "PrimaryImageWidth", "CustomPrefs", "ScrollDirection",
        "ShowBackdrop", "RememberSorting", "SortOrder", "ShowSidebar",
    ];
    let has = |value: &Value, names: &[&str], what: &str| {
        for name in names {
            assert!(value.get(name).is_some_and(|value| !value.is_null()), "{what} has no {name}: {value}");
        }
    };
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let kinds = "Movie,Series,Season,Episode,MusicArtist,MusicAlbum,Audio";
    for path in [
        format!("/Items?Recursive=true&IncludeItemTypes={kinds}&Fields=MediaSources"),
        "/UserViews".into(),
        "/Genres".into(),
        "/Artists".into(),
        "/Shows/NextUp".into(),
    ] {
        let list = app.get(&path).await;
        has(&list, LIST, &path);
        for item in list["Items"].as_array().unwrap() {
            has(item, ITEM, &path);
            has(&item["UserData"], USER_DATA, &path);
            for source in item["MediaSources"].as_array().into_iter().flatten() {
                has(source, SOURCE, &path);
                source["MediaStreams"].as_array().unwrap().iter().for_each(|stream| has(stream, STREAM, &path));
            }
        }
    }
    let film = str(&app.item("Movie", "Alien").await["Id"]).to_owned();
    let info = app.get(&format!("/Items/{film}/PlaybackInfo")).await;
    has(&info["MediaSources"][0], SOURCE, "PlaybackInfo");
    has(&app.get(&format!("/MediaSegments/{film}")).await, LIST, "MediaSegments");
    let themes = app.get(&format!("/Items/{film}/ThemeMedia")).await;
    for page in [
        app.get(&format!("/Items/{film}/ThemeSongs")).await,
        app.get(&format!("/Items/{film}/ThemeVideos")).await,
        themes["ThemeSongsResult"].clone(),
        themes["ThemeVideosResult"].clone(),
    ] {
        has(&page, LIST, "ThemeSongs");
        assert_eq!(page["OwnerId"], film);
    }

    let user = app.get("/Users/Me").await;
    has(&user, &["Id", "HasPassword", "HasConfiguredPassword", "HasConfiguredEasyPassword"], "User");
    has(&user["Policy"], POLICY, "Policy");
    has(&user["Configuration"], CONFIGURATION, "Configuration");
    has(&app.get("/Sessions").await[0], SESSION, "Session");
    has(&app.get("/DisplayPreferences/usersettings?client=emby").await, PREFERENCES, "DisplayPreferences");
    let info = ["HasPendingRestart", "IsShuttingDown", "SupportsLibraryMonitor", "WebSocketPortNumber"];
    has(&app.get("/System/Info").await, &info, "System");
    let hints = app.get("/Search/Hints?searchTerm=alien").await;
    has(&hints["SearchHints"][0], &["ItemId", "Id", "Name", "Type", "Artists"], "SearchHint");
}

#[tokio::test]
async fn every_way_to_send_a_token_works_here_and_only_here() {
    let s = Server::new().await;
    let response = login(&s, json!({ "Username": "admin", "Pw": PASSWORD })).await;
    assert_eq!(header(&response, header::CACHE_CONTROL), "no-store");
    assert!(response.headers().get(header::SET_COOKIE).is_none());
    let body: Value = response.json().await.unwrap();
    assert_eq!((&body["User"]["Name"], &body["User"]["Policy"]["IsAdministrator"]), (&json!("admin"), &json!(true)));
    assert_eq!(body["ServerId"], body["User"]["ServerId"]);
    let session = &body["SessionInfo"];
    assert_eq!((&session["DeviceName"], &session["DeviceId"]), (&json!("Test, \"phone\""), &json!("device-1")));
    let token = str(&body["AccessToken"]);

    let me = |method: Method, query: &str, headers: Vec<(&'static str, String)>| {
        let request = s.http.request(method, format!("{}/Users/Me{query}", s.url));
        headers.into_iter().fold(request, |request, (name, value)| request.header(name, value)).send()
    };
    for (name, value) in [
        ("Authorization", format!("{CLIENT}, Token=\"{token}\"")),
        ("authorization", format!("Emby Token={token}, Client=Infuse")),
        ("X-Emby-Authorization", format!("MediaBrowser Token=\"{token}\"")),
        ("X-Emby-Token", token.to_owned()),
        ("X-MediaBrowser-Token", token.to_owned()),
    ] {
        let response = me(Method::GET, "", vec![(name, value.clone())]).await.unwrap();
        assert_eq!(response.status(), 200, "{name}: {value}");
        assert_eq!(response.json::<Value>().await.unwrap()["Name"], "admin");
    }
    for name in ["api_key", "ApiKey", "API_KEY", "token"] {
        for method in [Method::GET, Method::HEAD] {
            let response = me(method, &format!("?{name}={token}"), vec![]).await.unwrap();
            assert_eq!(response.status(), 200, "{name}");
        }
    }
    for (query, headers) in [
        ("", vec![]),
        ("?api_key=wrong", vec![]),
        ("", vec![("X-Emby-Token", "wrong".to_owned())]),
        // Browsers send cookies along with requests that other websites make.
        ("", vec![("Cookie", format!("bopfin_session={token}"))]),
        // A header that is there is the one that counts.
        (&*format!("?api_key={token}"), vec![("X-Emby-Token", "wrong".to_owned())]),
    ] {
        assert_eq!(me(Method::GET, query, headers).await.unwrap().status(), 401, "{query}");
    }

    // A link must not be able to change anything.
    for (method, path) in [(Method::POST, "/Sessions/Logout"), (Method::DELETE, "/Videos/ActiveEncodings")] {
        assert_eq!(plain(&s, method, &format!("{path}?api_key={token}")).await.status(), 401, "{path}");
    }
    // Bopfin's own API knows none of this.
    for name in ["api_key", "ApiKey", "token"] {
        assert_eq!(plain(&s, Method::GET, &format!("/api/v1/auth/me?{name}={token}")).await.status(), 401, "{name}");
    }
    for (name, value) in [("X-Emby-Token", token.to_owned()), ("Authorization", format!("MediaBrowser Token={token}"))]
    {
        let request = s.http.get(format!("{}/api/v1/auth/me", s.url)).header(name, value);
        assert_eq!(request.send().await.unwrap().status(), 401, "{name}");
    }
    // Not even behind the prefix that is taken off.
    assert_ne!(plain(&s, Method::GET, &format!("/emby/api/v1/auth/me?api_key={token}")).await.status(), 200);

    let logout = s.http.post(format!("{}/Sessions/Logout", s.url)).header("X-Emby-Token", token).send().await.unwrap();
    assert_eq!(logout.status(), 204);
    assert_eq!(me(Method::GET, "", vec![("X-Emby-Token", token.to_owned())]).await.unwrap().status(), 401);
    // Signing in needs no header, so browsers would let other websites try passwords.
    for (name, value) in [("Sec-Fetch-Site", "cross-site"), ("Origin", "https://evil.example")] {
        let request = s.http.post(format!("{}/Users/AuthenticateByName", s.url)).header(name, value);
        let body = json!({ "Username": "admin", "Pw": PASSWORD }).to_string();
        assert_eq!(request.body(body).send().await.unwrap().status(), 403, "{name}");
    }
    // The session of the web interface is another one.
    assert_eq!(s.get("/auth/me").await["user"]["username"], "admin");
}

#[tokio::test]
async fn guessing_passwords_is_slowed_down_together_with_the_web_interface() {
    let s = Server::new().await;
    for body in [json!({ "username": "admin", "pw": PASSWORD }), json!({ "USERNAME": "ADMIN", "PW": PASSWORD })] {
        assert_eq!(login(&s, body.clone()).await.status(), 200, "{body}");
    }
    for body in [json!({ "Username": "nobody", "Pw": "x" }), json!({ "Username": "admin" }), json!({})] {
        assert_eq!(login(&s, body.clone()).await.status(), 401, "{body}");
    }
    let mut limited = None;
    for number in 0..20 {
        let response = login(&s, json!({ "Username": "admin", "Pw": format!("guess {number}") })).await;
        if response.status() == 429 {
            limited = Some(response);
            break;
        }
        assert_eq!(response.status(), 401);
    }
    assert!(limited.expect("never limited").headers().contains_key(header::RETRY_AFTER));
    assert_eq!(login(&s, json!({ "Username": "admin", "Pw": PASSWORD })).await.status(), 429);
    let body = json!({ "username": "admin", "password": PASSWORD });
    s.fails(Method::POST, "/auth/login", Some(body), 429, "rate_limited").await;
}

// --- Security -----------------------------------------------------------------------

#[tokio::test]
async fn users_only_get_what_is_theirs() {
    let s = collection().await;
    s.member().await;
    let (admin, guest) = (App::sign_in(&s, "admin").await, App::sign_in(&s, "guest").await);
    let film = admin.item("Movie", "Alien").await;
    let film = str(&film["Id"]);
    for (app, other) in [(&admin, &guest), (&guest, &admin)] {
        // With hyphens and in capitals, it is still the same user.
        let me = app.user.to_uppercase();
        let me = format!("{}-{}-{}-{}-{}", &me[..8], &me[8..12], &me[12..16], &me[16..20], &me[20..]);
        assert_eq!(app.get(&format!("/Users/{me}/Views")).await["TotalRecordCount"], 3);

        for id in [other.user.as_str(), "00000000000000000000000000000000", "nonsense"] {
            for path in [
                format!("/Users/{id}/Views"),
                format!("/Users/{id}/Items"),
                format!("/Users/{id}/Items/{film}"),
                format!("/users/{id}/items/resume"),
                format!("/Items?userId={id}"),
                format!("/Items?userId={}&USERID={id}", app.user),
                format!("/UserViews?UserId={id}"),
                format!("/Shows/NextUp?userId={id}"),
                format!("/Items/{film}/PlaybackInfo?UserId={id}"),
            ] {
                assert_eq!(app.status(Method::GET, &path).await, 403, "{path}");
            }
            for path in [format!("/Users/{id}/PlayedItems/{film}"), format!("/UserFavoriteItems/{film}?userId={id}")] {
                assert_eq!(app.status(Method::POST, &path).await, 403, "{path}");
                assert_eq!(app.status(Method::DELETE, &path).await, 403, "{path}");
            }
            let info = format!("/Items/{film}/PlaybackInfo");
            assert_eq!(app.call(Method::POST, &info, Some(json!({ "UserId": id }))).await.0, 403);
        }
    }

    // Accounts themselves are visible to administrators only.
    assert_eq!(admin.get(&format!("/Users/{}", guest.user)).await["Name"], "guest");
    assert_eq!(guest.status(Method::GET, &format!("/Users/{}", admin.user)).await, 403);
    assert_eq!(guest.get("/Users/{me}").await["Name"], "guest");
    assert_eq!(
        (admin.get("/Users").await.as_array().unwrap().len(), guest.get("/Users").await.as_array().unwrap().len()),
        (2, 1)
    );

    // State does not leak from one user to the other.
    assert_eq!(guest.status(Method::POST, &format!("/UserFavoriteItems/{film}")).await, 200);
    assert_eq!(guest.status(Method::POST, &format!("/UserPlayedItems/{film}")).await, 200);
    let state = &admin.get(&format!("/Items/{film}")).await["UserData"];
    assert_eq!((&state["IsFavorite"], &state["Played"]), (&json!(false), &json!(false)));

    // Playlists belong to somebody, too.
    let track = str(&s.get("/music/tracks").await["items"][0]["id"]).to_owned();
    let playlist = s.post("/playlists", json!({ "name": "Mine" })).await;
    let id = str(playlist.get("playlist").unwrap_or(&playlist).get("id").unwrap()).to_owned();
    s.post(&format!("/playlists/{id}/items"), json!({ "track_ids": [track] })).await;
    let own = admin.item("Playlist", "Mine").await;
    let own = str(&own["Id"]);
    assert_eq!(admin.get(&format!("/Playlists/{own}/Items")).await["TotalRecordCount"], 1);
    assert_eq!(guest.get("/Items?Recursive=true&IncludeItemTypes=Playlist").await["TotalRecordCount"], 0);
    for path in [format!("/Playlists/{own}/Items"), format!("/Items/{own}")] {
        assert_eq!(guest.status(Method::GET, &path).await, 404, "{path}");
    }
    assert_eq!(names(&guest.get(&format!("/Items?ParentId={own}&Recursive=true")).await), [""; 0]);
}

#[tokio::test]
async fn images_need_a_session_or_their_tag() {
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let film = app.item("Movie", "Alien").await;
    let (primary, backdrop) = (str(&film["ImageTags"]["Primary"]), str(&film["BackdropImageTags"][0]));
    let id = str(&film["Id"]);
    let image = format!("/Items/{id}/Images/Primary");
    for (path, status) in [
        (image.clone(), 401),
        (format!("{image}?tag={}", "0".repeat(32)), 401),
        (format!("{image}?tag="), 401),
        // Tags of other images do not count.
        (format!("{image}?tag={backdrop}"), 401),
        (format!("{image}?tag={primary}"), 200),
        (format!("{image}/0?fillWidth=300&Tag={primary}&quality=96"), 200),
        (format!("/Items/{id}/Images/Backdrop/0?tag={backdrop}"), 200),
        (format!("{image}?api_key={}", app.token), 200),
        // Whether something exists is not for strangers to know.
        (format!("/Items/{id}/Images/Logo?tag={primary}"), 401),
        (format!("/Items/{}/Images/Primary?tag={primary}", "f".repeat(32)), 401),
    ] {
        let response = plain(&s, Method::GET, &path).await;
        assert_eq!(response.status(), status, "{path}");
        if status == 200 {
            assert!(header(&response, header::CACHE_CONTROL).starts_with("private"), "{path}");
        }
    }
    let response = plain(&s, Method::GET, &format!("{image}?tag={primary}")).await;
    assert_eq!(header(&response, header::CONTENT_TYPE), "image/jpeg");
    assert_eq!(response.bytes().await.unwrap(), JPEG);
    assert_eq!(app.status(Method::GET, &image).await, 200);
    assert_eq!(app.status(Method::GET, &format!("/Items/{id}/Images/Logo")).await, 404);
    // The hash behind a tag is known to whoever has the same poster. The tag must not be.
    let version = str(&find(&s.get("/movies").await["items"], "Alien")["poster_url"]).to_owned();
    assert!(!version.contains(primary), "{version}");
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn tokens_do_not_end_up_in_logs() {
    let log = Log::default();
    let writer = log.clone();
    // For the whole process, but the other tests have tokens of their own.
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    let s = Server::new().await;
    let app = App::sign_in(&s, "admin").await;
    for name in ["api_key", "ApiKey", "token", "api%5Fkey"] {
        let path = format!("/Users/Me?marker=here&{name}={}", app.token);
        assert_eq!(plain(&s, Method::GET, &path).await.status(), 200, "{name}");
        plain(&s, Method::GET, &format!("/api/v1/auth/me?{name}={}", app.token)).await;
    }
    let log = String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned();
    for name in ["api_key", "ApiKey", "token", "api%5Fkey"] {
        assert!(log.contains(&format!("/Users/Me?marker=here&{name}=[redacted]")), "{name}");
    }
    let leak = log.lines().find(|line| line.contains(&app.token));
    assert!(leak.is_none(), "{leak:?}");
}

// --- Browsing -----------------------------------------------------------------------

#[tokio::test]
async fn films_and_shows_can_be_browsed() {
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let views = app.get("/Users/{me}/Views").await;
    assert_eq!(views, app.get("/UserViews?userId={me}").await);
    let types: Vec<&str> = views["Items"].as_array().unwrap().iter().map(|v| str(&v["CollectionType"])).collect();
    assert_eq!(types.iter().collect::<HashSet<_>>(), HashSet::from([&"movies", &"tvshows", &"music"]));
    let view = |name: &str| str(&named(&views, name)["Id"]).to_owned();

    let films = format!("/Users/{{me}}/Items?ParentId={}&IncludeItemTypes=Movie&Recursive=true", view("films"));
    let list = app.get(&films).await;
    assert_eq!((names(&list), &list["TotalRecordCount"]), (vec!["Alien", "Aliens", "Heat"], &json!(3)));
    for (more, want) in [
        ("&SortBy=ProductionYear,SortName&SortOrder=Descending", vec!["Heat", "Aliens", "Alien"]),
        ("&Genres=sci-fi", vec!["Alien", "Aliens"]),
        ("&Genres=Horror|Comedy", vec!["Alien"]),
        ("&Years=1986,1995", vec!["Aliens", "Heat"]),
        ("&SearchTerm=alien", vec!["Alien", "Aliens"]),
        ("&NameStartsWith=h", vec!["Heat"]),
        ("&Filters=IsUnplayed", vec!["Alien", "Aliens", "Heat"]),
        ("&Filters=IsPlayed", vec![]),
        ("&IsFavorite=true", vec![]),
        ("&PersonIds=0123", vec![]),
        ("&IncludeItemTypes=BoxSet&IncludeItemTypes=Movie", vec!["Alien", "Aliens", "Heat"]),
    ] {
        assert_eq!(names(&app.get(&format!("{films}{more}")).await), want, "{more}");
    }
    let page = app.get(&format!("{films}&StartIndex=1&Limit=1")).await;
    assert_eq!((names(&page), &page["TotalRecordCount"], &page["StartIndex"]), (vec!["Aliens"], &json!(3), &json!(1)));
    assert_eq!(app.status(Method::GET, &format!("{films}&Limit=many")).await, 400);

    let id = str(&list["Items"][0]["Id"]);
    assert!(list["Items"][0].get("MediaSources").is_none());
    let film = app.get(&format!("/Users/{{me}}/Items/{id}")).await;
    assert_eq!(film, app.get(&format!("/Items/{}", id.to_uppercase())).await);
    assert_eq!(
        (&film["Type"], &film["MediaType"], &film["ProductionYear"]),
        (&json!("Movie"), &json!("Video"), &json!(1979))
    );
    assert_eq!((&film["Overview"], &film["OfficialRating"]), (&json!("In space."), &json!("R")));
    assert_eq!((&film["RunTimeTicks"], &film["ProviderIds"]["Tmdb"]), (&json!(70_200_000_000_i64), &json!("348")));
    assert_eq!((&film["Genres"], &film["CommunityRating"]), (&json!(["Sci-Fi", "Horror"]), &json!(8.5)));
    assert_eq!(film["MediaSources"][0]["Id"], film["Id"]);
    assert_eq!(film["Path"], "/films/Alien (1979)/alien.1979.mkv");
    assert!(!film.to_string().contains(s.media().to_str().unwrap()));
    // Genres can be asked for by id as well.
    let genre = str(&film["GenreItems"][1]["Id"]);
    assert_eq!(names(&app.get(&format!("{films}&GenreIds={genre}")).await), ["Alien"]);
    let by_ids = app.get(&format!("/Items?Ids={},{id}", str(&list["Items"][2]["Id"]))).await;
    assert_eq!(names(&by_ids), ["Heat", "Alien"]);
    for path in ["Similar", "Intros", "ThemeMedia", "SpecialFeatures", "LocalTrailers", "Ancestors"] {
        app.get(&format!("/Items/{id}/{path}")).await;
    }
    app.get(&format!("/Users/{{me}}/Items/{id}/Intros")).await;
    assert_eq!(names(&app.get(&format!("/Items/{id}/Similar")).await)[0], "Aliens");

    // Down into a show, and back up.
    let shows = app.get(&format!("/Items?ParentId={}", view("tv"))).await;
    assert_eq!(names(&shows), ["Ranma"]);
    let show = str(&shows["Items"][0]["Id"]);
    assert_eq!(shows["Items"][0]["UserData"]["UnplayedItemCount"], 5);
    let seasons = app.get(&format!("/Shows/{show}/Seasons?userId={{me}}")).await;
    assert_eq!(names(&seasons), ["Specials", "Season 1", "Season 2"]);
    assert_eq!(names(&app.get(&format!("/Items?ParentId={show}&SortBy=IndexNumber")).await), names(&seasons));
    let season = str(&seasons["Items"][1]["Id"]);
    let episodes = app.get(&format!("/Shows/{show}/Episodes?seasonId={season}&userId={{me}}")).await;
    assert_eq!(names(&episodes), ["Part 1", "Part 2", "Part 3"]);
    assert_eq!(names(&app.get(&format!("/Shows/{show}/Episodes?season=2")).await), ["Later"]);
    assert_eq!(names(&app.get(&format!("/Items?ParentId={season}")).await), names(&episodes));
    let first = &episodes["Items"][0];
    assert_eq!((&first["IndexNumber"], &first["ParentIndexNumber"]), (&json!(1), &json!(1)));
    assert_eq!((str(&first["SeriesId"]), str(&first["SeasonId"])), (show, season));
    assert_eq!((&first["SeriesName"], &first["SeasonName"]), (&json!("Ranma"), &json!("Season 1")));
    let around = format!("/Shows/{show}/Episodes?adjacentTo={}", str(&first["Id"]));
    assert_eq!(names(&app.get(&around).await), ["Special", "Part 1", "Part 2"]);
    let above = app.get(&format!("/Items/{}/Ancestors", str(&first["Id"]))).await;
    let above: Vec<&str> = above.as_array().unwrap().iter().map(|item| str(&item["Name"])).collect();
    assert_eq!(above, ["Season 1", "Ranma", "tv", "Media Folders"]);

    // Every order and filter works for every kind of item.
    let everything = "Movie,Series,Season,Episode,MusicArtist,MusicAlbum,Audio,Playlist";
    let all = format!("/Items?Recursive=true&IncludeItemTypes={everything}&Limit=100");
    let total = app.get(&all).await["TotalRecordCount"].clone();
    assert_eq!(total, 3 + 1 + 3 + 5 + 2 + 2 + 3);
    for sort in [
        "Album",
        "AlbumArtist",
        "Artist",
        "CommunityRating",
        "DateCreated",
        "DateLastContentAdded",
        "DatePlayed",
        "IndexNumber",
        "IsPlayed",
        "Name",
        "OfficialRating",
        "ParentIndexNumber",
        "PlayCount",
        "PremiereDate",
        "ProductionYear",
        "Random",
        "Runtime",
        "SeriesSortName",
        "SortName",
        "Unknown",
    ] {
        for order in ["Ascending", "Descending"] {
            let sorted = app.get(&format!("{all}&SortBy={sort}&SortOrder={order}")).await;
            assert_eq!((names(&sorted).len(), &sorted["TotalRecordCount"]), (19, &total), "{sort} {order}");
        }
    }
    for (filter, count) in [
        ("IsPlayed=true", 0),
        ("IsPlayed=false", 19),
        ("Filters=IsResumable", 0),
        ("IsFavorite=false", 19),
        // Alien, Aliens, Air and Army of Me.
        ("NameStartsWithOrGreater=a&NameLessThan=b", 4),
        ("Genres=Horror", 1),
        ("Years=1979", 1),
        ("SearchTerm=nothing", 0),
        ("SearchTerm=%22%27%20*%20OR%20(", 0),
        ("MediaTypes=Audio", 3),
        ("Filters=IsFolder", 8),
        ("ExcludeItemTypes=Audio,Movie", 13),
    ] {
        assert_eq!(app.get(&format!("{all}&{filter}")).await["TotalRecordCount"], count, "{filter}");
    }

    // What to watch now.
    assert_eq!(names(&app.get("/Shows/NextUp?userId={me}").await), [""; 0]);
    assert_eq!(names(&app.get(&format!("/Shows/NextUp?seriesId={show}")).await), ["Part 1"]);
    app.call(Method::POST, &format!("/UserPlayedItems/{}", str(&first["Id"])), None).await;
    assert_eq!(names(&app.get("/Shows/NextUp?userId={me}&Limit=10").await), ["Part 2"]);
    let latest = app.get("/Users/{me}/Items/Latest?Limit=2").await;
    assert_eq!(latest.as_array().unwrap().len(), 2);
    let latest = app.get(&format!("/Items/Latest?ParentId={}", view("tv"))).await;
    assert_eq!((latest.as_array().unwrap().len(), &latest[0]["Name"]), (1, &json!("Ranma")));

    let root = app.get("/Users/{me}/Items/Root").await;
    assert_eq!(root["Type"], "UserRootFolder");
    assert_eq!(names(&app.get(&format!("/Items?ParentId={}", str(&root["Id"]))).await).len(), 3);
    let counts = app.get("/Items/Counts").await;
    assert_eq!(
        (&counts["MovieCount"], &counts["EpisodeCount"], &counts["SongCount"]),
        (&json!(3), &json!(5), &json!(3))
    );
    let filters = app.get(&format!("/Items/Filters?ParentId={}", view("films"))).await;
    assert_eq!((&filters["Genres"], &filters["Years"]), (&json!(["Horror", "Sci-Fi"]), &json!([1979, 1986, 1995])));
    assert_eq!(app.get("/Items/Filters2").await["Genres"].as_array().unwrap().len(), 2);
    assert_eq!(names(&app.get("/Genres?IncludeItemTypes=Movie").await), ["Horror", "Sci-Fi"]);
    for id in [show.replace('6', "7"), "f".repeat(32), "1".into()] {
        assert_eq!(app.status(Method::GET, &format!("/Items/{id}")).await, 404, "{id}");
        assert_eq!(app.status(Method::GET, &format!("/Shows/{id}/Seasons")).await, 404, "{id}");
    }
}

#[tokio::test]
async fn music_can_be_browsed_and_searched() {
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let artists = app.get("/Artists/AlbumArtists?userId={me}").await;
    assert_eq!(names(&artists), ["Air", "Björk"]);
    assert_eq!(names(&app.get("/Artists?SearchTerm=air").await), ["Air"]);
    let bjork = app.get("/Artists/bj%C3%B6rk").await;
    assert_eq!((&bjork["Name"], &bjork["Type"]), (&json!("Björk"), &json!("MusicArtist")));
    let id = str(&bjork["Id"]);
    let albums = app.get(&format!("/Items?AlbumArtistIds={id}&IncludeItemTypes=MusicAlbum&Recursive=true")).await;
    assert_eq!(names(&albums), ["Post"]);
    let album = &albums["Items"][0];
    assert_eq!((&album["AlbumArtist"], &album["AlbumArtists"][0]["Id"]), (&json!("Björk"), &json!(id)));
    let tracks = app.get(&format!("/Users/{{me}}/Items?ParentId={}", str(&album["Id"]))).await;
    assert_eq!(names(&tracks), ["Army of Me", "Hyperballad"]);
    let track = &tracks["Items"][1];
    assert_eq!(
        (&track["Type"], &track["MediaType"], &track["IndexNumber"]),
        (&json!("Audio"), &json!("Audio"), &json!(2))
    );
    assert_eq!((&track["Album"], &track["AlbumPrimaryImageTag"]), (&json!("Post"), &album["ImageTags"]["Primary"]));
    assert_eq!(
        names(
            &app.get(&format!("/Items?ArtistIds={id}&IncludeItemTypes=Audio&Recursive=true&Limit=1&SortBy=SortName"))
                .await
        ),
        ["Army of Me"]
    );
    app.get("/MusicGenres").await;

    let ids: Vec<Value> = s.get("/music/tracks?sort=title").await["items"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|t| t["id"].clone())
        .collect();
    let created = s.post("/playlists", json!({ "name": "Evening" })).await;
    let playlist = str(created.get("playlist").unwrap_or(&created).get("id").unwrap()).to_owned();
    s.post(&format!("/playlists/{playlist}/items"), json!({ "track_ids": ids })).await;
    let playlist = app.item("Playlist", "Evening").await;
    let items = app.get(&format!("/Playlists/{}/Items?userId={{me}}", str(&playlist["Id"]))).await;
    // In the order of the playlist, not of the alphabet.
    assert_eq!(names(&items), ["La femme d'argent", "Hyperballad", "Army of Me"]);
    assert!(items["Items"][0]["PlaylistItemId"].is_string());

    let found = async |query: &str| -> Vec<(String, String)> {
        let hints = app.get(&format!("/Search/Hints?searchTerm={query}")).await;
        let hints = hints["SearchHints"].as_array().unwrap();
        hints.iter().map(|hint| (str(&hint["Type"]).to_owned(), str(&hint["Name"]).to_owned())).collect()
    };
    let hint = |kind: &str, name: &str| (kind.to_owned(), name.to_owned());
    assert_eq!(found("hyper").await, [hint("Audio", "Hyperballad")]);
    assert_eq!(found("ranma&includeItemTypes=Series").await, [hint("Series", "Ranma")]);
    assert!(found("alien").await.contains(&hint("Movie", "Alien")));
    assert!(found("bj%C3%B6rk").await.contains(&hint("MusicArtist", "Björk")));
    assert_eq!(found("").await, []);
}

/// Artists are found by what they are on, in either role, and only where and in what they are.
#[tokio::test]
async fn artists_belong_to_the_libraries_and_genres_of_their_tracks() {
    let s = Server::new().await;
    for (library, artist, album) in [
        ("music", "Björk", "Post"),
        ("music", "Various", "Hits"),
        ("music", "Miles", "Blue"),
        ("vinyl", "Miles", "Green"),
        ("vinyl", "Air", "Moon"),
    ] {
        s.write(&format!("{library}/{artist}/{album}/01 - {album} One.wav"), wav());
    }
    s.library("music", "music").await;
    s.library("music", "vinyl").await;
    {
        let conn = s.app.db.conn().unwrap();
        // Somebody who only appears on a compilation.
        conn.execute("INSERT INTO artists (name, sort_name, match_key) VALUES ('Guest', 'Guest', 'guest')", [])
            .unwrap();
        let guest = conn.last_insert_rowid();
        let on = "UPDATE tracks SET artist = 'Guest', artist_id = ?1 WHERE album = 'Hits'";
        assert_eq!(conn.execute(on, [guest]).unwrap(), 1);
        for (album, genre) in [("Post", "Pop"), ("Hits", "Rock"), ("Blue", "Jazz"), ("Green", "Rock"), ("Moon", "Pop")]
        {
            conn.execute("UPDATE tracks SET genre = ?1 WHERE album = ?2", [genre, album]).unwrap();
        }
    }
    let app = App::sign_in(&s, "admin").await;
    let views = app.get("/UserViews").await;
    let [music, vinyl] = ["music", "vinyl"].map(|name| format!("ParentId={}", str(&named(&views, name)["Id"])));
    for (query, all, album_artists) in [
        (String::new(), vec!["Air", "Björk", "Guest", "Miles", "Various"], vec!["Air", "Björk", "Miles", "Various"]),
        (music.clone(), vec!["Björk", "Guest", "Miles", "Various"], vec!["Björk", "Miles", "Various"]),
        (vinyl.clone(), vec!["Air", "Miles"], vec!["Air", "Miles"]),
        ("Genres=rock".into(), vec!["Guest", "Miles", "Various"], vec!["Miles", "Various"]),
        ("Genres=Rock|Jazz".into(), vec!["Guest", "Miles", "Various"], vec!["Miles", "Various"]),
        // Miles has rock, and is in this library, but has no rock in this library.
        (format!("{music}&Genres=Rock"), vec!["Guest", "Various"], vec!["Various"]),
        (format!("{vinyl}&Genres=Rock"), vec!["Miles"], vec!["Miles"]),
        (format!("{vinyl}&Genres=Jazz"), vec![], vec![]),
        ("Genres=x') OR 1 --".into(), vec![], vec![]),
        ("SearchTerm=guest".into(), vec!["Guest"], vec![]),
        (format!("{music}&StartIndex=1&Limit=2"), vec!["Guest", "Miles"], vec!["Miles", "Various"]),
    ] {
        let found = app.get(&format!("/Artists?{query}")).await;
        assert_eq!(names(&found), all, "{query}");
        assert_eq!(names(&app.get(&format!("/Artists/AlbumArtists?{query}")).await), album_artists, "{query}");
        if !query.contains("Limit") {
            assert_eq!(found["TotalRecordCount"], all.len(), "{query}");
        }
    }
    let items = format!("/Items?Recursive=true&IncludeItemTypes=MusicArtist&{music}");
    assert_eq!(names(&app.get(&items).await), ["Björk", "Guest", "Miles", "Various"]);

    // Below a library of music are its albums, wherever they are counted.
    for (name, parent) in [("music", &music), ("vinyl", &vinyl)] {
        let below = app.get(&format!("/Items?{parent}")).await;
        assert!(below["Items"].as_array().unwrap().iter().all(|item| item["Type"] == "MusicAlbum"));
        assert_eq!(named(&views, name)["ChildCount"], below["TotalRecordCount"], "{name}");
    }
}

#[tokio::test]
async fn every_list_is_paged_alike() {
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let show = str(&app.item("Series", "Ranma").await["Id"]).to_owned();
    let films = app.get("/Items?Recursive=true&IncludeItemTypes=Movie").await;
    let ids: Vec<&str> = films["Items"].as_array().unwrap().iter().map(|film| str(&film["Id"])).collect();
    for path in [
        "/Items?Recursive=true".to_owned(),
        format!("/Items?Ids={}", ids.join(",")),
        format!("/Shows/{show}/Episodes?"),
        "/Artists?".into(),
        "/Genres?".into(),
        "/Search/Hints?searchTerm=a".into(),
    ] {
        let items = |list: &Value| list.get("Items").or(list.get("SearchHints")).unwrap().as_array().unwrap().clone();
        let all = app.get(&path).await;
        assert!(items(&all).len() > 1, "{path}");
        // However much is asked for, it is no more than there is, and no error.
        assert_eq!(items(&app.get(&format!("{path}&Limit=18446744073709551615")).await), items(&all), "{path}");
        let page = app.get(&format!("{path}&StartIndex=1&Limit=1")).await;
        assert_eq!(items(&page), items(&all)[1..2], "{path}");
        assert_eq!(page["TotalRecordCount"], all["TotalRecordCount"], "{path}");
        assert_eq!(items(&app.get(&format!("{path}&StartIndex=1000")).await), [] as [Value; 0], "{path}");
        assert_eq!(items(&app.get(&format!("{path}&Limit=0")).await), [] as [Value; 0], "{path}");
        for bad in ["Limit=-1", "Limit=x", "StartIndex=-1"] {
            assert_eq!(app.status(Method::GET, &format!("{path}&{bad}")).await, 400, "{path} {bad}");
        }
    }
    assert_eq!(app.get("/Items/Latest?Limit=1").await.as_array().unwrap().len(), 1);
    assert_eq!(names(&app.get("/Shows/NextUp?Limit=1").await), [""; 0]);
}

// --- State --------------------------------------------------------------------------

#[tokio::test]
async fn progress_and_favorites_are_shared_with_the_web_interface() {
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let own_id = str(&find(&s.get("/movies").await["items"], "Alien")["id"]).to_owned();
    let own = async || s.get(&format!("/media/{own_id}")).await["item"].clone();
    let film = str(&app.item("Movie", "Alien").await["Id"]).to_owned();
    let state = async || app.get(&format!("/Items/{film}")).await["UserData"].clone();
    let at =
        |secs: f64| json!({ "ItemId": film, "PositionTicks": secs * TICKS, "PlaySessionId": "abc", "CanSeek": true });

    app.report("/Sessions/Playing", at(0.0)).await;
    app.report("/Sessions/Playing/Progress", at(600.0)).await;
    assert_eq!(own().await["progress_sec"], 600.0);
    assert_eq!(state().await["PlaybackPositionTicks"], 6_000_000_000_i64);
    // Players say this before they have jumped to where the user left off.
    app.report("/Sessions/Playing", at(0.0)).await;
    app.report("/Sessions/Playing/Progress", json!({ "ItemId": film, "PositionTicks": null })).await;
    assert_eq!(own().await["progress_sec"], 600.0);
    assert_eq!(names(&app.get("/Users/{me}/Items/Resume?MediaTypes=Video").await), ["Alien"]);
    assert_eq!(names(&app.get("/UserItems/Resume?userId={me}").await), ["Alien"]);
    app.report("/Sessions/Playing/Stopped", at(900.5)).await;
    assert_eq!(own().await["progress_sec"], 900.5);
    // A player that broke down does not know where it was.
    app.report("/Sessions/Playing/Stopped", json!({ "ItemId": film, "PositionTicks": 10.0 * TICKS, "Failed": true }))
        .await;
    assert_eq!(own().await["progress_sec"], 900.5);
    // And the other way around.
    s.put(&format!("/media/{own_id}/progress"), json!({ "position_sec": 1200 })).await;
    assert_eq!(state().await["PlaybackPositionTicks"], 12_000_000_000_i64);
    // The credits.
    app.report("/Sessions/Playing/Stopped", at(7000.0)).await;
    assert_eq!((&own().await["completed"], &state().await["Played"]), (&json!(true), &json!(true)));
    assert_eq!(names(&app.get("/UserItems/Resume").await), [""; 0]);

    for (method, path, played) in [
        (Method::DELETE, format!("/Users/{{me}}/PlayedItems/{film}"), false),
        (Method::POST, format!("/UserPlayedItems/{film}?userId={{me}}"), true),
        (Method::DELETE, format!("/UserPlayedItems/{film}"), false),
        (Method::POST, format!("/Users/{{me}}/PlayedItems/{film}"), true),
    ] {
        let (status, body) = app.call(method, &path, None).await;
        assert_eq!((status, &body["Played"], &body["ItemId"]), (200, &json!(played), &json!(film)), "{path}");
        assert_eq!(own().await["completed"], played, "{path}");
    }
    for (method, path, favorite) in [
        (Method::POST, format!("/Users/{{me}}/FavoriteItems/{film}"), true),
        (Method::DELETE, format!("/UserFavoriteItems/{film}"), false),
        (Method::POST, format!("/UserFavoriteItems/{film}"), true),
    ] {
        let (status, body) = app.call(method, &path, None).await;
        assert_eq!((status, &body["IsFavorite"]), (200, &json!(favorite)), "{path}");
        assert_eq!(own().await["favorite"], favorite, "{path}");
    }
    assert_eq!(names(&app.get("/Items?Recursive=true&Filters=IsFavorite").await), ["Alien"]);

    // A whole season at once.
    let show = str(&app.item("Series", "Ranma").await["Id"]).to_owned();
    let seasons = app.get(&format!("/Shows/{show}/Seasons")).await;
    let season = str(&named(&seasons, "Season 1")["Id"]);
    let (_, body) = app.call(Method::POST, &format!("/UserPlayedItems/{season}"), None).await;
    assert_eq!((&body["Played"], &body["UnplayedItemCount"]), (&json!(true), &json!(0)));
    assert_eq!(app.get(&format!("/Items/{show}")).await["UserData"]["UnplayedItemCount"], 2);
    assert_eq!(names(&app.get("/Shows/NextUp").await), ["Later"]);
    assert_eq!(app.call(Method::POST, &format!("/UserFavoriteItems/{show}"), None).await.0, 400);

    // Or an album.
    let album = str(&app.item("MusicAlbum", "Post").await["Id"]).to_owned();
    let album_state = async |app: &App<'_>| app.get(&format!("/Items/{album}")).await["UserData"].clone();
    let summary =
        |data: &Value| (data["Played"].clone(), data["UnplayedItemCount"].clone(), data["PlayedPercentage"].clone());
    let (all, half, none) = (
        (json!(true), json!(0), json!(100.0)),
        (json!(false), json!(1), json!(50.0)),
        (json!(false), json!(2), json!(0.0)),
    );
    assert_eq!(summary(&album_state(&app).await), none);
    for (method, count, want) in [(Method::POST, 2, &all), (Method::DELETE, 0, &none)] {
        let (status, body) = app.call(method, &format!("/UserPlayedItems/{album}"), None).await;
        assert_eq!((status, &summary(&body)), (200, want));
        assert_eq!(&summary(&album_state(&app).await), want);
        let played = app.get("/Items?Recursive=true&IncludeItemTypes=Audio&IsPlayed=true").await;
        assert_eq!(played["TotalRecordCount"], count);
    }
    // One track of two, in a list of albums, and only for the one who heard it.
    let track = str(&app.item("Audio", "Hyperballad").await["Id"]).to_owned();
    s.member().await;
    let guest = App::sign_in(&s, "guest").await;
    assert_eq!(app.call(Method::POST, &format!("/UserPlayedItems/{track}"), None).await.1["Played"], true);
    let albums = app.get("/Items?Recursive=true&IncludeItemTypes=MusicAlbum").await;
    assert_eq!(summary(&named(&albums, "Post")["UserData"]), half);
    assert_eq!(summary(&named(&albums, "Moon Safari")["UserData"]).0, false);
    assert_eq!(summary(&album_state(&guest).await), none);
    assert_eq!(app.call(Method::DELETE, &format!("/UserPlayedItems/{track}"), None).await.1["Played"], false);
    for unknown in ["f".repeat(32), format!("{}0fff", &film[..28]), format!("{}0fff", &album[..28])] {
        assert_eq!(app.call(Method::POST, &format!("/UserPlayedItems/{unknown}"), None).await.0, 404, "{unknown}");
    }

    let plays = async || find(&s.get("/music/tracks").await["items"], "Hyperballad")["play_count"].clone();
    let heard = |secs: f64| json!({ "ItemId": track, "PositionTicks": secs * TICKS });
    app.report("/Sessions/Playing", heard(0.0)).await;
    // Skipped before a note was heard, which is not the same as not saying where it was.
    app.report("/Sessions/Playing/Stopped", heard(0.0)).await;
    app.report("/Sessions/Playing/Stopped", heard(0.1)).await;
    assert_eq!(plays().await, 0);
    app.report("/Sessions/Playing/Stopped", heard(0.9)).await;
    assert_eq!(plays().await, 1);
    app.report("/Sessions/Playing/Stopped", json!({ "ItemId": track })).await;
    assert_eq!(plays().await, 2);
    assert_eq!(app.call(Method::POST, &format!("/UserFavoriteItems/{track}"), None).await.1["IsFavorite"], true);
    assert_eq!(app.call(Method::DELETE, &format!("/UserPlayedItems/{track}"), None).await.1["PlayCount"], 0);
    assert_eq!(plays().await, 0);

    for (id, status) in [("f".repeat(32), 404), (String::new(), 404)] {
        let body = json!({ "ItemId": id, "PositionTicks": TICKS });
        assert_eq!(app.call(Method::POST, "/Sessions/Playing/Progress", Some(body)).await.0, status, "{id}");
    }
    for path in ["/Sessions/Capabilities", "/Sessions/Capabilities/Full", "/Sessions/Playing/Ping?playSessionId=abc"] {
        app.report(path, json!({})).await;
    }
    assert_eq!(app.get("/Sessions").await[0]["UserName"], "admin");
}

// --- Playback -----------------------------------------------------------------------

#[tokio::test]
async fn files_and_subtitles_are_played_directly() {
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let film = str(&app.item("Movie", "Alien").await["Id"]).to_owned();
    let info = app.get(&format!("/Items/{film}/PlaybackInfo?userId={{me}}")).await;
    let source = &info["MediaSources"][0];
    assert_eq!((str(&info["PlaySessionId"]).len(), &source["Container"]), (32, &json!("mkv")));
    assert_eq!((&source["SupportsDirectPlay"], source.get("TranscodingUrl")), (&json!(true), None));

    // The link works by itself: players do not send the headers of the app.
    let url = str(&source["DirectStreamUrl"]);
    let request = s.http.get(format!("{}{url}", s.url)).header(header::RANGE, "bytes=2-4");
    let part = request.send().await.unwrap();
    assert_eq!((part.status().as_u16(), header(&part, header::CONTENT_RANGE)), (206, "bytes 2-4/10"));
    assert_eq!(header(&part, header::CACHE_CONTROL), "no-store");
    assert_eq!(part.text().await.unwrap(), "234");
    for path in [format!("/Videos/{film}/stream?static=true"), format!("/videos/{film}/stream.mkv")] {
        assert_eq!(plain(&s, Method::GET, &path).await.status(), 401, "{path}");
        let head = app.request(Method::HEAD, &path).send().await.unwrap();
        assert_eq!((head.status().as_u16(), header(&head, header::CONTENT_LENGTH)), (200, "10"), "{path}");
        assert_eq!(app.request(Method::GET, &path).send().await.unwrap().text().await.unwrap(), "0123456789");
    }
    let download = app.request(Method::GET, &format!("/Items/{film}/Download")).send().await.unwrap();
    let disposition = header(&download, header::CONTENT_DISPOSITION);
    assert_eq!(disposition, "attachment; filename*=UTF-8''alien.1979.mkv");
    for path in [format!("/Videos/{film}/nonsense"), format!("/Videos/{}/stream", "f".repeat(32))] {
        assert_eq!(app.status(Method::GET, &path).await, 404, "{path}");
    }

    let streams = source["MediaStreams"].as_array().unwrap();
    let subtitle = streams.iter().find(|stream| stream["Type"] == "Subtitle").unwrap();
    assert_eq!((&subtitle["DeliveryMethod"], &subtitle["IsExternal"]), (&json!("External"), &json!(true)));
    let url = str(&subtitle["DeliveryUrl"]);
    let vtt = plain(&s, Method::GET, url).await;
    assert!(header(&vtt, header::CONTENT_TYPE).starts_with("text/vtt"));
    let vtt = vtt.text().await.unwrap();
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nBonjour &amp; <i>salut</i>"), "{vtt}");
    let srt = plain(&s, Method::GET, &url.replace("/0/Stream.vtt", "/Stream.srt")).await;
    assert_eq!(srt.text().await.unwrap(), format!("{SRT}\n"));
    let without = url.split_once('?').unwrap().0;
    assert_eq!(plain(&s, Method::GET, without).await.status(), 401);
    for wrong in [without.replace("Stream.vtt", "Stream.exe"), without.replace("Subtitles/", "Subtitles/9")] {
        assert_eq!(app.status(Method::GET, &wrong).await, 404, "{wrong}");
    }

    let test = app.request(Method::GET, "/Playback/BitrateTest?Size=200000").send().await.unwrap();
    assert_eq!(test.bytes().await.unwrap().len(), 200_000);
    assert_eq!(app.status(Method::GET, "/Playback/BitrateTest?Size=100000001").await, 400);

    let track = str(&app.item("Audio", "Hyperballad").await["Id"]).to_owned();
    for path in [
        format!("/Audio/{track}/stream?static=true"),
        format!("/Audio/{track}/stream.wav"),
        format!("/Audio/{track}/universal?Container=mp3,wav,flac&MaxStreamingBitrate=140000000"),
    ] {
        let response = app.request(Method::GET, &path).header(header::RANGE, "bytes=0-3").send().await.unwrap();
        assert_eq!((response.status().as_u16(), header(&response, header::CONTENT_TYPE)), (206, "audio/wav"), "{path}");
        assert_eq!(response.text().await.unwrap(), "RIFF", "{path}");
    }
}

#[tokio::test]
async fn clients_are_told_when_nothing_can_be_done() {
    let s = Server::ready(
        Server::with_args(&["--ffmpeg", "/nonexistent/ffmpeg", "--ffprobe", "/nonexistent/ffprobe"]).await,
    )
    .await;
    s.write("films/Heat (1995).mkv", "x");
    s.library("movies", "films").await;
    let app = App::sign_in(&s, "admin").await;
    let film = str(&app.item("Movie", "Heat").await["Id"]).to_owned();
    let mp4_only = json!({ "DeviceProfile": { "DirectPlayProfiles": [{ "Type": "Video", "Container": "mp4" }] } });
    let (_, info) = app.call(Method::POST, &format!("/Items/{film}/PlaybackInfo"), Some(mp4_only)).await;
    assert_eq!((&info["ErrorCode"], &info["MediaSources"]), (&json!("NoCompatibleStream"), &json!([])));
    assert_eq!(app.status(Method::GET, &format!("/Videos/{film}/main.m3u8")).await, 503);
    assert_eq!(app.status(Method::GET, &format!("/Videos/{film}/stream")).await, 200);
}

/// The links in a playlist.
fn links(playlist: &str) -> Vec<&str> {
    playlist.lines().filter(|line| !line.starts_with('#')).collect()
}

/// When the first picture or sound of a segment is to be played.
async fn start_of(s: &Server, bytes: &[u8]) -> f64 {
    let path = s.dir.path().join(format!("{:x}.ts", rand::random::<u64>()));
    tokio::fs::write(&path, bytes).await.unwrap();
    let probe = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts_time", "-of", "csv=p=0"])
        .arg(&path)
        .output()
        .unwrap();
    let times = String::from_utf8(probe.stdout).unwrap();
    let times = times.lines().filter_map(|line| line.trim_matches(',').parse::<f64>().ok());
    times.reduce(f64::min).expect("a picture")
}

#[tokio::test]
async fn videos_are_transcoded_from_wherever_the_player_jumps_to() {
    if !has_ffmpeg() {
        return;
    }
    let s = Server::new().await;
    let picture = ["-f", "lavfi", "-i", "testsrc=s=320x180:r=10:d=61", "-f", "lavfi", "-i", "sine=d=61"];
    let codecs = ["-c:v", "mpeg4", "-q:v", "20", "-c:a", "ac3", "-shortest"];
    ffmpeg(&[&picture[..], &codecs[..]].concat(), &s.media().join("films/Test (2020).mkv"));
    s.library("movies", "films").await;
    s.member().await;
    let (app, guest) = (App::sign_in(&s, "admin").await, App::sign_in(&s, "guest").await);
    let film = str(&app.item("Movie", "Test").await["Id"]).to_owned();

    let profile = json!({
        "MaxStreamingBitrate": 120_000_000,
        "DirectPlayProfiles": [{ "Type": "Video", "Container": "mp4,mov", "VideoCodec": "h264", "AudioCodec": "aac" }],
        "TranscodingProfiles": [{ "Type": "Video", "Container": "ts", "Protocol": "hls", "Conditions": null }],
        "SubtitleProfiles": [{ "Format": "vtt", "Method": "External" }],
    });
    let request = json!({ "UserId": app.user, "DeviceProfile": profile, "StartTimeTicks": 0, "AudioStreamIndex": 1 });
    let (status, info) = app.call(Method::POST, &format!("/Items/{film}/PlaybackInfo"), Some(request)).await;
    let source = &info["MediaSources"][0];
    assert_eq!(
        (status, &source["SupportsDirectPlay"], &source["SupportsTranscoding"]),
        (200, &json!(false), &json!(true))
    );
    assert_eq!((&source["TranscodingSubProtocol"], &source["TranscodingContainer"]), (&json!("hls"), &json!("ts")));

    // From here on without headers, like AVPlayer.
    let base = format!("{}/Videos/{film}/", s.url);
    let fetch = async |url: String| {
        let response = s.http.get(&url).send().await.unwrap();
        assert_eq!(response.status(), 200, "{url}");
        assert_eq!(header(&response, header::CACHE_CONTROL), "no-store");
        response.bytes().await.unwrap()
    };
    let text = async |url: String| String::from_utf8(fetch(url).await.to_vec()).unwrap();
    let master = text(format!("{}{}", s.url, str(&source["TranscodingUrl"]))).await;
    let [variant] = links(&master)[..] else { panic!("{master}") };
    let playlist = text(format!("{base}{variant}")).await;
    let segments = links(&playlist);
    assert_eq!(segments.len(), 16, "{playlist}");
    assert!(playlist.contains("#EXT-X-ENDLIST") && s.app.transcoder.active_jobs() == 0);
    // Asking again does not make another stream.
    assert_eq!(text(format!("{base}{variant}")).await, playlist);

    let first = fetch(format!("{base}{}", segments[0])).await;
    assert_eq!(first[0], 0x47);
    let origin = start_of(&s, &first).await;
    for number in [1, 13, 14, 15, 5, 6, 0] {
        let start = start_of(&s, &fetch(format!("{base}{}", segments[number])).await).await - origin;
        assert!((start - number as f64 * 4.0).abs() < 0.3, "segment {number} starts at {start}");
        assert!(s.app.transcoder.active_jobs() <= 1);
    }

    // Several at once, in any order.
    for numbers in [vec![0, 1, 2], vec![13, 12], vec![10, 2, 14, 5]] {
        let urls = numbers.iter().map(|number| format!("{base}{}", segments[*number]));
        for (number, bytes) in numbers.iter().zip(join_all(urls.map(&fetch)).await) {
            let start = start_of(&s, &bytes).await - origin;
            assert!((start - *number as f64 * 4.0).abs() < 0.3, "segment {number} of {numbers:?} starts at {start}");
        }
    }

    // Nobody else gets anything, and neither does another film's path.
    let session = segments[0].split('/').nth(1).unwrap();
    let segment = format!("/Videos/{film}/hls/{session}/0.ts");
    assert_eq!(plain(&s, Method::GET, &segment).await.status(), 401);
    assert_eq!(guest.status(Method::GET, &segment).await, 404);
    assert_eq!(app.status(Method::GET, &segment).await, 200);
    for bad in ["16.ts", "x.ts", "0.mp4", "index.m3u8", "..%2F..%2Fbopfin.db"] {
        assert_eq!(app.status(Method::GET, &format!("/Videos/{film}/hls/{session}/{bad}")).await, 404, "{bad}");
    }

    let play_session = str(&info["PlaySessionId"]);
    let stop = format!("/Videos/ActiveEncodings?deviceId=device-1&playSessionId={play_session}");
    assert_eq!(guest.status(Method::DELETE, &stop).await, 204);
    assert_eq!(app.status(Method::GET, &segment).await, 200);
    assert_eq!(app.status(Method::DELETE, &stop).await, 204);
    assert_eq!((app.status(Method::GET, &segment).await, s.app.transcoder.active_jobs()), (404, 0));

    // The end of playback is the end of the transcode as well.
    let playlist = text(format!("{base}{variant}")).await;
    fetch(format!("{base}{}", links(&playlist)[0])).await;
    let report = json!({ "ItemId": film, "PositionTicks": 12.0 * TICKS, "PlaySessionId": play_session });
    app.report("/Sessions/Playing/Stopped", report).await;
    assert_eq!(s.app.transcoder.active_jobs(), 0);
    assert_eq!(app.get(&format!("/Items/{film}")).await["UserData"]["PlaybackPositionTicks"], 120_000_000);
}

#[tokio::test]
async fn music_is_converted_when_the_player_cannot_play_it() {
    if !has_ffmpeg() {
        return;
    }
    let s = collection().await;
    let app = App::sign_in(&s, "admin").await;
    let track = str(&app.item("Audio", "Hyperballad").await["Id"]).to_owned();
    let profile = json!({ "DeviceProfile": { "DirectPlayProfiles": [{ "Type": "Audio", "Container": "mp3,aac" }] } });
    let (_, info) = app.call(Method::POST, &format!("/Items/{track}/PlaybackInfo"), Some(profile)).await;
    let source = &info["MediaSources"][0];
    assert_eq!((&source["SupportsDirectPlay"], &source["TranscodingSubProtocol"]), (&json!(false), &json!("http")));
    let link = str(&source["TranscodingUrl"]).to_owned();
    for (path, mime) in [
        (link, "audio/aac"),
        (format!("/Audio/{track}/universal?Container=mp3,aac&AudioCodec=aac&api_key={}", app.token), "audio/aac"),
        (
            format!("/Audio/{track}/universal?Container=opus,mp3&AudioCodec=opus&api_key={}", app.token),
            "audio/ogg; codecs=opus",
        ),
        (format!("/Audio/{track}/stream?MaxStreamingBitrate=64000&api_key={}", app.token), "audio/aac"),
    ] {
        let head = plain(&s, Method::HEAD, &path).await;
        assert_eq!((head.status().as_u16(), header(&head, header::CONTENT_TYPE)), (200, mime), "{path}");
        let response = plain(&s, Method::GET, &path).await;
        assert_eq!((response.status().as_u16(), header(&response, header::CONTENT_TYPE)), (200, mime), "{path}");
        let bytes = response.bytes().await.unwrap();
        let signature: &[u8] = if mime == "audio/aac" { &[0xFF, 0xF1] } else { b"OggS" };
        assert!(bytes.starts_with(signature) && bytes.len() > 100, "{path}: {} bytes", bytes.len());
    }
}

/// What FFmpeg says about a file: the codec and height of its first stream, and its length.
async fn probe(s: &Server, bytes: &[u8]) -> (String, i64, f64) {
    let path = s.dir.path().join(format!("{:x}", rand::random::<u64>()));
    tokio::fs::write(&path, bytes).await.unwrap();
    // Decoded, because not everything that is written on the go says how long it is.
    let entries = "stream=codec_name,height:frame=best_effort_timestamp_time";
    let args = ["-v", "error", "-select_streams", "0", "-show_entries", entries, "-of", "json"];
    let output = tokio::process::Command::new("ffprobe").args(args).arg(&path).output().await.unwrap();
    let info: Value = serde_json::from_slice(&output.stdout).unwrap();
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    let times = info["frames"].as_array().unwrap_or_else(|| panic!("no frames: {errors}")).iter();
    let times: Vec<f64> = times.filter_map(|f| f["best_effort_timestamp_time"].as_str()?.parse().ok()).collect();
    let length = times.iter().copied().fold(0.0, f64::max) - times.iter().copied().fold(f64::MAX, f64::min);
    let stream = &info["streams"][0];
    (str(&stream["codec_name"]).to_owned(), stream["height"].as_i64().unwrap_or(0), length)
}

/// A server with twelve seconds of music in a lossless format, and its id.
async fn with_track() -> (Server, String) {
    let s = Server::new().await;
    let args = ["-f", "lavfi", "-i", "anoisesrc=d=12:a=0.3:r=44100", "-ac", "2", "-c:a", "flac"];
    ffmpeg(&args, &s.media().join("music/Air/Moon/01 - Noise.flac"));
    s.library("music", "music").await;
    let app = App::sign_in(&s, "admin").await;
    let track = str(&app.item("Audio", "Noise").await["Id"]).to_owned();
    (s, track)
}

/// All links in an HLS playlist, beginning with the initialization segment if there is one.
fn all_links(playlist: &str) -> Vec<&str> {
    let init = playlist.lines().find_map(|line| line.strip_prefix("#EXT-X-MAP:URI=\"")?.strip_suffix('"'));
    init.into_iter().chain(links(playlist)).collect()
}

/// Finamp 1.0.2 streams by building this link itself, for each setting that it offers.
#[tokio::test]
async fn finamp_streams_music_in_every_format_it_offers() {
    if !has_ffmpeg() {
        return;
    }
    let (s, track) = with_track().await;
    let token = App::sign_in(&s, "admin").await.token;
    let base = format!("{}/Audio/{track}/", s.url);
    let get = async |url: &str| {
        let response = s.http.get(url).send().await.unwrap();
        assert_eq!(response.status(), 200, "{url}");
        let mime = header(&response, header::CONTENT_TYPE).to_owned();
        (mime, response.bytes().await.unwrap())
    };
    for (number, (codec, container, more, mime, want)) in [
        ("aac", "ts", "&audioBitRate=128000", "video/mp2t", "aac"),
        ("aac", "mp4", "&audioBitRate=64000&maxAudioChannels=2", "audio/mp4", "aac"),
        ("opus", "mp4", "&audioBitRate=128000", "audio/mp4", "opus"),
        ("flac", "mp4", "", "audio/mp4", "flac"),
        // FFmpeg's encoder for Vorbis is experimental, and MPEG-TS has no place for it.
        ("vorbis", "ts", "&audioBitRate=128000", "video/mp2t", "aac"),
        ("vorbis", "mp4", "&audioBitRate=128000", "audio/mp4", "aac"),
    ]
    .into_iter()
    .enumerate()
    {
        let session = format!("0b9ec2a0-1c1e-4c5f-9f0f-00000000000{number}");
        let url = format!(
            "{base}main.m3u8?ApiKey={token}&audioCodec={codec}&playSessionId={session}&audioSampleRate=44100\
             &segmentContainer={container}{more}"
        );
        let (playlist_mime, playlist) = get(&url).await;
        assert_eq!(playlist_mime, "application/vnd.apple.mpegurl");
        let playlist = String::from_utf8(playlist.to_vec()).unwrap();
        assert!(playlist.contains("#EXT-X-PLAYLIST-TYPE:VOD") && playlist.contains("#EXT-X-ENDLIST"), "{playlist}");
        assert_eq!(links(&playlist).len(), 3, "{playlist}");
        // Players fetch what they need all at once, and without any headers.
        let urls: Vec<String> = all_links(&playlist).iter().map(|link| format!("{base}{link}")).collect();
        let parts = join_all(urls.iter().map(|url| get(url))).await;
        assert!(parts.iter().all(|(actual, _)| actual == mime), "{codec} in {container}");
        let whole: Vec<u8> = parts.iter().flat_map(|(_, bytes)| bytes.to_vec()).collect();
        let (actual, _, length) = probe(&s, &whole).await;
        assert_eq!(actual, want, "{codec} in {container}");
        assert!((length - 12.0).abs() < 0.2, "{codec} in {container}: {length} s");
    }
    assert_eq!(plain(&s, Method::GET, &format!("/Audio/{track}/main.m3u8?audioCodec=aac")).await.status(), 401);
    let too_little = format!("{base}main.m3u8?ApiKey={token}&audioCodec=aac&audioBitRate=1");
    assert_eq!(s.http.get(too_little).send().await.unwrap().status(), 400);

    // The setting for no conversion at all.
    let original = plain(&s, Method::GET, &format!("/Items/{track}/File?ApiKey={token}")).await;
    assert_eq!((original.status().as_u16(), header(&original, header::ACCEPT_RANGES)), (200, "bytes"));
    let file = std::fs::read(s.media().join("music/Air/Moon/01 - Noise.flac")).unwrap();
    assert_eq!(original.bytes().await.unwrap(), file);
}

#[tokio::test]
async fn music_streams_end_with_playback_and_can_be_repeated() {
    if !has_ffmpeg() {
        return;
    }
    let (s, track) = with_track().await;
    s.member().await;
    let (app, guest) = (App::sign_in(&s, "admin").await, App::sign_in(&s, "guest").await);
    let folders = || std::fs::read_dir(s.dir.path().join("data/transcodes")).unwrap().count();
    let playlist = format!("/Audio/{track}/main.m3u8?audioCodec=aac&playSessionId=abc&segmentContainer=ts");
    let open = async || {
        let text = app.request(Method::GET, &playlist).send().await.unwrap().text().await.unwrap();
        format!("/Audio/{track}/{}", links(&text)[0])
    };
    let segment = open().await;
    assert_eq!(app.status(Method::GET, &segment).await, 200);
    assert_eq!(open().await, segment);
    assert_eq!(guest.status(Method::GET, &segment).await, 404);
    assert_eq!(folders(), 1);

    let stopped = json!({ "ItemId": track, "PositionTicks": 12.0 * TICKS, "PlaySessionId": "abc" });
    app.report("/Sessions/Playing/Stopped", stopped.clone()).await;
    wait_until("the segments are gone", || folders() == 0).await;
    assert_eq!(s.app.transcoder.active_jobs(), 0);
    // On repeat, a player goes back to the first segment without asking for the playlist.
    assert_eq!(app.status(Method::GET, &segment).await, 200);
    assert_eq!(app.status(Method::DELETE, "/Videos/ActiveEncodings?playSessionId=abc").await, 204);
    assert_eq!(app.status(Method::GET, &segment).await, 404);
    wait_until("the segments are gone", || folders() == 0).await;

    // Deleting the file as an admin also ends playback on another user's device.
    let text = guest.request(Method::GET, &playlist).send().await.unwrap().text().await.unwrap();
    let segment = format!("/Audio/{track}/{}", links(&text)[0]);
    assert_eq!(guest.status(Method::GET, &segment).await, 200);
    let id = &s.get("/music/tracks").await["items"][0]["id"];
    s.delete(&format!("/music/tracks/{}", str(id))).await;
    assert_eq!(guest.status(Method::GET, &segment).await, 404);
    wait_until("the deleted track's segments are gone", || folders() == 0).await;
}

async fn wait_until(what: &str, is_true: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_true() {
        assert!(Instant::now() < deadline, "{what}: never happened");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// `Container` is what the player can play. What to convert to is another matter.
#[tokio::test]
async fn universal_links_lead_to_the_requested_format() {
    if !has_ffmpeg() {
        return;
    }
    let (s, track) = with_track().await;
    let token = App::sign_in(&s, "admin").await.token;
    for (query, mime, codec) in [
        // Finamp's downloads, which name no container.
        ("transcodingContainer=aac&audioCodec=aac&audioBitRate=128000", "audio/aac", "aac"),
        ("transcodingContainer=mp3&audioCodec=mp3&audioBitRate=128000&maxAudioChannels=2", "audio/mpeg", "mp3"),
        ("transcodingContainer=ogg&audioCodec=opus&audioBitRate=96000", "audio/ogg; codecs=opus", "opus"),
        ("container=&transcodingContainer=mp4&audioCodec=aac", "audio/mp4", "aac"),
        ("container=mp3,aac&transcodingContainer=mp3&audioCodec=mp3", "audio/mpeg", "mp3"),
        // The container alone does not make it playable.
        ("container=flac|alac,mp3&transcodingContainer=mp3&audioCodec=mp3", "audio/mpeg", "mp3"),
        ("container=flac&maxStreamingBitrate=320000&transcodingContainer=ts&audioCodec=aac", "video/mp2t", "aac"),
        ("container=flac|flac&transcodingContainer=mp3&audioCodec=mp3&audioBitRate=64000", "audio/flac", "flac"),
        ("container=mp3,flac&transcodingContainer=mp3&audioCodec=mp3", "audio/flac", "flac"),
        ("", "audio/flac", "flac"),
    ] {
        for name in ["universal", "Universal"] {
            let url = format!("/Audio/{track}/{name}?{query}&ApiKey={token}");
            let response = plain(&s, Method::GET, &url).await;
            assert_eq!((response.status().as_u16(), header(&response, header::CONTENT_TYPE)), (200, mime), "{query}");
            let (actual, _, length) = probe(&s, &response.bytes().await.unwrap()).await;
            assert_eq!(actual, codec, "{query}");
            assert!((length - 12.0).abs() < 0.2, "{query}: {length} s");
        }
    }
    for (query, status) in [
        ("transcodingContainer=wma&audioCodec=wmav2", 415),
        ("transcodingContainer=mp3&audioCodec=opus", 415),
        ("transcodingContainer=mp3&audioCodec=mp3&audioBitRate=1", 400),
    ] {
        let url = format!("/Audio/{track}/universal?{query}&ApiKey={token}");
        assert_eq!(plain(&s, Method::GET, &url).await.status(), status, "{query}");
    }
    let query = "container=mp3&transcodingContainer=ts&transcodingProtocol=hls&audioCodec=aac";
    let playlist = plain(&s, Method::GET, &format!("/Audio/{track}/universal?{query}&ApiKey={token}")).await;
    assert_eq!(header(&playlist, header::CONTENT_TYPE), "application/vnd.apple.mpegurl");
    let playlist = playlist.text().await.unwrap();
    let segment = plain(&s, Method::GET, &format!("/Audio/{track}/{}", links(&playlist)[0])).await;
    assert_eq!((segment.status().as_u16(), header(&segment, header::CONTENT_TYPE)), (200, "video/mp2t"));
}

/// Follows a link from `PlaybackInfo` to the media playlist: its bandwidth and what is in it.
async fn follow(s: &Server, url: &str) -> (u64, Vec<String>) {
    let text = async |url: &str| {
        let response = plain(s, Method::GET, url).await;
        assert_eq!(response.status(), 200, "{url}");
        response.text().await.unwrap()
    };
    let base = url.split_once("master.m3u8").expect("a master playlist").0;
    let master = text(url).await;
    let bandwidth = master.split_once("BANDWIDTH=").unwrap().1;
    let bandwidth = bandwidth.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    let playlist = text(&format!("{base}{}", links(&master)[0])).await;
    (bandwidth, all_links(&playlist).iter().map(|link| format!("{base}{link}")).collect())
}

async fn fetch(s: &Server, url: &str) -> Vec<u8> {
    let response = plain(s, Method::GET, url).await;
    assert_eq!(response.status(), 200, "{url}");
    response.bytes().await.unwrap().to_vec()
}

/// What `PlaybackManager` of Jellyfin for Android TV 0.20.3 sends, shortened to what matters.
fn android_tv(id: &str, transcoding: Value, direct_play: Value, more: Value) -> Value {
    let mut request = json!({
        "MediaSourceId": id, "StartTimeTicks": 0, "EnableDirectStream": true, "EnableDirectPlay": true,
        "EnableTranscoding": null, "AllowVideoStreamCopy": true, "AllowAudioStreamCopy": true,
        "AutoOpenLiveStream": true, "AlwaysBurnInSubtitleWhenTranscoding": false,
        "DeviceProfile": {
            "Name": "AndroidTV-Default", "MaxStreamingBitrate": 100_000_000, "MaxStaticBitrate": 100_000_000,
            "DirectPlayProfiles": direct_play, "TranscodingProfiles": transcoding, "ContainerProfiles": [],
            "CodecProfiles": [{ "Type": "VideoAudio", "Codec": null, "Container": null, "ApplyConditions": [],
                "Conditions": [{ "Condition": "LessThanEqual", "Property": "AudioChannels", "Value": "8",
                                 "IsRequired": false }] }],
            "SubtitleProfiles": [{ "Format": "srt", "Method": "External" }],
        },
    });
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    request
}

#[tokio::test]
async fn conversions_match_the_device_profile() {
    if !has_ffmpeg() {
        return;
    }
    let s = Server::new().await;
    let picture = ["-f", "lavfi", "-i", "testsrc=s=640x360:r=10:d=9", "-f", "lavfi", "-i", "sine=d=9"];
    let codecs = ["-c:v", "mpeg4", "-q:v", "20", "-c:a", "ac3", "-ac", "6", "-shortest"];
    ffmpeg(&[&picture[..], &codecs[..]].concat(), &s.media().join("films/Test (2020).mkv"));
    s.library("movies", "films").await;
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=9", "-c:a", "flac"], &s.media().join("music/Air/Moon/01 - Tone.flac"));
    s.library("music", "music").await;
    let app = App::sign_in(&s, "admin").await;
    let film = str(&app.item("Movie", "Test").await["Id"]).to_owned();
    let track = str(&app.item("Audio", "Tone").await["Id"]).to_owned();
    let info = async |id: &str, request: Value| {
        let (status, info) = app.call(Method::POST, &format!("/Items/{id}/PlaybackInfo"), Some(request)).await;
        assert_eq!(status, 200, "{info}");
        info
    };
    let hls = |kind: &str, container: &str, video: &str, audio: &str| {
        json!({ "Type": kind, "Context": "Streaming", "Protocol": "hls", "Container": container, "VideoCodec": video,
                "AudioCodec": audio, "MaxAudioChannels": null, "CopyTimestamps": false, "Conditions": [],
                "EnableSubtitlesInManifest": true })
    };
    let ts = json!([hls("Video", "ts", "h264", "aac,ac3,eac3,mp3"), hls("Audio", "ts", "", "aac")]);
    let mp4_only = json!([{ "Type": "Video", "Container": "mp4", "VideoCodec": "h264", "AudioCodec": "aac" }]);
    let everything = json!([{ "Type": "Video", "Container": "mkv", "VideoCodec": "mpeg4", "AudioCodec": "ac3" }]);

    // The app builds the link to the file itself.
    let played = info(&film, android_tv(&film, ts.clone(), everything.clone(), json!({}))).await;
    let source = &played["MediaSources"][0];
    assert_eq!((&source["SupportsDirectPlay"], source.get("TranscodingUrl")), (&json!(true), None));
    assert_eq!(source["SupportsTranscoding"], true);
    // Downmixing on: the file has six channels.
    let downmixed = android_tv(&film, ts.clone(), everything.clone(), json!({ "MaxAudioChannels": 2 }));
    // Playback of the file failed, so the app asks again.
    let refused = json!({ "EnableDirectPlay": false, "EnableDirectStream": false });
    for request in [
        downmixed,
        android_tv(&film, ts.clone(), mp4_only.clone(), json!({})),
        android_tv(&film, ts.clone(), everything.clone(), refused),
    ] {
        let played = info(&film, request).await;
        let source = &played["MediaSources"][0];
        // Otherwise it would insist on a link that is not there.
        assert_eq!((&source["SupportsDirectPlay"], &source["SupportsDirectStream"]), (&json!(false), &json!(false)));
        assert_eq!((&source["TranscodingSubProtocol"], &source["TranscodingContainer"]), (&json!("hls"), &json!("ts")));
        let (_, parts) = follow(&s, str(&source["TranscodingUrl"])).await;
        assert_eq!(parts.len(), 3);
        assert_eq!(probe(&s, &fetch(&s, &parts[0]).await).await.0, "h264");
    }
    let played = info(&track, android_tv(&track, ts.clone(), json!([]), json!({}))).await;
    let source = &played["MediaSources"][0];
    assert_eq!((&source["TranscodingSubProtocol"], &source["TranscodingContainer"]), (&json!("hls"), &json!("ts")));
    let (bandwidth, parts) = follow(&s, str(&source["TranscodingUrl"])).await;
    assert!(bandwidth < 400_000, "{bandwidth}");
    let whole: Vec<u8> = join_all(parts.iter().map(|part| fetch(&s, part))).await.concat();
    let (codec, _, length) = probe(&s, &whole).await;
    assert_eq!((codec.as_str(), length.round()), ("aac", 9.0));

    // Swiftfin with the player of the system only takes fragmented MP4.
    let mp4 = json!([hls("Video", "mp4", "hevc,h264", "aac,ac3,alac,eac3,flac")]);
    let played = info(&film, android_tv(&film, mp4, mp4_only.clone(), json!({}))).await;
    let source = &played["MediaSources"][0];
    assert_eq!((&source["TranscodingSubProtocol"], &source["TranscodingContainer"]), (&json!("hls"), &json!("mp4")));
    let (_, parts) = follow(&s, str(&source["TranscodingUrl"])).await;
    assert!(parts[0].contains("/init.mp4") && parts[1].contains("/0.m4s"), "{parts:?}");
    // From the end to the beginning, so that every segment is from another session.
    let mut pieces = Vec::new();
    for part in parts.iter().rev() {
        pieces.insert(0, fetch(&s, part).await);
    }
    let (codec, height, length) = probe(&s, &pieces.concat()).await;
    assert_eq!((codec.as_str(), height), ("h264", 360));
    assert!((length - 9.0).abs() < 0.3, "{length}");

    // Nothing that can be made for these.
    for (id, transcoding) in [
        (&film, json!([])),
        (&film, json!([hls("Video", "ts", "hevc", "aac")])),
        (&film, json!([hls("Video", "ts", "h264", "dts")])),
        (&film, json!([hls("Audio", "ts", "", "aac")])),
        (&film, json!([{ "Type": "Video", "Protocol": "http", "Container": "webm", "VideoCodec": "vp9" }])),
        (&track, json!([hls("Video", "ts", "h264", "aac")])),
        (&track, json!([{ "Type": "Audio", "Protocol": "http", "Container": "wma", "AudioCodec": "wmav2" }])),
    ] {
        let played = info(id, android_tv(id, transcoding.clone(), mp4_only.clone(), json!({}))).await;
        assert_eq!((&played["ErrorCode"], &played["MediaSources"]), (&json!("NoCompatibleStream"), &json!([])));
    }
    let hopeless = android_tv(&film, ts, everything, json!({ "MaxStreamingBitrate": 1 }));
    assert_eq!(info(&film, hopeless).await["ErrorCode"], "NoCompatibleStream");
}

/// Noise is the worst that can happen to an encoder.
#[tokio::test]
async fn slow_connections_get_no_more_than_they_can_take() {
    if !has_ffmpeg() {
        return;
    }
    let s = Server::new().await;
    let noise = "nullsrc=s=640x360:r=25:d=12,geq=random(1)*255:128:128";
    let sound = "anoisesrc=d=12";
    let codecs = ["-c:v", "mpeg2video", "-q:v", "8", "-c:a", "mp2", "-ac", "2", "-shortest"];
    let inputs = ["-f", "lavfi", "-i", noise, "-f", "lavfi", "-i", sound];
    ffmpeg(&[&inputs[..], &codecs[..]].concat(), &s.media().join("films/Noise (2020).mkv"));
    s.library("movies", "films").await;
    let app = App::sign_in(&s, "admin").await;
    let film = str(&app.item("Movie", "Noise").await["Id"]).to_owned();
    let info = async |bitrate: u64| {
        let request = json!({ "MaxStreamingBitrate": bitrate });
        app.call(Method::POST, &format!("/Items/{film}/PlaybackInfo"), Some(request)).await.1
    };
    for (max, height) in [(256_000, 240), (420_000, 240), (720_000, 360), (1_500_000, 360)] {
        let info = info(max).await;
        let (bandwidth, parts) = follow(&s, str(&info["MediaSources"][0]["TranscodingUrl"])).await;
        assert!(bandwidth <= max && bandwidth * 10 >= max * 9, "{bandwidth} of {max}");
        for part in &parts {
            let segment = fetch(&s, part).await;
            let actual = segment.len() as u64 * 8 / 4;
            assert!(actual <= bandwidth, "{actual} of {bandwidth} for {max}");
            assert_eq!(probe(&s, &segment).await.1, height, "{max}");
        }
    }
    for max in [1, 100_000] {
        let info = info(max).await;
        assert_eq!((&info["ErrorCode"], &info["MediaSources"]), (&json!("NoCompatibleStream"), &json!([])), "{max}");
        let link = format!("/Videos/{film}/master.m3u8?MaxStreamingBitrate={max}");
        assert_eq!(app.status(Method::GET, &link).await, 400, "{max}");
    }

    // Opus audio HLS stays strictly within the advertised bandwidth even on white noise.
    ffmpeg(
        &["-f", "lavfi", "-i", "anoisesrc=d=12", "-c:a", "flac"],
        &s.media().join("music/Noise/Lab/01 - Static.flac"),
    );
    s.library("music", "music").await;
    let track = str(&app.item("Audio", "Static").await["Id"]).to_owned();
    let url = format!("/Audio/{track}/main.m3u8?audioCodec=opus&maxStreamingBitrate=64000&playSessionId=opus64");
    let playlist = app.request(Method::GET, &url).send().await.unwrap().text().await.unwrap();
    let parts = links(&playlist);
    assert!(parts.len() >= 3, "{playlist}");
    for part in parts.iter().filter(|p| p.ends_with(".m4s")) {
        let segment =
            app.request(Method::GET, &format!("/Audio/{track}/{part}")).send().await.unwrap().bytes().await.unwrap();
        let actual = segment.len() as u64 * 8 / 4;
        assert!(actual <= 64_000, "Opus segment {part} exceeded 64 kbps budget: {actual} bps");
    }
}

// --- Several requests at once -------------------------------------------------------

/// A server whose encoder is a script, with a film of 80 seconds and the path of its stream.
#[cfg(unix)]
async fn with_encoder(tools: &tempfile::TempDir, hls: &str) -> (Server, String) {
    let ffmpeg = fake_ffmpeg(&tools.path().join("ffmpeg"), hls);
    let s = Server::with_args(&["--ffmpeg", &ffmpeg, "--ffprobe", "/nope/ffprobe"]).await.ready().await;
    s.write("films/Heat (1995).mp4", "x");
    s.write("films/Heat (1995).nfo", "<movie><title>Heat</title><runtime>2</runtime></movie>");
    s.library("movies", "films").await;
    s.settings(json!({ "transcode_hw_accel": "none" })).await;
    let app = App::sign_in(&s, "admin").await;
    let film = str(&app.item("Movie", "Heat").await["Id"]).to_owned();
    let url = format!("/Videos/{film}/main.m3u8?PlaySessionId=abc");
    let playlist = app.request(Method::GET, &url).send().await.unwrap().text().await.unwrap();
    assert_eq!(links(&playlist).len(), 30, "{playlist}");
    let stream = format!("/Videos/{film}/{}", links(&playlist)[0].strip_suffix("0.ts").unwrap());
    (s, stream)
}

/// Writes segments that contain nothing but their own number in the playlist, one after the other.
#[cfg(unix)]
const SLOW_ENCODER: &str = r#"start=0
while [ $# -gt 0 ]; do
    if [ "$1" = -ss ]; then start=${2%%.*}; fi
    shift
done
n=$((start / 4)); i=0
sleep 0.1
while [ $n -lt 30 ]; do
    name=$(printf 'seg_%05d.ts' $i)
    echo $n > "$dir/tmp"; mv "$dir/tmp" "$dir/$name"
    if [ $i = 0 ]; then echo "$header" > "$dir/tmp"; mv "$dir/tmp" "$dir/index.m3u8"; fi
    n=$((n + 1)); i=$((i + 1))
    sleep 0.03
done
echo '#EXT-X-ENDLIST' >> "$dir/index.m3u8""#;

/// Everybody gets the segment they asked for, whatever that does to the sessions of the others.
#[cfg(unix)]
#[tokio::test]
async fn parallel_requests_do_not_take_segments_from_each_other() {
    let tools = tempfile::tempdir().unwrap();
    let (s, stream) = with_encoder(&tools, SLOW_ENCODER).await;
    let app = App::sign_in(&s, "admin").await;
    let get = async |number: u32| {
        let response = app.request(Method::GET, &format!("{stream}{number}.ts")).send().await.unwrap();
        (number, response.status().as_u16(), response.text().await.unwrap())
    };
    for order in [
        vec![0, 1, 2, 3, 4, 5],
        // Backwards, both within one buffer and far apart.
        vec![13, 12],
        vec![13, 12, 11, 10],
        // Somebody who cannot decide where to go.
        vec![20, 3, 27, 9, 15, 0],
        vec![5, 25, 6, 26, 7, 27, 8, 28],
        vec![7, 7, 7, 7],
    ] {
        for (number, status, text) in join_all(order.iter().map(|number| get(*number))).await {
            assert_eq!((status, text.trim()), (200, &*number.to_string()), "{number} of {order:?}");
        }
        assert!(s.app.transcoder.active_jobs() <= 1, "{order:?}");
    }
    // Requests that arrive while others are already waiting.
    let staggered = [2u32, 18, 4, 17, 1].iter().enumerate().map(async |(at, number)| {
        tokio::time::sleep(Duration::from_millis(60 * at as u64)).await;
        get(*number).await
    });
    for (number, status, text) in join_all(staggered).await {
        assert_eq!((status, text.trim()), (200, &*number.to_string()), "{number}");
    }
    assert_eq!(app.status(Method::GET, &format!("{stream}30.ts")).await, 404);
}

/// An encoder that never gets anywhere is stopped at once, not when it runs out of time.
#[cfg(unix)]
#[tokio::test]
async fn an_encoder_can_be_stopped_while_it_is_starting() {
    let tools = tempfile::tempdir().unwrap();
    let started = tools.path().join("started");
    let hls = format!("echo $$ >> '{}'\nexec sleep 60", started.display());
    let pids = || std::fs::read_to_string(&started).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let is_running = |pid: &str| {
        let status = std::process::Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status();
        status.unwrap().success()
    };
    for by_report in [false, true] {
        let (s, stream) = with_encoder(&tools, &hls).await;
        let app = App::sign_in(&s, "admin").await;
        let before = pids().len();
        let segments = ["0.ts", "1.ts", "9.ts"].map(|name| format!("{stream}{name}"));
        let requests = join_all(segments.iter().map(|path| app.status(Method::GET, path)));
        let stop = async {
            wait_until("the encoder starts", || pids().len() > before).await;
            let at = Instant::now();
            if by_report {
                let film = str(&app.item("Movie", "Heat").await["Id"]).to_owned();
                let report = json!({ "ItemId": film, "PositionTicks": 0, "PlaySessionId": "abc" });
                app.report("/Sessions/Playing/Stopped", report).await;
            } else {
                assert_eq!(app.status(Method::DELETE, "/Videos/ActiveEncodings?playSessionId=abc").await, 204);
            }
            assert_eq!(s.app.transcoder.active_jobs(), 0);
            at.elapsed()
        };
        let (statuses, took) = tokio::join!(requests, stop);
        assert_eq!(statuses, [404, 404, 404]);
        assert!(took < Duration::from_secs(5), "{took:?}");
        // None of those who were waiting in line started another one.
        let mine = pids().split_off(before);
        assert_eq!(mine.len(), 1);
        wait_until("the encoder is gone", || !is_running(&mine[0])).await;
        assert_eq!(app.status(Method::GET, &segments[0]).await, 404);
    }
}

/// Stopping audio playback cancels every pending/queued segment read without restarting FFmpeg,
/// while keeping the stream open so a subsequent repeat-playback request succeeds.
#[cfg(unix)]
#[tokio::test]
async fn audio_stop_cancels_pending_reads_and_allows_repeat_playback() {
    if !has_ffmpeg() {
        return;
    }
    let tools = tempfile::tempdir().unwrap();
    let started = tools.path().join("started");
    let fast_flag = tools.path().join("fast");
    let hls = format!(
        "echo $$ >> '{}'\nif [ -f '{}' ]; then\n  echo seg0 > \"$dir/tmp\"; mv \"$dir/tmp\" \"$dir/seg_00000.ts\"\n  printf '%s\\n#EXT-X-ENDLIST\\n' \"$header\" > \"$dir/tmp\"; mv \"$dir/tmp\" \"$dir/index.m3u8\"\nelse\n  exec sleep 60\nfi",
        started.display(),
        fast_flag.display(),
    );
    let ffmpeg_bin = fake_ffmpeg(&tools.path().join("ffmpeg"), &hls);
    let s = Server::with_args(&["--ffmpeg", &ffmpeg_bin]).await.ready().await;
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=12", "-c:a", "flac"], &s.media().join("music/Air/Moon/01 - Repeat.flac"));
    s.library("music", "music").await;
    let app = App::sign_in(&s, "admin").await;
    let track = str(&app.item("Audio", "Repeat").await["Id"]).to_owned();
    let url = format!("/Audio/{track}/main.m3u8?audioCodec=aac&segmentContainer=ts&playSessionId=rep1");
    let playlist = app.request(Method::GET, &url).send().await.unwrap().text().await.unwrap();
    let seg0 = format!("/Audio/{track}/{}", links(&playlist)[0]);
    let seg1 = format!("/Audio/{track}/{}", links(&playlist)[1]);
    let seg2 = format!("/Audio/{track}/{}", links(&playlist)[2]);
    let pids = || std::fs::read_to_string(&started).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();

    let requests = join_all([&seg0, &seg1, &seg2].map(|path| app.status(Method::GET, path)));
    let stop = async {
        wait_until("audio encoder starts", || !pids().is_empty()).await;
        let report = json!({ "ItemId": track, "PositionTicks": 0, "PlaySessionId": "rep1" });
        app.report("/Sessions/Playing/Stopped", report).await;
    };
    let (statuses, ()) = tokio::join!(requests, stop);
    assert_eq!(statuses, [404, 404, 404]);
    // None of the pending/queued reads restarted FFmpeg.
    assert_eq!(pids().len(), 1);
    assert_eq!(s.app.transcoder.active_jobs(), 0);

    // Explicitly requesting repeat playback on the same playlist starts fresh and succeeds.
    std::fs::write(&fast_flag, "1").unwrap();
    let repeat = app.request(Method::GET, &seg0).send().await.unwrap();
    assert_eq!(repeat.status(), 200);
    assert_eq!(repeat.text().await.unwrap().trim(), "seg0");
    assert_eq!(pids().len(), 2);
}

// --- Everything else ----------------------------------------------------------------

#[tokio::test]
async fn the_web_interface_and_its_api_are_where_they_were() {
    let s = Server::new().await;
    let index = plain(&s, Method::GET, "/").await;
    let html_type = header(&index, header::CONTENT_TYPE).to_owned();
    assert!(html_type.starts_with("text/html"), "{html_type}");
    let html = index.text().await.unwrap();
    let start = html.find("/assets/").or(html.find("assets/")).expect("a script or stylesheet");
    let asset = html[start..].split('"').next().unwrap().trim_start_matches('/');
    assert_eq!(plain(&s, Method::GET, &format!("/{asset}")).await.status(), 200);
    for path in ["/movies/12", "/login", "/settings"] {
        assert_eq!(plain(&s, Method::GET, path).await.text().await.unwrap(), html, "{path}");
    }
    assert_eq!(plain(&s, Method::GET, "/api/v1/system/status").await.status(), 200);
    // Only Jellyfin's paths may be spelled in any way. These are none of the API's, nor any of
    // Jellyfin's, so they are pages of the web interface like every other unknown path.
    for path in ["/API/v1/system/status", "/API/V1/USERS", "/Api/v1/auth/me"] {
        let response = plain(&s, Method::GET, path).await;
        assert_eq!((response.status().as_u16(), header(&response, header::CONTENT_TYPE)), (200, html_type.as_str()));
        assert_eq!(response.text().await.unwrap(), html, "{path}");
    }
    let unknown = plain(&s, Method::GET, "/api/v1/users/me").await;
    assert!(matches!(unknown.status().as_u16(), 401 | 404 | 405), "{}", unknown.status());
    let missing = plain(&s, Method::GET, "/LiveTv/Channels").await;
    assert_eq!(missing.status(), 404);
    assert_eq!(missing.json::<Value>().await.unwrap()["error"]["code"], "not_found");
}
