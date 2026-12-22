use serde::{Deserialize, Serialize};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub site_url: Option<String>,
    pub kind: String,
    pub folder: String,
    pub last_fetched_at: Option<i64>,
    pub next_fetch_at: i64,
    pub last_error: Option<String>,
    pub link_only: bool,
    pub unread_count: i64,
    pub total_count: i64,
    pub sort_order: i64,
    pub last_successful_at: Option<i64>,
}

pub struct Source {
    pub id: i64,
    pub url: String,
    pub kind: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub allow_private_network: bool,
    pub failures: u32,
    pub flaresolverr_url: Option<String>,
}

#[derive(Default, Serialize)]
pub struct Counts {
    pub all: i64,
    pub unread: i64,
    pub starred: i64,
    pub later: i64,
}

#[derive(Serialize)]
pub struct Library {
    pub subscriptions: Vec<Subscription>,
    pub counts: Counts,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryQuery {
    pub view: String,
    pub subscription_id: Option<i64>,
    pub search: String,
    pub media_type: Option<String>,
    pub cursor: Option<Cursor>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    pub published_at: i64,
    pub id: i64,
    #[serde(default)]
    pub source_rank: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub subscription_id: i64,
    pub source_title: String,
    pub title: String,
    pub url: String,
    pub author: String,
    pub summary: String,
    pub cover_url: Option<String>,
    pub kind: String,
    pub published_at: i64,
    pub read: bool,
    pub starred: bool,
    pub later: bool,
    pub bvid: Option<String>,
    pub media_url: Option<String>,
    pub media_mime: Option<String>,
    pub position: f64,
    pub duration: f64,
    pub link_only: bool,
    pub source_rank: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_html: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPage {
    pub items: Vec<Entry>,
    pub cursor: Option<Cursor>,
    pub has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiEntryDigest {
    pub id: i64,
    pub source_title: String,
    pub author: String,
    pub title: String,
    pub published_at: i64,
    pub read: bool,
    pub summary: String,
    pub content_excerpt: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSubscription {
    pub url: String,
    pub kind: String,
    pub title: Option<String>,
    #[serde(default)]
    pub folder: String,
    pub rsshub_url: Option<String>,
    pub api_base_url: Option<String>,
    #[serde(default)]
    pub flaresolverr_url: Option<String>,
    #[serde(default)]
    pub allow_private_network: bool,
    #[serde(default)]
    pub link_only: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSubscription {
    pub title: Option<String>,
    pub folder: Option<String>,
    pub sort_order: Option<i64>,
    pub flaresolverr_url: Option<String>,
}

#[derive(Deserialize)]
pub struct StatePatch {
    pub read: Option<bool>,
    pub starred: Option<bool>,
    pub later: Option<bool>,
}

#[derive(Default, Serialize)]
pub struct RefreshReport {
    pub updated: usize,
    pub failed: usize,
    pub outcomes: Vec<RefreshOutcome>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshOutcome {
    pub id: i64,
    pub title: String,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResult {
    pub outcomes: Vec<RefreshOutcome>,
}

#[derive(Default, Serialize)]
pub struct ImportReport {
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
}

#[derive(Serialize)]
pub struct BackupReport {
    pub path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupReport {
    pub orphan_states_removed: usize,
    pub before_bytes: u64,
    pub after_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceHealth {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub folder: String,
    pub total_count: i64,
    pub recent_count: i64,
    pub unique_ratio: f64,
    pub read_count: i64,
    pub starred_count: i64,
    pub open_rate: f64,
    pub failures: i64,
    pub last_error: Option<String>,
    pub last_successful_at: Option<i64>,
    pub status: String,
}
