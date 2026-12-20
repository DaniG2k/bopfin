//! Server settings persisted in the `settings` table.

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{
    error::{ApiError, ApiResult},
    ffmpeg::HwAccel,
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

#[derive(Clone, Debug)]
pub struct Settings {
    pub server_name: String,
    pub tmdb_api_key: Option<String>,
    pub transcode_hw_accel: HwAccelSetting,
    pub max_transcode_jobs: u32,
}

/// What `GET /settings` exposes: the API key itself never leaves the server.
#[derive(Debug, Serialize)]
pub struct PublicSettings {
    pub server_name: String,
    pub tmdb_api_key_set: bool,
    pub transcode_hw_accel: HwAccelSetting,
    pub max_transcode_jobs: u32,
}

#[derive(Debug, Deserialize)]
pub struct SettingsPatch {
    pub server_name: Option<String>,
    /// An empty string removes the stored key.
    pub tmdb_api_key: Option<String>,
    pub transcode_hw_accel: Option<HwAccelSetting>,
    pub max_transcode_jobs: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            server_name: "Bopfin".into(),
            tmdb_api_key: None,
            transcode_hw_accel: HwAccelSetting::Auto,
            max_transcode_jobs: 3,
        }
    }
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
        Ok(())
    }

    pub fn public(&self) -> PublicSettings {
        PublicSettings {
            server_name: self.server_name.clone(),
            tmdb_api_key_set: self.tmdb_api_key.is_some(),
            transcode_hw_accel: self.transcode_hw_accel,
            max_transcode_jobs: self.max_transcode_jobs,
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
}
