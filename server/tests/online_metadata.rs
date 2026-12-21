//! Posters, backdrops and descriptions without an API key, against stand-ins for TVMaze, IMDb,
//! Wikipedia and AniList. Nothing here reaches the internet.

mod common;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use axum::{
    Json, Router,
    extract::{Path, Query, Request},
    middleware::{self, Next},
    response::Redirect,
    routing::{get, post},
};
use common::{JPEG, Server, find, str};
use reqwest::Method;
use serde_json::{Value, json};

/// A distinct JPEG for every picture, so that it is clear which one was stored.
fn jpeg(tag: u8) -> Vec<u8> {
    [JPEG, &[tag]].concat()
}

const SHOW_POSTER: u8 = 1;
const SHOW_BACKGROUND: u8 = 2;
const REMAKE_POSTER: u8 = 3;
const STILL_1: u8 = 4;
const STILL_2: u8 = 5;
const STILL_3: u8 = 6;
const HEAT_POSTER: u8 = 7;
const RANMA_MOVIE_POSTER: u8 = 8;
const RANMA_BANNER: u8 = 9;
const LOCAL_POSTER: u8 = 10;
const LOCAL_STILL: u8 = 11;

#[derive(Clone, Default)]
struct Mock {
    url: String,
    /// Every request, by path and query.
    log: Arc<Mutex<Vec<String>>>,
    /// TVMaze knows about Ranma ½ only once this is set.
    knows_ranma: Arc<AtomicBool>,
    /// Where IMDb's poster for "Evil" points.
    evil_url: String,
}

impl Mock {
    async fn start(evil_url: &str) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock = Mock {
            url: format!("http://{}", listener.local_addr().unwrap()),
            knows_ranma: Arc::new(AtomicBool::new(true)),
            evil_url: evil_url.to_owned(),
            ..Default::default()
        };
        let router = mock.router();
        tokio::spawn(async move { axum::serve(listener, router).await });
        mock
    }

    fn requests(&self) -> usize {
        self.log.lock().unwrap().len()
    }

    fn requested(&self, prefix: &str) -> usize {
        self.log.lock().unwrap().iter().filter(|path| path.starts_with(prefix)).count()
    }

    fn args(&self) -> Vec<String> {
        let u = &self.url;
        [
            ("--tvmaze-api-url", format!("{u}/tvmaze")),
            ("--imdb-suggest-url", format!("{u}/imdb")),
            ("--wikipedia-api-url", format!("{u}/wiki")),
            ("--anilist-api-url", format!("{u}/anilist")),
        ]
        .into_iter()
        .flat_map(|(name, value)| [name.to_owned(), value])
        .collect()
    }

    fn router(&self) -> Router {
        type Params = Query<std::collections::HashMap<String, String>>;
        let img = |name: &str| format!("{}/img/{name}", self.url);
        let m = self.clone();
        let search = move |Query(q): Params| {
            let m = m.clone();
            async move {
                let remake = json!({ "show": { "id": 78213, "name": "Ranma1/2", "premiered": "2024-10-06",
                    "image": { "original": format!("{}/img/remake.jpg", m.url) } } });
                let original = json!({ "show": { "id": 2072, "name": "Ranma ½", "premiered": "1989-04-15",
                    "summary": "<p><b>Ranma Saotome</b> turns into a girl in cold water &amp; back in hot.</p>",
                    "rating": { "average": 8.1 }, "genres": ["Comedy", "Anime"] } });
                let known = q["q"] == "Ranma ½" && m.knows_ranma.load(Ordering::Relaxed);
                Json(if known { json!([remake, original]) } else { json!([]) })
            }
        };
        let images = json!([
            { "type": "poster", "main": false, "resolutions": { "original": { "url": img("small.jpg"), "width": 210 } } },
            { "type": "poster", "main": true, "resolutions": { "original": { "url": img("poster.jpg"), "width": 680 } } },
            { "type": "background", "main": true, "resolutions": { "original": { "url": img("background.jpg"), "width": 1920 } } }
        ]);
        let episodes = json!([
            { "season": 1, "number": 1, "name": "Here's Ranma", "summary": "<p>A boy &amp; a girl.</p>",
              "image": { "medium": img("still1-small.jpg"), "original": img("still1.jpg") } },
            { "season": 1, "number": 2, "name": "School Is No Place for Romance", "summary": "<p>Second.</p>",
              "image": { "original": img("still2.jpg") } },
            { "season": 1, "number": 3, "name": "A Sudden Storm of Love", "summary": "<p>Third.</p>",
              "image": { "original": img("still3.jpg") } }
        ]);
        let m = self.clone();
        let imdb = move |Path(file): Path<String>| {
            let m = m.clone();
            async move {
                let image = |name: &str| json!({ "imageUrl": format!("{}/img/{name}", m.url), "width": 2000 });
                let d = match file.trim_end_matches(".json") {
                    "heat 1995" => json!([
                        { "l": "Best Of", "s": "Editorial", "i": image("list._V1_.jpg") },
                        { "l": "Heat", "qid": "movie", "y": 1986, "i": image("old._V1_.jpg") },
                        { "l": "Heat", "qid": "movie", "y": 1995, "i": image("heat._V1_.jpg") }
                    ]),
                    "ranma ½ - nihao my concubine 1992" => json!([
                        { "l": "Ranma 1/2: Nihao My Concubine", "qid": "movie", "y": 1992, "i": image("ranma-movie._V1_.jpg") }
                    ]),
                    "bounce 2000" => {
                        json!([{ "l": "Bounce", "qid": "movie", "y": 2000, "i": image("bounce._V1_.jpg") }])
                    }
                    "evil 2000" => json!([
                        { "l": "Evil", "qid": "movie", "y": 2000, "i": { "imageUrl": format!("{}/steal._V1_.jpg", m.evil_url) } }
                    ]),
                    _ => json!([]),
                };
                Json(json!({ "d": d }))
            }
        };
        let summary = |Path(page): Path<String>| async move {
            match page.as_str() {
                "Heat_(1995_film)" => Json(json!({ "type": "standard", "title": "Heat (1995 film)",
                    "description": "1995 film by Michael Mann",
                    "extract": "Heat is a 1995 American crime film written and directed by Michael Mann." })),
                _ => {
                    Json(json!({ "type": "standard", "title": page, "description": "Topic", "extract": "Not a film." }))
                }
            }
        };
        let m = self.clone();
        let anilist = move |Json(body): Json<Value>| {
            let m = m.clone();
            async move {
                let media = if body["variables"]["search"] == "Ranma ½ - Nihao My Concubine" {
                    json!([{ "title": { "romaji": "Ranma 1/2: Chuugoku Nekonron Daikessen!", "english": "Ranma ½ - Nihao My Concubine" },
                        "format": "MOVIE", "startDate": { "year": 1992 },
                        "bannerImage": format!("{}/img/banner.jpg", m.url), "description": "Ranma and friends.<br>(Source: X)" }])
                } else {
                    json!([])
                };
                Json(json!({ "data": { "Page": { "media": media } } }))
            }
        };
        let picture = |tag: u8| get(move || async move { jpeg(tag) });
        let evil = format!("{}/steal.jpg", self.evil_url);
        let log = self.log.clone();
        Router::new()
            .route("/tvmaze/search/shows", get(search))
            .route("/tvmaze/shows/2072/images", get(move || async move { Json(images) }))
            .route("/tvmaze/shows/2072/episodes", get(move || async move { Json(episodes) }))
            .route("/imdb/x/{file}", get(imdb))
            .route("/wiki/api/rest_v1/page/summary/{page}", get(summary))
            .route("/wiki/w/api.php", get(|| async { Json(json!({ "query": { "search": [] } })) }))
            .route("/anilist", post(anilist))
            .route("/img/poster.jpg", picture(SHOW_POSTER))
            .route("/img/background.jpg", picture(SHOW_BACKGROUND))
            .route("/img/remake.jpg", picture(REMAKE_POSTER))
            .route("/img/still1.jpg", picture(STILL_1))
            .route("/img/still2.jpg", picture(STILL_2))
            .route("/img/still3.jpg", picture(STILL_3))
            // Only the resized posters exist.
            .route("/img/heat._V1_QL85_UX900_.jpg", picture(HEAT_POSTER))
            .route("/img/ranma-movie._V1_QL85_UX900_.jpg", picture(RANMA_MOVIE_POSTER))
            .route("/img/banner.jpg", picture(RANMA_BANNER))
            // An allowed host that sends the download elsewhere.
            .route("/img/bounce._V1_QL85_UX900_.jpg", get(move || async move { Redirect::temporary(&evil) }))
            .layer(middleware::from_fn(move |request: Request, next: Next| {
                let log = log.clone();
                async move {
                    log.lock().unwrap().push(request.uri().to_string());
                    next.run(request).await
                }
            }))
    }
}

/// A host that is not on the list: nothing may ever be fetched from it.
async fn evil_host(hits: Arc<Mutex<usize>>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new().fallback(move || {
        *hits.lock().unwrap() += 1;
        async { jpeg(99) }
    });
    tokio::spawn(async move { axum::serve(listener, router).await });
    url
}

async fn server(mock: &Mock, extra: &[&str]) -> Server {
    let args = mock.args();
    let args: Vec<&str> = args.iter().map(String::as_str).chain(extra.iter().copied()).collect();
    Server::with_args(&args).await.ready().await
}

/// The picture behind an artwork address, or `None`.
async fn picture(s: &Server, url: &Value) -> Option<Vec<u8>> {
    let url = url.as_str()?;
    let response = s.http.get(format!("{}{url}", s.url)).bearer_auth(&s.token).send().await.unwrap();
    assert!(response.status().is_success(), "{url}");
    Some(response.bytes().await.unwrap().to_vec())
}

#[tokio::test(flavor = "multi_thread")]
async fn shows_and_episodes_come_from_tvmaze() {
    let mock = Mock::start("http://127.0.0.1:9").await;
    let s = server(&mock, &["--online-metadata", "true"]).await;
    let dir = "tv/Ranma ½ (1989)/Season 01";
    s.write(&format!("{dir}/Ranma ½ - S01E01.mkv"), "x");
    s.write(&format!("{dir}/Ranma ½ - S01E02 - My Own Name.mkv"), "x");
    s.write(&format!("{dir}/Ranma ½ - S01E03.mkv"), "x");
    s.write(&format!("{dir}/Ranma ½ - S01E03-thumb.jpg"), jpeg(LOCAL_STILL));
    s.library("tv", "tv").await;

    let show = s.get("/shows").await["items"][0].clone();
    assert_eq!(show["title"], "Ranma ½");
    assert_eq!(show["overview"], "Ranma Saotome turns into a girl in cold water & back in hot.");
    assert_eq!((&show["rating"], &show["genres"]), (&json!(8.1), &json!(["Comedy", "Anime"])));
    // The 1989 series, not the 2024 remake that TVMaze ranks first.
    assert_eq!(picture(&s, &show["poster_url"]).await, Some(jpeg(SHOW_POSTER)));
    assert_eq!(picture(&s, &show["backdrop_url"]).await, Some(jpeg(SHOW_BACKGROUND)));
    assert_eq!(mock.requested("/img/remake.jpg"), 0);

    let detail = s.get(&format!("/shows/{}", str(&show["id"]))).await;
    let episodes = detail["seasons"][0]["episodes"].clone();
    let first = &episodes[0];
    assert_eq!((&first["title"], &first["overview"]), (&json!("Here's Ranma"), &json!("A boy & a girl.")));
    assert_eq!(picture(&s, &first["thumb_url"]).await, Some(jpeg(STILL_1)));
    // A real title from the file name stays; the description and still are filled in.
    let second = &episodes[1];
    assert_eq!((&second["title"], &second["overview"]), (&json!("My Own Name"), &json!("Second.")));
    assert_eq!(picture(&s, &second["thumb_url"]).await, Some(jpeg(STILL_2)));
    // A still next to the file wins.
    let third = &episodes[2];
    assert_eq!(third["title"], "A Sudden Storm of Love");
    assert_eq!(picture(&s, &third["thumb_url"]).await, Some(jpeg(LOCAL_STILL)));
    assert_eq!(mock.requested("/img/still3.jpg"), 0);

    let before = mock.requests();
    s.rescan().await;
    assert_eq!(mock.requests(), before, "lookups are not repeated");

    // A new episode is looked up on its own.
    s.write(&format!("{dir}/Ranma ½ - S01E04.mkv"), "x");
    s.rescan().await;
    assert_eq!(mock.requested("/tvmaze/shows/2072/images"), 1);
    assert_eq!(mock.requested("/tvmaze/shows/2072/episodes"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn movies_come_from_imdb_wikipedia_and_anilist() {
    let evil_hits = Arc::new(Mutex::new(0));
    let evil = evil_host(evil_hits.clone()).await;
    let mock = Mock::start(&evil).await;
    let s = server(&mock, &["--online-metadata", "true"]).await;
    s.write("movies/Heat (1995).mkv", "x");
    s.write("movies/Ranma ½ - Nihao My Concubine (1992).mkv", "x");
    s.write("movies/Evil (2000).mkv", "x");
    s.write("movies/Bounce (2000).mkv", "x");
    s.write("movies/Local (2001)/Local (2001).mkv", "x");
    s.write("movies/Local (2001)/poster.jpg", jpeg(LOCAL_POSTER));
    s.write("movies/Local (2001)/Local (2001).nfo", "<movie><title>Local</title><plot>Ours.</plot></movie>");
    s.library("movies", "movies").await;
    let movies = s.get("/movies").await["items"].clone();

    // The suggestion without a kind ("Best Of") is skipped, and the poster is asked for at 900 pixels.
    let heat = find(&movies, "Heat");
    assert_eq!(picture(&s, &heat["poster_url"]).await, Some(jpeg(HEAT_POSTER)));
    assert_eq!(heat["overview"], "Heat is a 1995 American crime film written and directed by Michael Mann.");
    assert_eq!(mock.requested("/img/heat._V1_.jpg") + mock.requested("/img/list"), 0);

    // `½` and `1/2` are the same title; AniList adds a wide banner and a description.
    let ranma = find(&movies, "Ranma ½ - Nihao My Concubine");
    assert_eq!(picture(&s, &ranma["poster_url"]).await, Some(jpeg(RANMA_MOVIE_POSTER)));
    assert_eq!(picture(&s, &ranma["backdrop_url"]).await, Some(jpeg(RANMA_BANNER)));
    assert_eq!(ranma["overview"], "Ranma and friends.");

    // Pictures from hosts that are not on the list are never downloaded.
    let evil_movie = find(&movies, "Evil");
    assert_eq!(evil_movie["poster_url"], Value::Null);
    // Nor when an allowed host redirects there.
    assert_eq!(find(&movies, "Bounce")["poster_url"], Value::Null);
    assert_eq!(mock.requested("/img/bounce"), 1);
    assert_eq!(*evil_hits.lock().unwrap(), 0);

    // What is next to the file always wins, and is not even looked up.
    let local = find(&movies, "Local");
    assert_eq!(picture(&s, &local["poster_url"]).await, Some(jpeg(LOCAL_POSTER)));
    assert_eq!(local["overview"], "Ours.");
    assert_eq!(mock.requested("/imdb/x/local"), 0);
    assert_eq!(s.get("/libraries/scan/status").await["last_error"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_setting_turns_lookups_off() {
    let mock = Mock::start("http://127.0.0.1:9").await;
    // No override on the command line: the setting decides, and it is on by default.
    let s = server(&mock, &[]).await;
    assert_eq!(s.get("/settings").await["online_metadata"], true);
    let (status, body) = s.call(Method::PATCH, "/settings", Some(json!({ "online_metadata": false }))).await;
    assert_eq!((status.as_u16(), &body["online_metadata"]), (200, &json!(false)));
    s.write("tv/Ranma ½ (1989)/Ranma ½ - S01E01.mkv", "x");
    s.library("tv", "tv").await;
    assert_eq!(mock.requests(), 0);
    assert_eq!(s.get("/shows").await["items"][0]["poster_url"], Value::Null);

    s.call(Method::PATCH, "/settings", Some(json!({ "online_metadata": true }))).await;
    s.rescan().await;
    assert!(s.get("/shows").await["items"][0]["poster_url"].is_string());

    // The command line wins over the setting.
    let forced = server(&mock, &["--online-metadata", "false"]).await;
    assert_eq!(forced.get("/settings").await["online_metadata"], true);
    let before = mock.requests();
    forced.write("tv/Ranma ½ (1989)/Ranma ½ - S01E01.mkv", "x");
    forced.library("tv", "tv").await;
    assert_eq!(mock.requests(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn refreshing_metadata_looks_everything_up_again() {
    let mock = Mock::start("http://127.0.0.1:9").await;
    mock.knows_ranma.store(false, Ordering::Relaxed);
    let s = server(&mock, &["--online-metadata", "true"]).await;
    s.write("tv/Ranma ½ (1989)/Ranma ½ - S01E01.mkv", "x");
    let library = s.library("tv", "tv").await;
    assert_eq!(s.get("/shows").await["items"][0]["poster_url"], Value::Null);
    assert_eq!(mock.requested("/tvmaze/search"), 1);

    mock.knows_ranma.store(true, Ordering::Relaxed);
    s.rescan().await;
    assert_eq!(mock.requested("/tvmaze/search"), 1, "a plain scan does not ask again");

    let body = json!({ "library_id": library, "refresh_metadata": true });
    assert_eq!(s.post("/libraries/scan", body).await, json!({ "started": true }));
    s.scanned().await;
    let show = s.get("/shows").await["items"][0].clone();
    assert_eq!(picture(&s, &show["poster_url"]).await, Some(jpeg(SHOW_POSTER)));
    let detail = s.get(&format!("/shows/{}", str(&show["id"]))).await;
    assert_eq!(detail["seasons"][0]["episodes"][0]["title"], "Here's Ranma");

    // Every library at once, too.
    let before = mock.requested("/tvmaze/search");
    s.post("/libraries/scan", json!({ "library_id": null, "refresh_metadata": true })).await;
    s.scanned().await;
    assert_eq!(mock.requested("/tvmaze/search"), before + 1);
    s.fails(
        Method::POST,
        "/libraries/scan",
        Some(json!({ "library_id": "999", "refresh_metadata": true })),
        404,
        "not_found",
    )
    .await;
}
