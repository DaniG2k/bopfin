//! Bopfin: an ultra-fast, self-hosted media server.

pub mod airplay;
pub mod api;
pub mod artwork;
pub mod auth;
pub mod db;
pub mod error;
pub mod extract;
pub mod ffmpeg;
pub mod jellyfin;
pub mod models;
pub mod nfo;
pub mod parser;
pub mod paths;
pub mod providers;
pub mod queries;
pub mod scanner;
pub mod server;
pub mod settings;
pub mod shuffle;
pub mod state;
pub mod streaming;
pub mod subtitles;
pub mod supporter;
pub mod tmdb;
pub mod transcoder;
pub mod web;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
