//! Configuration and the state shared by all request handlers.

use std::{
    net::SocketAddr,
    ops::Deref,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};

use anyhow::Context;
use ed25519_dalek::VerifyingKey;
use parking_lot::RwLock;
use sable_core_ext::network::SubnetMatcher;
use tokio::sync::Semaphore;

use crate::{
    airplay::AirplayLinks,
    artwork::ArtStore,
    auth::LoginLimiter,
    db::Db,
    ffmpeg::{Ffmpeg, HwAccel},
    jellyfin::Jellyfin,
    providers,
    scanner::ScanManager,
    settings::{HwAccelSetting, Settings},
    shuffle::ShuffleStore,
    supporter,
    transcoder::Transcoder,
};

/// Name of an environment variable: `BOPFIN_*`, or `SABLE_*` from before the rename when only
/// that one is set.
macro_rules! var {
    ($name:literal) => {
        preferred_var(concat!("BOPFIN_", $name), concat!("SABLE_", $name))
    };
}

fn preferred_var(name: &'static str, legacy: &'static str) -> &'static str {
    let is_set = |name| std::env::var_os(name).is_some();
    if !is_set(name) && is_set(legacy) { legacy } else { name }
}

/// `name` in `dir`, unless only its predecessor from before the rename is there.
fn existing_or<'a>(dir: &Path, name: &'a str, legacy: &'a str) -> &'a str {
    if !dir.join(name).exists() && dir.join(legacy).exists() { legacy } else { name }
}

#[derive(Clone, Debug, clap::Parser)]
#[command(name = "bopfin", version, about)]
pub struct Config {
    #[command(subcommand)]
    pub command: Option<Command>,
    /// Host name or IP address to listen on.
    #[arg(long, global = true, env = var!("HOST"), default_value = "0.0.0.0")]
    pub host: String,
    #[arg(long, global = true, env = var!("PORT"), default_value_t = 8096)]
    pub port: u16,
    /// Full address to listen on, such as 127.0.0.1:8096. Overrides host and port.
    #[arg(long, global = true, env = var!("BIND"))]
    pub bind: Option<SocketAddr>,
    /// Where the database, artwork and transcodes are kept.
    #[arg(long, global = true, env = var!("DATA_DIR"),
        default_value = existing_or(Path::new(""), "bopfin-data", "sable-data"))]
    pub data_dir: PathBuf,
    /// Serve the web interface from this folder instead of the embedded one.
    #[arg(long, global = true, env = var!("WEB_DIR"))]
    pub web_dir: Option<PathBuf>,
    #[arg(long, global = true, env = var!("FFMPEG"), default_value = "ffmpeg")]
    pub ffmpeg: PathBuf,
    #[arg(long, global = true, env = var!("FFPROBE"), default_value = "ffprobe")]
    pub ffprobe: PathBuf,
    /// Seconds after which an unused video transcode is stopped.
    #[arg(long, global = true, env = var!("TRANSCODE_IDLE_SECS"), default_value_t = 120, hide = true)]
    pub transcode_idle_secs: u64,
    #[arg(long, global = true, env = var!("TMDB_API_URL"), default_value = providers::TMDB_API_URL, hide = true)]
    pub tmdb_api_url: String,
    #[arg(long, global = true, env = var!("TMDB_IMAGE_URL"), default_value = providers::TMDB_IMAGE_URL, hide = true)]
    pub tmdb_image_url: String,
    /// Fetch posters, backdrops and descriptions online without an API key (true or false).
    /// Overrides the setting of the same name.
    #[arg(long, global = true, env = var!("ONLINE_METADATA"), value_parser = clap::builder::BoolishValueParser::new())]
    pub online_metadata: Option<bool>,
    #[arg(long, global = true, env = var!("TVMAZE_API_URL"), default_value = providers::TVMAZE_URL, hide = true)]
    pub tvmaze_api_url: String,
    #[arg(long, global = true, env = var!("IMDB_SUGGEST_URL"), default_value = providers::IMDB_SUGGEST_URL, hide = true)]
    pub imdb_suggest_url: String,
    #[arg(long, global = true, env = var!("WIKIPEDIA_API_URL"), default_value = providers::WIKIPEDIA_URL, hide = true)]
    pub wikipedia_api_url: String,
    #[arg(long, global = true, env = var!("ANILIST_API_URL"), default_value = providers::ANILIST_URL, hide = true)]
    pub anilist_api_url: String,
    /// Reverse proxies whose X-Forwarded-For header is believed, as comma-separated addresses
    /// and CIDR networks, such as 127.0.0.0/8,::1,172.16.0.0/12. Empty to trust none.
    #[arg(long, global = true, env = var!("TRUSTED_PROXIES"), default_value = "127.0.0.0/8,::1",
        value_parser = crate::auth::parse_trusted_proxies)]
    pub trusted_proxies: SubnetMatcher,
    /// The Ed25519 public key that Supporter Keys are verified against, as 64 hexadecimal
    /// digits. Only tests have a reason to change it.
    #[arg(long, global = true, env = "BOPFIN_SUPPORTER_PUBKEY", default_value = supporter::DEFAULT_PUBKEY_HEX,
        value_parser = supporter::parse_pubkey, hide = true)]
    pub supporter_pubkey: VerifyingKey,
}

#[derive(Clone, Copy, Debug, PartialEq, clap::Subcommand)]
pub enum Command {
    /// Run the server; also what happens without a command.
    Serve,
}

impl Config {
    /// The address to listen on, as `host:port`.
    pub fn address(&self) -> String {
        if let Some(bind) = self.bind {
            return bind.to_string();
        }
        let host = self.host.trim_matches(['[', ']']);
        if host.contains(':') { format!("[{host}]:{}", self.port) } else { format!("{host}:{}", self.port) }
    }
}

/// Creates a folder only its owner can look into. One that exists keeps its permissions: they
/// may have been chosen on purpose, and it may hold more than what belongs to Bopfin.
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(path) {
        Err(_) if path.is_dir() => Ok(()),
        result => result,
    }
}

/// Creates an empty file only its owner can read, unless it exists. SQLite takes that for an
/// empty database, and gives its `-wal` and `-shm` files the same permissions.
fn create_private_file(path: &Path) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(path) {
        Err(err) if err.kind() != std::io::ErrorKind::AlreadyExists => Err(err),
        _ => Ok(()),
    }
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

pub struct Inner {
    pub config: Config,
    pub db: Db,
    pub settings: RwLock<Settings>,
    pub ffmpeg: Ffmpeg,
    pub artwork: ArtStore,
    pub scan: ScanManager,
    pub shuffle: ShuffleStore,
    pub airplay: AirplayLinks,
    pub transcoder: Transcoder,
    pub jellyfin: Jellyfin,
    pub login_limiter: LoginLimiter,
    /// Argon2 is memory-hard on purpose; this bounds how much of it runs at once.
    pub password_slots: Arc<Semaphore>,
    pub audio_slots: Arc<Semaphore>,
    pub subtitle_slots: Semaphore,
    detected_accel: OnceLock<HwAccel>,
}

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        let data = &config.data_dir;
        create_private_dir(data).with_context(|| format!("creating {}", data.display()))?;
        let db = data.join(existing_or(data, "bopfin.db", "sable.db"));
        create_private_file(&db).with_context(|| format!("creating {}", db.display()))?;
        let db = Db::open(&db)?;
        let mut settings = Settings::load(&*db.conn()?)?;
        settings.verify_supporter(&config.supporter_pubkey);
        let jellyfin = Jellyfin::load(&*db.conn()?)?;
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        Ok(Self(Arc::new(Inner {
            settings: RwLock::new(settings),
            ffmpeg: Ffmpeg::detect(&config.ffmpeg, &config.ffprobe),
            artwork: ArtStore::open(data.join("artwork"))?,
            scan: ScanManager::default(),
            shuffle: ShuffleStore::default(),
            airplay: AirplayLinks::default(),
            transcoder: Transcoder::new(data.join("transcodes"), Duration::from_secs(config.transcode_idle_secs))?,
            jellyfin,
            login_limiter: LoginLimiter::default(),
            password_slots: Arc::new(Semaphore::new(cores.clamp(1, 4))),
            audio_slots: Arc::new(Semaphore::new((cores * 2).max(8))),
            subtitle_slots: Semaphore::new(2),
            detected_accel: OnceLock::new(),
            db,
            config,
        })))
    }

    /// Whether posters and descriptions are looked up online without an API key.
    pub fn online_metadata(&self) -> bool {
        self.config.online_metadata.unwrap_or_else(|| self.settings.read().online_metadata)
    }

    /// The encoder family to use right now; may block while detection runs.
    pub fn hw_accel(&self) -> HwAccel {
        let setting = self.settings.read().transcode_hw_accel;
        match setting {
            HwAccelSetting::Fixed(accel) => accel,
            HwAccelSetting::Auto => *self.detected_accel.get_or_init(|| {
                let accel = self.ffmpeg.detect_hw_accel();
                tracing::info!("hardware encoding: {}", accel.as_str());
                accel
            }),
        }
    }

    /// Like [`Self::hw_accel`], but reports `None` while detection is still running.
    pub fn known_hw_accel(&self) -> HwAccel {
        match self.settings.read().transcode_hw_accel {
            _ if !self.ffmpeg.available => HwAccel::None,
            HwAccelSetting::Fixed(accel) => accel,
            HwAccelSetting::Auto => self.detected_accel.get().copied().unwrap_or(HwAccel::None),
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    fn parse(args: &[&str]) -> Config {
        Config::try_parse_from(["bopfin"].iter().chain(args)).unwrap()
    }

    #[test]
    fn options_work_before_and_after_the_command() {
        assert_eq!((parse(&[]).command, parse(&["serve"]).command), (None, Some(Command::Serve)));
        for args in [["--port", "9000", "serve"], ["serve", "--port", "9000"]] {
            assert_eq!(parse(&args).port, 9000, "{args:?}");
        }
    }

    #[test]
    fn builds_the_address() {
        for (args, address) in [
            (&["--host", "localhost"][..], "localhost:8096"),
            (&["--host", "::1", "--port", "1"], "[::1]:1"),
            (&["--host", "[::]"], "[::]:8096"),
            (&["--port", "1", "--bind", "127.0.0.1:2"], "127.0.0.1:2"),
        ] {
            assert_eq!(parse(args).address(), address);
        }
    }

    #[test]
    fn trusted_proxies_default_to_this_machine() {
        let loopback = |config: &Config| {
            ["127.0.0.1", "127.9.9.9", "::1"].iter().all(|ip| config.trusted_proxies.matches(ip.parse().unwrap()))
        };
        let config = parse(&[]);
        assert!(loopback(&config));
        assert!(!config.trusted_proxies.matches("172.17.0.1".parse().unwrap()));
        let config = parse(&["--trusted-proxies", "127.0.0.0/8,::1,172.16.0.0/12"]);
        assert!(loopback(&config) && config.trusted_proxies.matches("172.17.0.1".parse().unwrap()));
        assert!(!parse(&["--trusted-proxies", ""]).trusted_proxies.matches("127.0.0.1".parse().unwrap()));
        assert!(Config::try_parse_from(["bopfin", "--trusted-proxies", "10.0.0.0/99"]).is_err());
    }

    #[test]
    fn online_metadata_can_be_forced_either_way() {
        assert_eq!(parse(&[]).online_metadata, None);
        for (value, want) in [("false", false), ("0", false), ("true", true), ("yes", true)] {
            assert_eq!(parse(&["--online-metadata", value]).online_metadata, Some(want), "{value}");
        }
        assert!(Config::try_parse_from(["bopfin", "--online-metadata", "maybe"]).is_err());
    }

    #[test]
    fn supporter_keys_are_checked_against_the_built_in_public_key() {
        assert_eq!(parse(&[]).supporter_pubkey, supporter::default_pubkey());
        let other = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        assert_eq!(hex::encode(parse(&["--supporter-pubkey", other]).supporter_pubkey.to_bytes()), other);
        assert!(Config::try_parse_from(["bopfin", "--supporter-pubkey", "abcd"]).is_err());
    }

    #[test]
    fn keeps_using_files_from_before_the_rename() {
        let dir = tempfile::tempdir().unwrap();
        let name = || existing_or(dir.path(), "bopfin.db", "sable.db");
        assert_eq!(name(), "bopfin.db");
        std::fs::write(dir.path().join("sable.db"), "").unwrap();
        assert_eq!(name(), "sable.db");
        std::fs::write(dir.path().join("bopfin.db"), "").unwrap();
        assert_eq!(name(), "bopfin.db");
    }
}
