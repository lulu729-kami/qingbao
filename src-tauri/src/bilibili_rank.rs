//! Read-only ZeroRoku rankings. These cover the provider's observed accounts.
use crate::network::{fetch_json_document, DocumentResponse};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, sync::OnceLock, time::{Duration, Instant}};
use tokio::sync::Mutex;

#[derive(Clone, Deserialize, Serialize)]
pub struct RankItem {
    pub mid: String,
    pub name: Option<String>,
    pub face: Option<String>,
    pub fans: u64,
    pub delta: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ranking {
    pub items: Vec<RankItem>,
    pub fetched_at: i64,
    pub period: u8,
}

#[derive(Deserialize)]
struct Response { items: Vec<RankItem> }

type Cache = HashMap<u8, (Instant, Ranking)>;
static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

fn endpoint(period: u8) -> Result<String, String> {
    if !matches!(period, 1 | 7) { return Err("涨粉榜仅支持日榜或周榜".into()); }
    Ok(format!("https://zeroroku.com/api/bilibili/fans-trend?period={period}&direction=up"))
}

fn parse(bytes: &[u8]) -> Result<Vec<RankItem>, String> {
    let response: Response = serde_json::from_slice(bytes)
        .map_err(|_| "涨粉榜返回了无法识别的数据".to_owned())?;
    let mut ids = HashSet::new();
    let mut items: Vec<_> = response.items.into_iter().filter(|item| {
        !item.mid.is_empty() && item.mid.bytes().all(|b| b.is_ascii_digit())
            && item.mid.parse::<u64>().is_ok_and(|id| id > 0)
            && item.delta > 0 && ids.insert(item.mid.clone())
    }).map(|mut item| {
        item.face = item.face.as_deref().and_then(avatar_url);
        item
    }).collect();
    items.sort_by(|a, b| b.delta.cmp(&a.delta));
    items.truncate(50);
    if items.is_empty() { return Err("来源暂未提供有效涨粉数据，请稍后刷新".into()); }
    Ok(items)
}

fn avatar_url(input: &str) -> Option<String> {
    let input = if input.starts_with("//") { format!("https:{input}") } else { input.to_owned() };
    let mut url = crate::network::validated_url(&input).ok()?;
    let host = url.host_str()?;
    if url.port().is_some() || !(host == "hdslb.com" || host.ends_with(".hdslb.com")) { return None; }
    url.set_scheme("https").ok()?;
    Some(url.to_string())
}

pub async fn fetch(period: u8) -> Result<Ranking, String> {
    let url = endpoint(period)?;
    // Serialize misses so rapid view switches cannot flood the public service.
    let mut cache = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().await;
    if let Some((at, value)) = cache.get(&period) {
        if at.elapsed() < Duration::from_secs(60) { return Ok(value.clone()); }
    }
    let DocumentResponse::Body { bytes, .. } = fetch_json_document(&url, None, None, false)
        .await.map_err(|error| format!("B站涨粉榜获取失败 · {error}"))?
        else { return Err("涨粉榜未返回数据，请稍后刷新".into()); };
    let value = Ranking { items: parse(&bytes)?, fetched_at: chrono::Utc::now().timestamp(), period };
    cache.insert(period, (Instant::now(), value.clone()));
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_supported_periods_can_select_the_fixed_public_endpoint() {
        assert!(endpoint(0).is_err());
        assert!(endpoint(30).is_err());
        assert_eq!(endpoint(7).unwrap(), "https://zeroroku.com/api/bilibili/fans-trend?period=7&direction=up");
    }

    #[test]
    fn keeps_large_uids_as_text_filters_invalid_rows_and_orders_by_growth() {
        let entries = parse(br#"{"items":[
            {"mid":"3546879304403742","name":"Example","fans":123456,"delta":10},
            {"mid":"2","name":null,"fans":234567,"delta":20},
            {"mid":"2","name":"duplicate","fans":234567,"delta":20},
            {"mid":"javascript:bad","name":"bad","fans":10,"delta":100},
            {"mid":"0","name":null,"fans":0,"delta":2}] }"#).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].mid, "2");
        assert_eq!(entries[1].mid, "3546879304403742");
        assert!(parse(br#"{"items":[]}"#).is_err());
        assert!(parse(br#"{"items":[{"mid":"1","fans":10,"delta":-1}]}"#).is_err());
        assert!(parse(b"<html>challenge</html>").is_err());
    }

    #[test]
    fn avatars_keep_bilibili_cdn_urls_and_allow_missing_images() {
        assert_eq!(avatar_url("//i0.hdslb.com/bfs/face/test.jpg").as_deref(), Some("https://i0.hdslb.com/bfs/face/test.jpg"));
        assert_eq!(avatar_url("http://i2.hdslb.com/bfs/face/test.jpg").as_deref(), Some("https://i2.hdslb.com/bfs/face/test.jpg"));
        for url in ["javascript:bad()", "https://i0.hdslb.com.evil.example/a.png", "https://127.0.0.1/avatar", "https://user:secret@i0.hdslb.com/a", ""] {
            assert!(avatar_url(url).is_none());
        }
        let entries = parse(br#"{"items":[{"mid":"1","name":"UP","fans":100,"delta":2,"face":"https://i0.hdslb.com/bfs/face/test.jpg"},{"mid":"2","name":null,"fans":200,"delta":1}]}"#).unwrap();
        assert_eq!(entries[0].face.as_deref(), Some("https://i0.hdslb.com/bfs/face/test.jpg"));
        assert!(entries[1].face.is_none());
    }

    #[test]
    #[ignore = "requires public network"]
    fn live_bilibili_growth_rankings() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for period in [1, 7] {
            let result = runtime.block_on(fetch(period)).unwrap();
            assert!(!result.items.is_empty());
            assert!(result.items.len() <= 50);
            assert!(result.items.iter().any(|item| item.face.is_some()));
            assert!(result.items.windows(2).all(|pair| pair[0].delta >= pair[1].delta));
            assert_eq!(runtime.block_on(fetch(period)).unwrap().fetched_at, result.fetched_at);
            println!("{period} day: {} rows, first UID {}, growth {}", result.items.len(), result.items[0].mid, result.items[0].delta);
        }
    }
}
