//! JSON shapes of Jellyfin's API, as far as Bopfin has something to put into them. Fields
//! without a value are left out, which is what Jellyfin does.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};

use super::id::ItemId;

/// A timestamp from the database, with the precision that strict parsers of Jellyfin's
/// format expect.
pub fn date(timestamp: &str) -> String {
    timestamp.strip_suffix('Z').map_or_else(|| timestamp.to_owned(), |secs| format!("{secs}.0000000Z"))
}

pub fn date_of_year(year: i64) -> String {
    format!("{year:04}-01-01T00:00:00.0000000Z")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct QueryResult<T> {
    pub items: Vec<T>,
    pub total_record_count: i64,
    pub start_index: usize,
}

impl<T> QueryResult<T> {
    pub fn all(items: Vec<T>) -> Self {
        Self { total_record_count: items.len() as i64, items, start_index: 0 }
    }
}

pub fn empty_page() -> Value {
    json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameId {
    pub name: String,
    pub id: ItemId,
}

impl NameId {
    pub fn genre(name: impl Into<String>) -> Self {
        let name = name.into();
        Self { id: ItemId::genre(&name), name }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played_percentage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unplayed_item_count: Option<i64>,
    pub playback_position_ticks: i64,
    pub play_count: i64,
    pub is_favorite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_played_date: Option<String>,
    pub played: bool,
    pub key: String,
    pub item_id: ItemId,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct BaseItem {
    pub name: String,
    pub server_id: String,
    pub id: ItemId,
    pub r#type: &'static str,
    pub media_type: &'static str,
    pub is_folder: bool,
    pub location_type: &'static str,
    pub play_access: &'static str,
    pub can_delete: bool,
    pub can_download: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_created: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premiere_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production_year: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    pub taglines: Vec<String>,
    pub genres: Vec<String>,
    pub genre_items: Vec<NameId>,
    pub tags: Vec<String>,
    pub studios: Vec<NameId>,
    pub people: Vec<NameId>,
    pub provider_ids: BTreeMap<&'static str, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub community_rating: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official_rating: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_time_ticks: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index_number: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_index_number: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<ItemId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recursive_item_count: Option<i64>,
    pub user_data: UserData,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<ItemId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_primary_image_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_id: Option<ItemId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_name: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<ItemId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_primary_image_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_artists: Option<Vec<NameId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artists: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist_items: Option<Vec<NameId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlist_item_id: Option<ItemId>,

    pub image_tags: BTreeMap<&'static str, String>,
    pub backdrop_image_tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_backdrop_item_id: Option<ItemId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_backdrop_image_tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_image_aspect_ratio: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    #[serde(rename = "IsHD", skip_serializing_if = "Option::is_none")]
    pub is_hd: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_subtitles: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_sources: Option<Vec<MediaSource>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_streams: Option<Vec<Stream>>,
}

/// A file that can be played. Every item has exactly one, with the id of the item.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaSource {
    pub protocol: &'static str,
    pub id: ItemId,
    pub path: String,
    pub r#type: &'static str,
    pub container: String,
    pub size: i64,
    pub name: String,
    pub is_remote: bool,
    #[serde(rename = "ETag")]
    pub etag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_time_ticks: Option<i64>,
    pub read_at_native_framerate: bool,
    pub ignore_dts: bool,
    pub ignore_index: bool,
    pub gen_pts_input: bool,
    pub supports_transcoding: bool,
    pub supports_direct_stream: bool,
    pub supports_direct_play: bool,
    pub is_infinite_stream: bool,
    pub use_most_compatible_transcoding_profile: bool,
    pub requires_opening: bool,
    pub requires_closing: bool,
    pub requires_looping: bool,
    pub supports_probing: bool,
    pub has_segments: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_type: Option<&'static str>,
    pub media_streams: Vec<Stream>,
    pub media_attachments: Vec<Value>,
    pub formats: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<i64>,
    pub required_http_headers: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direct_stream_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcoding_url: Option<String>,
    pub transcoding_sub_protocol: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcoding_container: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_audio_stream_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_subtitle_stream_index: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Stream {
    pub codec: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub display_title: String,
    pub video_range: &'static str,
    pub video_range_type: &'static str,
    pub audio_spatial_format: &'static str,
    pub is_interlaced: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_layout: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<i64>,
    pub is_default: bool,
    pub is_forced: bool,
    pub is_hearing_impaired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixel_format: Option<String>,
    pub r#type: &'static str,
    pub index: i64,
    pub is_external: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_method: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_external_url: Option<bool>,
    pub is_text_subtitle_stream: bool,
    pub supports_external_stream: bool,
}

impl Stream {
    pub const VIDEO: &'static str = "Video";
    pub const AUDIO: &'static str = "Audio";
    pub const SUBTITLE: &'static str = "Subtitle";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_spelled_like_jellyfins() {
        let item = BaseItem {
            is_hd: Some(true),
            media_sources: Some(vec![MediaSource::default()]),
            series_id: Some(ItemId::Show(1)),
            ..Default::default()
        };
        let json = serde_json::to_value(item).unwrap();
        for name in ["IsHD", "Type", "MediaType", "UserData", "ImageTags", "BackdropImageTags", "SeriesId"] {
            assert!(json.get(name).is_some(), "{name}: {json}");
        }
        let source = &json["MediaSources"][0];
        for name in ["ETag", "Id", "SupportsDirectPlay", "TranscodingSubProtocol", "ReadAtNativeFramerate"] {
            assert!(source.get(name).is_some(), "{name}: {source}");
        }
        // Absent rather than null.
        assert!(json.get("Overview").is_none());
    }

    #[test]
    fn dates_have_seven_decimals() {
        assert_eq!(date("2026-12-23T10:11:12Z"), "2026-12-23T10:11:12.0000000Z");
        assert_eq!(date_of_year(1992), "1992-01-01T00:00:00.0000000Z");
    }
}
