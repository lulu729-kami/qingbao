use crate::{
    cctv, db,
    feeds::{self, FeedEntry, FetchResult},
    models::EntryQuery,
    network::{self, DocumentResponse},
    platforms, AppState,
};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingEntry {
    id: String,
    title: String,
    url: String,
    summary: String,
    published_at: i64,
    signal: String,
}

#[derive(Serialize)]
pub struct BriefingSource {
    id: &'static str,
    entries: Vec<BriefingEntry>,
    error: Option<String>,
}

fn feed_entry(entry: FeedEntry) -> BriefingEntry {
    BriefingEntry {
        id: entry.external_id,
        title: entry.title,
        url: entry.url,
        summary: entry.summary.chars().take(420).collect(),
        published_at: entry.published_at,
        signal: String::new(),
    }
}

async fn fetch_cctv() -> Result<Vec<BriefingEntry>, String> {
    match cctv::fetch_headlines().await? {
        FetchResult::Updated { entries, .. } => Ok(entries.into_iter().map(feed_entry).collect()),
        FetchResult::NotModified { .. } => Err("央视要闻没有返回文章".into()),
    }
}

async fn fetch_papers() -> Result<Vec<BriefingEntry>, String> {
    let url = "https://huggingface.co/api/daily_papers?limit=30";
    let DocumentResponse::Body { bytes, .. } = network::fetch_json_document(url, None, None, false).await?
    else { return Err("论文接口没有返回数据".into()); };
    parse_papers(&bytes)
}

fn parse_papers(bytes: &[u8]) -> Result<Vec<BriefingEntry>, String> {
    let rows: Vec<Value> = serde_json::from_slice(bytes).map_err(|_| "论文接口返回格式异常")?;
    let entries: Vec<_> = rows.iter().take(30).filter_map(|row| {
        let paper = row.get("paper")?;
        let id = paper.get("id")?.as_str()?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'v')) {
            return None;
        }
        let title = paper.get("title")?.as_str()?.trim();
        if title.is_empty() { return None; }
        let published_at = [paper.get("submittedOnDailyAt"), row.get("publishedAt"), paper.get("publishedAt")]
            .into_iter().flatten()
            .filter_map(Value::as_str)
            .find_map(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map_or(0, |t| t.timestamp());
        Some(BriefingEntry {
            id: format!("paper:{id}"),
            title: title.chars().take(220).collect(),
            url: format!("https://huggingface.co/papers/{id}"),
            summary: paper.get("summary").and_then(Value::as_str)
                .unwrap_or_default().chars().take(420).collect(),
            published_at,
            signal: String::new(),
        })
    }).collect();
    if entries.is_empty() && !rows.is_empty() {
        return Err("论文接口没有可识别的条目".into());
    }
    Ok(entries)
}

async fn fetch_github() -> Result<Vec<BriefingEntry>, String> {
    let rows = platforms::fetch_github_trending_metrics("daily").await?;
    if rows.is_empty() { return Err("GitHub 日榜没有返回可识别的数据".into()); }
    let mut entries: Vec<_> = rows.into_iter().filter_map(|row| {
        let added = row.stars_added.filter(|n| *n > 0)?;
        let description = row.description.chars().take(420).collect();
        Some((added, BriefingEntry {
            id: format!("github:{}", row.repo),
            url: format!("https://github.com/{}", row.repo),
            title: row.repo,
            summary: description,
            published_at: 0,
            signal: format!("GitHub 日榜显示今日新增 {added} Star"),
        }))
    }).collect();
    if entries.is_empty() { return Err("GitHub 日榜没有可核验的新增 Star 数据".into()); }
    entries.sort_by_key(|(added, _)| std::cmp::Reverse(*added));
    Ok(entries.into_iter().map(|(_, entry)| entry).collect())
}

async fn fetch_linuxdo() -> Result<Vec<BriefingEntry>, String> {
    let DocumentResponse::Body { bytes, url, .. } =
        network::fetch_document("https://linux.do/top.rss", None, None, false).await?
    else { return Err("LINUX DO 热门订阅没有返回数据".into()); };
    let (_, _, entries) = feeds::parse_feed(&bytes, &url)?;
    Ok(entries.into_iter().take(30).map(feed_entry).collect())
}

async fn fetch_hn() -> Result<Vec<BriefingEntry>, String> {
    let DocumentResponse::Body { bytes, .. } =
        network::fetch_document("https://news.ycombinator.com/news", None, None, false).await?
    else { return Err("Hacker News 没有返回榜单".into()); };
    let entries = platforms::parse_hn_html(&String::from_utf8_lossy(&bytes))?;
    if entries.is_empty() { return Err("Hacker News 榜单没有可识别的条目".into()); }
    Ok(entries.into_iter().take(30).map(feed_entry).collect())
}

async fn collect(
    id: &'static str,
    fetch: impl std::future::Future<Output = Result<Vec<BriefingEntry>, String>>,
) -> BriefingSource {
    match tokio::time::timeout(Duration::from_secs(30), fetch).await {
        Ok(Ok(entries)) => BriefingSource { id, entries, error: None },
        Ok(Err(error)) => BriefingSource { id, entries: Vec::new(), error: Some(error) },
        Err(_) => BriefingSource { id, entries: Vec::new(), error: Some("请求超时".into()) },
    }
}

#[tauri::command]
pub(crate) async fn fetch_briefing_sources(state: tauri::State<'_, AppState>) -> Result<Vec<BriefingSource>, String> {
    let cctv = tauri::async_runtime::spawn(collect("cctv", fetch_cctv()));
    let papers = tauri::async_runtime::spawn(collect("hf", fetch_papers()));
    let github = tauri::async_runtime::spawn(collect("github", fetch_github()));
    let hn = tauri::async_runtime::spawn(collect("hn", fetch_hn()));
    let mut linuxdo = collect("linuxdo", fetch_linuxdo()).await;
    if linuxdo.error.is_some() {
        let cached = state.db.call(|connection| {
            let sources = db::library(connection)?.subscriptions;
            let mut items = Vec::new();
            for subscription in sources.into_iter().filter(|s| s.kind == "linuxdo").take(12) {
                let page = db::list_entries(connection, EntryQuery {
                    subscription_id: Some(subscription.id),
                    view: "all".into(),
                    ..EntryQuery::default()
                })?;
                items.extend(page.items.into_iter().map(|entry| BriefingEntry {
                    id: format!("linuxdo-cache:{}", entry.id),
                    title: entry.title,
                    url: entry.url,
                    summary: entry.summary.chars().take(420).collect(),
                    published_at: entry.published_at,
                    signal: "来自本地订阅缓存".into(),
                }));
            }
            items.sort_by_key(|entry| std::cmp::Reverse(entry.published_at));
            items.truncate(60);
            Ok(items)
        }).await;
        if let Ok(entries) = cached {
            if !entries.is_empty() {
                linuxdo.entries = entries;
                linuxdo.error = Some("实时热门源不可用，已读取现有 LINUX DO 订阅缓存".into());
            }
        }
    }
    Ok(vec![
        joined("cctv", cctv.await),
        joined("hf", papers.await),
        joined("github", github.await),
        linuxdo,
        joined("hn", hn.await),
    ])
}

fn joined(id: &'static str, result: Result<BriefingSource, impl std::fmt::Display>) -> BriefingSource {
    result.unwrap_or_else(|_| BriefingSource {
        id, entries: Vec::new(), error: Some("后台采集异常".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papers_use_hub_submission_date_and_canonical_id() {
        let data = br#"[{"publishedAt":"2026-12-01T00:00:00Z","paper":{"id":"2612.00001","title":"An example","submittedOnDailyAt":"2026-12-02T00:00:00Z","summary":"Abstract"}}]"#;
        let row = parse_papers(data).unwrap().pop().unwrap();
        assert_eq!(row.url, "https://huggingface.co/papers/2612.00001");
        assert_eq!(row.published_at, 1796169600);
        assert!(parse_papers(br#"[{"paper":{"id":"../bad","title":"Bad"}}]"#).is_err());
        assert!(parse_papers(b"[]").unwrap().is_empty());
    }
}
