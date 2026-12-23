//! A real server on a random port with its own data directory.
#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use bopfin_server::{
    server,
    state::{AppState, Config},
};
use clap::Parser;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

pub const PASSWORD: &str = "correct horse battery";
/// The smallest thing the artwork store accepts as a JPEG.
pub const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 1, 2, 3];
pub const PNG: &[u8] = &[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', 9, 9];

pub struct Server {
    pub app: AppState,
    pub url: String,
    pub http: Client,
    pub token: String,
    pub dir: TempDir,
    stop: CancellationToken,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

impl Server {
    pub async fn bare() -> Self {
        Self::with_args(&[]).await
    }

    pub async fn with_args(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let mut args = vec!["bopfin", "--data-dir", data.to_str().unwrap()];
        // Tests never reach out to the internet, unless they bring stand-ins for every source.
        let stand_ins = ["--tvmaze-api-url", "--imdb-suggest-url", "--wikipedia-api-url", "--anilist-api-url"];
        if !extra.contains(&"--online-metadata") && !stand_ins.iter().all(|arg| extra.contains(arg)) {
            args.extend(["--online-metadata", "false"]);
        }
        let config = Config::parse_from(args.iter().chain(extra));
        let app = AppState::new(config).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = CancellationToken::new();
        tokio::spawn(server::serve(app.clone(), listener, stop.clone().cancelled_owned()));
        Self { app, url, http: Client::new(), token: String::new(), dir, stop }
    }

    /// Already set up, with an administrator signed in.
    pub async fn new() -> Self {
        Self::ready(Self::bare().await).await
    }

    pub async fn ready(mut self) -> Self {
        let body = json!({ "username": "admin", "password": PASSWORD, "server_name": "Test" });
        let (status, body) = self.call(Method::POST, "/setup", Some(body)).await;
        assert_eq!(status, 201, "{body}");
        self.token = body["token"].as_str().unwrap().to_owned();
        self
    }

    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let request = self.http.request(method, format!("{}/api/v1{path}", self.url));
        if self.token.is_empty() { request } else { request.bearer_auth(&self.token) }
    }

    pub async fn send(&self, path: &str, headers: &[(&str, &str)]) -> Response {
        let request = self.request(Method::GET, path);
        headers.iter().fold(request, |r, (name, value)| r.header(*name, *value)).send().await.unwrap()
    }

    /// Status and JSON body, `null` when there is none.
    pub async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut request = self.request(method, path);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        (status, serde_json::from_slice(&response.bytes().await.unwrap()).unwrap_or(Value::Null))
    }

    async fn expect(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, body) = self.call(method, path, body).await;
        assert!(status.is_success(), "{path}: {status} {body}");
        body
    }

    pub async fn get(&self, path: &str) -> Value {
        self.expect(Method::GET, path, None).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Value {
        self.expect(Method::POST, path, Some(body)).await
    }

    pub async fn put(&self, path: &str, body: Value) -> Value {
        self.expect(Method::PUT, path, Some(body)).await
    }

    /// Changes some of the server's settings.
    pub async fn settings(&self, patch: Value) {
        self.expect(Method::PATCH, "/settings", Some(patch)).await;
    }

    pub async fn delete(&self, path: &str) -> Value {
        self.expect(Method::DELETE, path, None).await
    }

    /// Asserts that a request fails with this status and error code.
    pub async fn fails(&self, method: Method, path: &str, body: Option<Value>, status: u16, code: &str) {
        let (got, body) = self.call(method, path, body).await;
        assert_eq!((got.as_u16(), body["error"]["code"].as_str()), (status, Some(code)), "{path}: {body}");
        assert!(body["error"]["message"].is_string());
    }

    /// Signs in as another, newly created user.
    pub async fn member(&self) -> Member<'_> {
        self.post("/users", json!({ "username": "guest", "password": PASSWORD, "role": "member" })).await;
        self.member_again().await
    }

    /// Another session of the user that [`Self::member`] created.
    pub async fn member_again(&self) -> Member<'_> {
        let body = self.post("/auth/login", json!({ "username": "guest", "password": PASSWORD })).await;
        Member { server: self, token: body["token"].as_str().unwrap().to_owned() }
    }

    pub fn media(&self) -> PathBuf {
        self.dir.path().join("media")
    }

    /// Writes a file below the media folder.
    pub fn write(&self, rel: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.media().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    /// Adds a library for a subfolder of the media folder and waits for its first scan.
    pub async fn library(&self, kind: &str, folder: &str) -> String {
        let path = self.media().join(folder);
        std::fs::create_dir_all(&path).unwrap();
        let body = self.post("/libraries", json!({ "name": folder, "kind": kind, "path": path })).await;
        self.scanned().await;
        body["library"]["id"].as_str().unwrap().to_owned()
    }

    pub async fn rescan(&self) -> Value {
        assert_eq!(self.post("/libraries/scan", json!({ "library_id": null })).await, json!({ "started": true }));
        self.scanned().await
    }

    pub async fn scanned(&self) -> Value {
        for _ in 0..3000 {
            let status = self.get("/libraries/scan/status").await;
            if status["scanning"] == false {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the scan did not finish");
    }
}

pub struct Member<'a> {
    server: &'a Server,
    pub token: String,
}

impl Member<'_> {
    pub async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let mut request =
            self.server.http.request(method, format!("{}/api/v1{path}", self.server.url)).bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        (status, serde_json::from_slice(&response.bytes().await.unwrap()).unwrap_or(Value::Null))
    }
}

pub fn titles(items: &Value) -> Vec<&str> {
    items.as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap()).collect()
}

pub fn find<'a>(items: &'a Value, title: &str) -> &'a Value {
    let found = items.as_array().unwrap().iter().find(|i| i["title"] == title);
    found.unwrap_or_else(|| panic!("{title} is not in {items}"))
}

pub fn str(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("not a string: {value}"))
}

/// True when FFmpeg is installed; tests that need real media are skipped otherwise.
pub fn has_ffmpeg() -> bool {
    let found = ["ffmpeg", "ffprobe"].iter().all(|bin| Command::new(bin).arg("-version").output().is_ok());
    if !found {
        assert!(std::env::var_os("BOPFIN_REQUIRE_FFMPEG").is_none(), "ffmpeg is not installed");
        eprintln!("skipped: ffmpeg is not installed");
    }
    found
}

/// Creates a media file from FFmpeg arguments.
pub fn ffmpeg(args: &[&str], output: &Path) {
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    let out = Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).arg(output).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Writes an executable shell script and returns its path. Another process does the writing:
/// as long as a file is open for writing anywhere, which includes every child this one happens
/// to be forking right now, it cannot be executed.
#[cfg(unix)]
pub fn script(path: &Path, body: &str) -> String {
    let path = path.to_str().unwrap();
    let write = r#"printf '#!/bin/sh\n%s\n' "$2" > "$1" && chmod +x "$1""#;
    assert!(Command::new("sh").args(["-c", write, "sh", path, body]).status().unwrap().success());
    path.to_owned()
}

/// An FFmpeg whose HLS output is made up by a few lines of shell script, which find the folder
/// in `$dir` and can write `$header`.
#[cfg(unix)]
pub fn fake_ffmpeg(path: &Path, hls: &str) -> String {
    let body = r#"case "$*" in *-encoders*|*-filters*) exit 0;; esac
for last; do :; done
case "$last" in */index.m3u8) ;; *) exit 1;; esac
dir=${last%/*}
header='#EXTM3U
#EXTINF:4.0,
seg_00000.ts'
"#;
    script(path, &format!("{body}{hls}"))
}

/// A second of silence as 16-bit PCM.
pub fn wav() -> Vec<u8> {
    let (rate, data) = (8000u32, vec![0u8; 16_000]);
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([rate, rate * 2].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}
