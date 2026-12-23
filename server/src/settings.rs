//! Server settings persisted in the `settings` table.

use ed25519_dalek::VerifyingKey;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{
    error::{ApiError, ApiResult},
    ffmpeg::HwAccel,
    supporter::{self, SupporterInfo},
};

pub const MAX_TRANSCODE_JOBS: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HwAccelSetting {
    Auto,
    #[serde(untagged)]
    Fixed(HwAccel),
}

impl HwAccelSetting {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Fixed(accel) => accel.as_str(),
        }
    }

    fn parse(s: &str) -> Option<Self> {
        if s == "auto" { Some(Self::Auto) } else { HwAccel::parse(s).map(Self::Fixed) }
    }
}

/// The image behind the web interface: one of the bundled backdrops, or one an
/// administrator uploaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundPreset {
    #[default]
    Default,
    Ridge,
    Signal,
    Dunes,
    Tides,
    Afterglow,
    Custom,
}

impl BackgroundPreset {
    const ALL: [Self; 7] =
        [Self::Default, Self::Ridge, Self::Signal, Self::Dunes, Self::Tides, Self::Afterglow, Self::Custom];

    fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Ridge => "ridge",
            Self::Signal => "signal",
            Self::Dunes => "dunes",
            Self::Tides => "tides",
            Self::Afterglow => "afterglow",
            Self::Custom => "custom",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.as_str() == s)
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub server_name: String,
    pub tmdb_api_key: Option<String>,
    pub transcode_hw_accel: HwAccelSetting,
    pub max_transcode_jobs: u32,
    pub background_preset: BackgroundPreset,
    /// The uploaded backdrop in the artwork store. Kept while another preset is chosen,
    /// so that switching back to `custom` needs no new upload.
    pub background_hash: Option<String>,
    /// Posters, backdrops and descriptions from TVMaze, IMDb, Wikipedia and AniList, which
    /// need no API key.
    pub online_metadata: bool,
    /// The Supporter Key as it was activated. Kept even when it does not verify, such as
    /// under another public key, so that nothing is lost.
    pub supporter_key: Option<String>,
    /// What [`Self::supporter_key`] says, once [`Self::verify_supporter`] found it valid.
    pub supporter: Option<SupporterInfo>,
}

/// What `GET /settings` exposes: the API key itself never leaves the server.
#[derive(Debug, Serialize)]
pub struct PublicSettings {
    pub server_name: String,
    pub tmdb_api_key_set: bool,
    pub transcode_hw_accel: HwAccelSetting,
    pub max_transcode_jobs: u32,
    pub background_preset: BackgroundPreset,
    pub background_url: Option<String>,
    /// Whether an uploaded backdrop is kept, chosen or not.
    pub has_custom_background: bool,
    /// Where administrators can see the uploaded backdrop, even while another preset is
    /// chosen and it is not public.
    pub custom_background_url: Option<String>,
    pub online_metadata: bool,
    /// The key itself is never shown again.
    pub supporter: Option<SupporterInfo>,
}

#[derive(Debug, Deserialize)]
pub struct SettingsPatch {
    pub server_name: Option<String>,
    /// An empty string removes the stored key.
    pub tmdb_api_key: Option<String>,
    pub transcode_hw_accel: Option<HwAccelSetting>,
    pub max_transcode_jobs: Option<u32>,
    /// `custom` is only accepted once an image was uploaded.
    pub background_preset: Option<BackgroundPreset>,
    pub online_metadata: Option<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            server_name: "Bopfin".into(),
            tmdb_api_key: None,
            transcode_hw_accel: HwAccelSetting::Auto,
            max_transcode_jobs: 3,
            background_preset: BackgroundPreset::Default,
            background_hash: None,
            online_metadata: true,
            supporter_key: None,
            supporter: None,
        }
    }
}

/// A random value of `N` bytes as hexadecimal digits, made up the first time it is asked for
/// and the same ever since. Not a setting: nothing shows or changes it.
pub fn persistent_random<const N: usize>(conn: &Connection, key: &str) -> rusqlite::Result<String> {
    let mut bytes = [0; N];
    rand::fill(&mut bytes);
    conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)", [key, &hex::encode(bytes)])?;
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
}

impl Settings {
    pub fn load(conn: &Connection) -> rusqlite::Result<Self> {
        let get = |key: &str| {
            conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get::<_, String>(0)).optional()
        };
        let default = Self::default();
        Ok(Self {
            server_name: get("server_name")?.unwrap_or(default.server_name),
            tmdb_api_key: get("tmdb_api_key")?.filter(|k| !k.is_empty()),
            transcode_hw_accel: get("transcode_hw_accel")?
                .and_then(|v| HwAccelSetting::parse(&v))
                .unwrap_or(default.transcode_hw_accel),
            max_transcode_jobs: get("max_transcode_jobs")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(default.max_transcode_jobs),
            background_preset: get("background_preset")?
                .and_then(|v| BackgroundPreset::parse(&v))
                .unwrap_or(default.background_preset),
            background_hash: get("background_hash")?.filter(|h| !h.is_empty()),
            online_metadata: get("online_metadata")?.map_or(default.online_metadata, |v| v != "false"),
            supporter_key: get("supporter_key")?.filter(|k| !k.is_empty()),
            // Only known once verified.
            supporter: None,
        })
    }

    pub fn save(&self, conn: &Connection) -> rusqlite::Result<()> {
        let mut stmt = conn.prepare_cached(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        )?;
        stmt.execute(["server_name", &self.server_name])?;
        stmt.execute(["tmdb_api_key", self.tmdb_api_key.as_deref().unwrap_or("")])?;
        stmt.execute(["transcode_hw_accel", self.transcode_hw_accel.as_str()])?;
        stmt.execute(["max_transcode_jobs", &self.max_transcode_jobs.to_string()])?;
        stmt.execute(["background_preset", self.background_preset.as_str()])?;
        stmt.execute(["background_hash", self.background_hash.as_deref().unwrap_or("")])?;
        stmt.execute(["online_metadata", if self.online_metadata { "true" } else { "false" }])?;
        stmt.execute(["supporter_key", self.supporter_key.as_deref().unwrap_or("")])?;
        Ok(())
    }

    pub fn set_server_name(&mut self, name: &str) -> ApiResult<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(ApiError::bad_request("server_name must be between 1 and 100 characters"));
        }
        self.server_name = name.to_owned();
        Ok(())
    }

    pub fn apply(&mut self, patch: SettingsPatch) -> ApiResult<()> {
        if let Some(name) = patch.server_name {
            self.set_server_name(&name)?;
        }
        if let Some(key) = patch.tmdb_api_key {
            let key = key.trim();
            if key.len() > 1024 || key.chars().any(|c| !c.is_ascii_graphic()) {
                return Err(ApiError::bad_request("tmdb_api_key is not a valid key"));
            }
            self.tmdb_api_key = (!key.is_empty()).then(|| key.to_owned());
        }
        if let Some(accel) = patch.transcode_hw_accel {
            self.transcode_hw_accel = accel;
        }
        if let Some(jobs) = patch.max_transcode_jobs {
            if !(1..=MAX_TRANSCODE_JOBS).contains(&jobs) {
                return Err(ApiError::bad_request(format!(
                    "max_transcode_jobs must be between 1 and {MAX_TRANSCODE_JOBS}"
                )));
            }
            self.max_transcode_jobs = jobs;
        }
        if let Some(preset) = patch.background_preset {
            if preset == BackgroundPreset::Custom && self.background_hash.is_none() {
                return Err(ApiError::bad_request("Upload a backdrop image before choosing the custom background"));
            }
            self.background_preset = preset;
        }
        if let Some(online) = patch.online_metadata {
            self.online_metadata = online;
        }
        Ok(())
    }

    /// Where the uploaded backdrop is served while it is the chosen background. The hash
    /// in the URL lets browsers cache it forever.
    pub fn background_url(&self) -> Option<String> {
        match (&self.background_preset, &self.background_hash) {
            (BackgroundPreset::Custom, Some(h)) => Some(format!("/api/v1/system/backdrop?v={h}")),
            _ => None,
        }
    }

    /// Where administrators see the uploaded backdrop, whichever background is chosen.
    pub fn custom_background_url(&self) -> Option<String> {
        self.background_hash.as_ref().map(|h| format!("/api/v1/settings/backdrop?v={h}"))
    }

    /// Forgets the uploaded backdrop. A preset that is chosen stays chosen; only the
    /// uploaded image itself falls back to the default.
    pub fn remove_backdrop(&mut self) {
        self.background_hash = None;
        if self.background_preset == BackgroundPreset::Custom {
            self.background_preset = BackgroundPreset::Default;
        }
    }

    /// Checks the stored Supporter Key, offline, and sets [`Self::supporter`] to what it says.
    pub fn verify_supporter(&mut self, pubkey: &VerifyingKey) {
        self.supporter = self.supporter_key.as_deref().and_then(|key| match supporter::verify(key, pubkey) {
            Ok(verified) => Some(verified.info),
            Err(err) => {
                tracing::warn!("the stored Supporter Key is ignored: {err}");
                None
            }
        });
    }

    pub fn public(&self) -> PublicSettings {
        PublicSettings {
            server_name: self.server_name.clone(),
            tmdb_api_key_set: self.tmdb_api_key.is_some(),
            transcode_hw_accel: self.transcode_hw_accel,
            max_transcode_jobs: self.max_transcode_jobs,
            background_preset: self.background_preset,
            background_url: self.background_url(),
            has_custom_background: self.background_hash.is_some(),
            custom_background_url: self.custom_background_url(),
            online_metadata: self.online_metadata,
            supporter: self.supporter.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hw_accel_setting_round_trips_through_json() {
        for name in ["auto", "vaapi", "qsv", "nvenc", "videotoolbox", "none"] {
            let json = format!("\"{name}\"");
            let value: HwAccelSetting = serde_json::from_str(&json).unwrap();
            assert_eq!(serde_json::to_string(&value).unwrap(), json);
            assert_eq!(HwAccelSetting::parse(name), Some(value));
        }
        assert!(serde_json::from_str::<HwAccelSetting>("\"cuda\"").is_err());
    }

    #[test]
    fn background_preset_round_trips_through_json() {
        for preset in BackgroundPreset::ALL {
            let json = format!("\"{}\"", preset.as_str());
            assert_eq!(serde_json::from_str::<BackgroundPreset>(&json).unwrap(), preset);
            assert_eq!(serde_json::to_string(&preset).unwrap(), json);
            assert_eq!(BackgroundPreset::parse(preset.as_str()), Some(preset));
        }
        assert!(serde_json::from_str::<BackgroundPreset>("\"Ridge\"").is_err());
    }

    #[test]
    fn background_url_needs_custom_preset_and_image() {
        let mut settings = Settings { background_hash: Some("ab12".into()), ..Settings::default() };
        assert_eq!(settings.background_url(), None);
        settings.background_preset = BackgroundPreset::Custom;
        assert_eq!(settings.background_url().as_deref(), Some("/api/v1/system/backdrop?v=ab12"));
        settings.background_hash = None;
        assert_eq!(settings.background_url(), None);
    }

    #[test]
    fn uploaded_backdrop_is_visible_to_admins_under_any_preset() {
        let mut settings = Settings { background_hash: Some("ab12".into()), ..Settings::default() };
        for preset in [BackgroundPreset::Ridge, BackgroundPreset::Custom] {
            settings.background_preset = preset;
            let public = settings.public();
            assert!(public.has_custom_background);
            assert_eq!(public.custom_background_url.as_deref(), Some("/api/v1/settings/backdrop?v=ab12"));
        }
        settings.background_hash = None;
        let public = settings.public();
        assert!(!public.has_custom_background && public.custom_background_url.is_none());
    }

    #[test]
    fn removing_the_backdrop_only_resets_the_custom_preset() {
        let with = |preset| Settings {
            background_preset: preset,
            background_hash: Some("ab12".into()),
            ..Settings::default()
        };
        let mut settings = with(BackgroundPreset::Ridge);
        settings.remove_backdrop();
        assert_eq!((settings.background_preset, settings.background_hash), (BackgroundPreset::Ridge, None));
        let mut settings = with(BackgroundPreset::Custom);
        settings.remove_backdrop();
        assert_eq!((settings.background_preset, settings.background_hash), (BackgroundPreset::Default, None));
    }
}
