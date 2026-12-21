//! NewsNow's JSON API is a separate provider, not a converted RSS feed.
//! Schema/source reference: newsnext/newsnow, shared/types.ts and server/api/s/index.ts.
use crate::feeds::{FeedEntry, FetchResult};
use crate::network::{fetch_newsnow_document, validated_url, DocumentResponse, MAX_RESPONSE_BYTES};
use scraper::Html;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const DEFAULT_INSTANCE: &str = "https://newsnow.busiyi.world";

/// Canonical URLs make duplicate detection and an OPML round trip independent
/// of which display name the user supplied. An instance may live in a subpath.
pub fn resolve_source(input: &str, instance: &str) -> Result<(String, String), String> {
    let input = input.trim();
    let mut endpoint;
    let source;
    if input.contains("://") {
        reject_ambiguous_url(input)?;
        endpoint = validated_url(input)?;
        if !endpoint.path().ends_with("/api/s") {
            return Err("NewsNow 地址应为实例的 /api/s?id=来源ID".into());
        }
        let query: Vec<_> = endpoint.query_pairs().collect();
        if query.len() != 1 || query[0].0 != "id" {
            return Err("NewsNow API 地址只能包含一个 id 参数".into());
        }
        source = canonical_id(query[0].1.as_ref())?;
        endpoint.set_query(None);
    } else {
        source = canonical_id(input)?;
        let instance = if instance.trim().is_empty() {
            DEFAULT_INSTANCE
        } else {
            instance.trim()
        };
        reject_ambiguous_url(instance)?;
        endpoint = validated_url(instance)?;
        if endpoint.query().is_some() {
            return Err("NewsNow 实例请填写不带查询参数的根地址".into());
        }
        if endpoint.path().trim_end_matches('/').ends_with("/api/s") {
            return Err("NewsNow 实例请填写根地址，来源 ID 单独填写".into());
        }
        let path = format!("{}/api/s", endpoint.path().trim_end_matches('/'));
        endpoint.set_path(&path);
    }
    endpoint.query_pairs_mut().append_pair("id", &source);
    let (title, _) = source_metadata(&source);
    Ok((endpoint.to_string(), title))
}

fn reject_ambiguous_url(input: &str) -> Result<(), String> {
    let lower = input.to_ascii_lowercase();
    if input.contains('#')
        || input.contains('\\')
        || input
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%2e")
        || input
            .split('/')
            .any(|segment| matches!(segment, "." | ".."))
    {
        return Err("NewsNow 地址不能包含片段、空白或路径跳转".into());
    }
    Ok(())
}

fn canonical_id(input: &str) -> Result<String, String> {
    if input.is_empty()
        || input.len() > 80
        || !input
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || input.starts_with('-')
        || input.ends_with('-')
    {
        return Err(
            "请填写有效的 NewsNow 来源 ID，例如 zhihu、weibo 或 bilibili-hot-search".into(),
        );
    }
    // NewsNow aliases resolve to concrete getters. Store their concrete IDs so
    // a later response using that ID is not mistaken for the wrong source.
    Ok(match input {
        "bilibili" => "bilibili-hot-search",
        "github" => "github-trending-today",
        "v2ex" => "v2ex-share",
        "wallstreetcn" => "wallstreetcn-quick",
        "36kr" => "36kr-quick",
        "cls" => "cls-telegraph",
        "xueqiu" => "xueqiu-hotstock",
        "fastbull" => "fastbull-express",
        "pcbeta" => "pcbeta-windows11",
        "tencent" => "tencent-hot",
        "chongbuluo" => "chongbuluo-latest",
        "qqvideo" => "qqvideo-tv-hotsearch",
        "iqiyi" => "iqiyi-hot-ranklist",
        "mktnews" => "mktnews-flash",
        other => other,
    }
    .to_owned())
}

fn source_metadata(source: &str) -> (String, Option<&'static str>) {
    let (title, home) = match source {
        "zhihu" => ("知乎热榜", Some("https://www.zhihu.com/")),
        "weibo" => ("微博热搜", Some("https://weibo.com/")),
        "baidu" => ("百度热搜", Some("https://www.baidu.com/")),
        "bilibili-hot-search" => ("B站热搜", Some("https://www.bilibili.com/")),
        "bilibili-hot-video" => ("B站热门视频", Some("https://www.bilibili.com/")),
        "bilibili-ranking" => ("B站排行榜", Some("https://www.bilibili.com/")),
        "github-trending-today" => ("GitHub Trending", Some("https://github.com/trending")),
        "v2ex-share" => ("V2EX 最新分享", Some("https://www.v2ex.com/")),
        "juejin" => ("掘金热榜", Some("https://juejin.cn/")),
        "toutiao" => ("今日头条热榜", Some("https://www.toutiao.com/")),
        _ => return (format!("NewsNow {source}"), None),
    };
    (format!("{title}（NewsNow）"), home)
}

pub async fn fetch_source(
    input: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    let (url, title) = resolve_source(input, DEFAULT_INSTANCE)?;
    match fetch_newsnow_document(&url, etag, last_modified, allow_private)
        .await
        .map_err(|error| format!("NewsNow 热榜获取失败 · {error}"))?
    {
        DocumentResponse::NotModified {
            etag,
            last_modified,
        } => Ok(FetchResult::NotModified {
            etag,
            last_modified,
        }),
        DocumentResponse::Body {
            bytes,
            etag,
            last_modified,
            ..
        } => {
            let parsed = validated_url(&url)?;
            let source = parsed
                .query_pairs()
                .find(|(key, _)| key == "id")
                .map(|(_, value)| value.into_owned())
                .ok_or("NewsNow 来源 ID 缺失")?;
            let entries = parse_response(&bytes, &source)?;
            let (_, home) = source_metadata(&source);
            Ok(FetchResult::Updated {
                // Retain the provider endpoint; a service redirect should not
                // turn a future refresh into an unrelated feed/page request.
                url,
                title,
                site_url: home.map(str::to_owned),
                entries,
                etag,
                last_modified,
            })
        }
    }
}

#[derive(Deserialize)]
struct Response {
    status: String,
    id: String,
    items: Vec<NewsItem>,
}

#[derive(Deserialize)]
struct NewsItem {
    #[serde(default)]
    id: Value,
    title: String,
    url: String,
    #[serde(default, rename = "pubDate")]
    pub_date: Value,
    #[serde(default)]
    extra: Value,
}

fn parse_response(bytes: &[u8], source: &str) -> Result<Vec<FeedEntry>, String> {
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err("NewsNow 返回内容超过 4 MiB".into());
    }
    let response: Response = serde_json::from_slice(bytes)
        .map_err(|_| "NewsNow 没有返回有效榜单，请确认实例地址、来源 ID 和服务状态".to_owned())?;
    if !matches!(response.status.as_str(), "success" | "cache") {
        return Err("NewsNow 报告来源获取失败，请稍后刷新或更换实例".into());
    }
    if canonical_id(&response.id)? != source {
        return Err("NewsNow 返回了其他来源的数据，请检查来源 ID".into());
    }
    let (author, _) = source_metadata(source);
    let mut ids = HashSet::new();
    let mut entries = Vec::new();
    for (rank, item) in response.items.into_iter().take(60).enumerate() {
        let title = plain_text(&item.title)
            .chars()
            .take(1000)
            .collect::<String>();
        let Ok(url) = validated_url(item.url.trim()) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }
        let stable_id = match item.id {
            Value::String(ref id) if !id.trim().is_empty() => id.trim().to_owned(),
            Value::Number(ref id) => id.to_string(),
            _ => url.to_string(),
        };
        let external_id = format!(
            "newsnow:{source}:{:x}",
            Sha256::digest(stable_id.as_bytes())
        );
        if !ids.insert(external_id.clone()) {
            continue;
        }
        let heat = item
            .extra
            .get("info")
            .and_then(Value::as_str)
            .map(plain_text)
            .unwrap_or_default();
        let description = item
            .extra
            .get("hover")
            .and_then(Value::as_str)
            .map(plain_text)
            .unwrap_or_default()
            .chars()
            .take(12000)
            .collect::<String>();
        let mut metadata = format!("榜位 {}", rank + 1);
        if !heat.is_empty() {
            metadata.push_str(&format!(
                " · {}",
                heat.chars().take(200).collect::<String>()
            ));
        }
        let summary = if description.is_empty() {
            metadata.clone()
        } else {
            format!("{metadata} · {description}")
        }
        .chars()
        .take(320)
        .collect();
        let mut content_html = format!("<p>{}</p>", escape_html(&metadata));
        if !description.is_empty() {
            content_html.push_str(&format!("<p>{}</p>", escape_html(&description)));
        }
        content_html.push_str(&format!(
            "<p><a href=\"{}\">查看原站内容</a></p>",
            escape_html(url.as_str())
        ));
        let bvid = crate::feeds::extract_bvid(url.as_str());
        entries.push(FeedEntry {
            external_id,
            title,
            url: url.to_string(),
            author: author.clone(),
            summary,
            content_html,
            cover_url: None,
            kind: if bvid.is_some() { "video" } else { "article" }.into(),
            // updatedTime is the service's fetch time, not publication time.
            // Missing dates are resolved to first-seen time by the DB layer.
            published_at: parse_date(&item.pub_date),
            source_rank: Some(rank as i64),
            bvid,
            media_url: None,
            media_mime: None,
        });
    }
    if entries.is_empty() {
        return Err("NewsNow 暂未返回有效条目；已保留之前的内容，请稍后刷新".into());
    }
    Ok(entries)
}

fn parse_date(value: &Value) -> i64 {
    let timestamp = match value {
        Value::Number(value) => value.as_i64().map(normalize_epoch),
        Value::String(value) => value
            .parse::<i64>()
            .ok()
            .map(normalize_epoch)
            .or_else(|| {
                chrono::DateTime::parse_from_rfc3339(value)
                    .ok()
                    .map(|date| date.timestamp())
            })
            .or_else(|| {
                chrono::DateTime::parse_from_rfc2822(value)
                    .ok()
                    .map(|date| date.timestamp())
            }),
        _ => None,
    };
    timestamp
        .filter(|timestamp| (1..=253_402_300_799).contains(timestamp))
        .unwrap_or(0)
}

fn normalize_epoch(value: i64) -> i64 {
    if value > 100_000_000_000 {
        value / 1000
    } else {
        value
    }
}

fn plain_text(input: &str) -> String {
    let clean = ammonia::Builder::empty().clean(input).to_string();
    Html::parse_fragment(&clean)
        .root_element()
        .text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_ids_aliases_and_self_hosted_subpaths() {
        assert_eq!(
            resolve_source("zhihu", "").unwrap().0,
            "https://newsnow.busiyi.world/api/s?id=zhihu"
        );
        assert_eq!(
            resolve_source("bilibili", "https://example.com/news/")
                .unwrap()
                .0,
            "https://example.com/news/api/s?id=bilibili-hot-search"
        );
        assert_eq!(
            resolve_source("weibo", "http://127.0.0.1:4444").unwrap().0,
            "http://127.0.0.1:4444/api/s?id=weibo"
        );
        assert_eq!(
            resolve_source("https://example.com/news/api/s?id=github", "unused")
                .unwrap()
                .0,
            "https://example.com/news/api/s?id=github-trending-today"
        );
    }

    #[test]
    fn rejects_ambiguous_or_credentialed_addresses() {
        for input in [
            "",
            "../zhihu",
            "zhihu?latest",
            "-bad",
            "BAD",
            "知乎",
            "https://example.com/api/s?id=zhihu&id=weibo",
            "https://example.com/api/s?id=zhihu&latest=true",
            "https://example.com/api/s?id=zhihu#part",
            "https://user:secret@example.com/api/s?id=zhihu",
            "https://example.com/other?id=zhihu",
        ] {
            assert!(resolve_source(input, DEFAULT_INSTANCE).is_err(), "{input}");
        }
        for instance in [
            "https://example.com?token=secret",
            "https://example.com/#fragment",
            "https://example.com/a/../b",
            "https://example.com/%2e%2e/",
            "ftp://example.com",
            "https://user:secret@example.com",
            "https://example.com/api/s",
        ] {
            assert!(resolve_source("zhihu", instance).is_err(), "{instance}");
        }
    }

    #[test]
    fn parses_success_and_cache_with_stable_ids_and_rank() {
        let mut response = json!({"status":"cache","id":"zhihu","updatedTime":1_700_000_000_000_i64,
            "items":[{"id":"123","title":"<b>标题</b>","url":"https://www.zhihu.com/question/123",
                "extra":{"info":"200 万热度","hover":"<script>bad()</script>说明 &amp; 内容"}},
                {"id":456,"title":"另一个","url":"https://www.zhihu.com/question/456","pubDate":1_700_000_000_000_i64}]});
        let first = parse_response(&serde_json::to_vec(&response).unwrap(), "zhihu").unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].title, "标题");
        assert_eq!(first[0].published_at, 0);
        assert_eq!(first[0].source_rank, Some(0));
        assert_eq!(first[1].published_at, 1_700_000_000);
        assert!(first[0].summary.contains("200 万热度"));
        assert!(!first[0].content_html.contains("<script>"));
        response["status"] = json!("success");
        response["updatedTime"] = json!(1_800_000_000_000_i64);
        response["items"].as_array_mut().unwrap().swap(0, 1);
        let next = parse_response(&serde_json::to_vec(&response).unwrap(), "zhihu").unwrap();
        assert_eq!(first[0].external_id, next[1].external_id);
        assert_eq!(next[1].published_at, 0);
        assert_eq!(next[1].source_rank, Some(1));
    }

    #[test]
    fn removes_duplicates_and_unsafe_links_without_accepting_empty_results() {
        let response = json!({"status":"success","id":"weibo","items":[
            {"id":"same","title":"A","url":"https://s.weibo.com/weibo?q=a&band_rank=1"},
            {"id":"same","title":"A","url":"https://s.weibo.com/weibo?q=a&band_rank=9"},
            {"id":"unsafe","title":"unsafe","url":"javascript:alert(1)"},
            {"id":"credentials","title":"unsafe","url":"https://user:pass@example.com"}]});
        assert_eq!(
            parse_response(&serde_json::to_vec(&response).unwrap(), "weibo")
                .unwrap()
                .len(),
            1
        );
        for response in [
            json!({"status":"success","id":"weibo","items":[]}),
            json!({"status":"error","id":"weibo","items":[]}),
            json!({"status":"cache","id":"zhihu","items":[]}),
            json!({"status":"success","id":"weibo","items":[{"id":1,"title":"Bad","url":"file:///etc/passwd"}]}),
        ] {
            assert!(parse_response(&serde_json::to_vec(&response).unwrap(), "weibo").is_err());
        }
    }

    #[test]
    fn parses_publication_times_without_using_poll_time() {
        assert_eq!(parse_date(&json!("2023-11-14T22:13:20Z")), 1_700_000_000);
        assert_eq!(parse_date(&json!("1700000000000")), 1_700_000_000);
        assert_eq!(parse_date(&json!(null)), 0);
        assert_eq!(parse_date(&json!(-1)), 0);
        assert_eq!(parse_date(&json!("not a date")), 0);
    }
}
