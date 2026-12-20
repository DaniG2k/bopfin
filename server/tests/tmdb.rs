//! Online lookups against a stand-in for TMDB.

mod common;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{Json, Router, extract::Query, http::StatusCode, routing::get};
use common::{JPEG, PNG, Server, find};
use reqwest::Method;
use serde_json::{Value, json};

async fn fake_tmdb(requests: Arc<AtomicUsize>) -> String {
    type Params = Query<std::collections::HashMap<String, String>>;
    let search = move |Query(q): Params| {
        requests.fetch_add(1, Ordering::Relaxed);
        async move {
            if q["api_key"] != "secret" {
                return (StatusCode::UNAUTHORIZED, Json(json!({})));
            }
            let hit = q["query"] == "Heat" && q["year"] == "1995";
            (StatusCode::OK, Json(json!({ "results": if hit { json!([{ "id": 949 }]) } else { json!([]) } })))
        }
    };
    let details = || async {
        Json(json!({ "id": 949, "overview": "A thief.", "tagline": "A Los Angeles crime saga", "vote_average": 7.9,
            "genres": [{ "id": 1, "name": "Crime" }], "poster_path": "/p.jpg", "backdrop_path": "/b.jpg",
            "release_date": "1995-12-15" }))
    };
    let router = Router::new()
        .route("/search/movie", get(search))
        .route("/movie/949", get(details))
        .route("/w780/p.jpg", get(|| async { JPEG }))
        .route("/w1280/b.jpg", get(|| async { PNG }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    url
}

#[tokio::test(flavor = "multi_thread")]
async fn fills_gaps_once_and_only_with_a_key() {
    let requests = Arc::new(AtomicUsize::new(0));
    let url = fake_tmdb(requests.clone()).await;
    let s = Server::with_args(&["--tmdb-api-url", &url, "--tmdb-image-url", &url]).await.ready().await;
    s.write("movies/Heat (1995).mkv", "x");
    s.write("movies/Home Video (2020).mkv", "x");
    s.write("movies/Home Video (2020).nfo", "<movie><title>Home Video</title><plot>Ours.</plot></movie>");
    s.library("movies", "movies").await;
    assert_eq!(requests.load(Ordering::Relaxed), 0, "nothing may be sent without a key");

    let set_key = |key: &str| s.call(Method::PATCH, "/settings", Some(json!({ "tmdb_api_key": key })));
    set_key("wrong").await;
    let status = s.rescan().await;
    let error = status["last_error"].as_str().unwrap();
    assert!(error.contains("401") && !error.contains("wrong"), "{error}");

    set_key("secret").await;
    assert_eq!(s.rescan().await["last_error"], Value::Null);
    let movies = s.get("/movies").await["items"].clone();
    let heat = find(&movies, "Heat");
    assert_eq!((&heat["overview"], &heat["genres"]), (&json!("A thief."), &json!(["Crime"])));
    assert_eq!((&heat["rating"], &heat["tagline"]), (&json!(7.9), &json!("A Los Angeles crime saga")));
    assert!(heat["poster_url"].is_string() && heat["backdrop_url"].is_string());
    assert_eq!(find(&movies, "Home Video")["overview"], "Ours.");

    let before = requests.load(Ordering::Relaxed);
    s.rescan().await;
    assert_eq!(requests.load(Ordering::Relaxed), before, "lookups are not repeated");
}
