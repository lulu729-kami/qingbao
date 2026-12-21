use crate::feeds::{self, FetchResult};
use crate::network::{self, DocumentResponse};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use url::Url;

const DEFAULT_TIMEOUT_MS: u64 = 60_000;

const KNOWN_CATEGORIES: &[(&str, u32, &str)] = &[
    ("welfare", 36, "福利羊毛"),
    ("resource", 14, "资源荟萃"),
    ("develop", 4, "开发调优"),
    ("news", 34, "前沿快讯"),
    ("domestic", 98, "国产替代"),
    ("feedback", 2, "站务反馈"),
];

pub(crate) fn resolve_source(input: &str, title: Option<&str>) -> Result<(String, String), String> {
    let value = input.trim();
    let (url, default_title) = match value {
        "" | "latest" | "最新" => (
            "https://linux.do/latest.rss".to_owned(),
            "LINUX DO · 最新主题".to_owned(),
        ),
        "top" | "热门" => (
            "https://linux.do/top.rss".to_owned(),
            "LINUX DO · 热门主题".to_owned(),
        ),
        _ if value.starts_with("http://") || value.starts_with("https://") => {
            resolve_linuxdo_url(value)?
        }
        _ => {
            if let Some((slug, id, name)) = KNOWN_CATEGORIES
                .iter()
                .find(|(slug, id, name)| *slug == value || id.to_string() == value || *name == value)
            {
                (
                    format!("https://linux.do/c/{slug}/{id}.rss"),
                    format!("LINUX DO · {name}"),
                )
            } else {
                return Err("请填写 LINUX DO 网址（如 https://linux.do/latest.rss、帖子/分类/标签链接）或板块名称".into());
            }
        }
    };
    let final_title = title
        .filter(|t| !t.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or(default_title);
    Ok((url, final_title))
}

fn resolve_linuxdo_url(raw: &str) -> Result<(String, String), String> {
    let url = network::validated_url(raw)?;
    if url.host_str() != Some("linux.do") {
        return Err("LINUX DO 订阅地址必须来自 linux.do".into());
    }
    let segments: Vec<&str> = url
        .path_segments()
        .map(|parts| parts.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    if segments.is_empty() || segments == ["latest"] || segments == ["latest.rss"] {
        return Ok(("https://linux.do/latest.rss".into(), "LINUX DO · 最新主题".into()));
    }
    if segments == ["top"] || segments == ["top.rss"] {
        return Ok(("https://linux.do/top.rss".into(), "LINUX DO · 热门主题".into()));
    }
    // /t/topic/16266, /t/topic/16266.rss, /t/topic/16266/5, /t/<slug>/16266
    if segments.first() == Some(&"t") && segments.len() >= 2 {
        let topic_id = segments[1..]
            .iter()
            .filter_map(|seg| seg.strip_suffix(".rss").unwrap_or(seg).parse::<u64>().ok())
            .next();
        if let Some(id) = topic_id {
            return Ok((
                format!("https://linux.do/t/topic/{id}.rss"),
                format!("LINUX DO · 帖子 {id}"),
            ));
        }
    }
    // /c/feedback/2, /c/feedback/2.rss, /c/2.rss
    if segments.first() == Some(&"c") && segments.len() >= 2 {
        if segments.len() >= 3 {
            let slug = segments[1];
            let id_str = segments[2].strip_suffix(".rss").unwrap_or(segments[2]);
            if let Ok(id) = id_str.parse::<u32>() {
                let label = KNOWN_CATEGORIES
                    .iter()
                    .find(|(s, cid, _)| *s == slug || *cid == id)
                    .map(|(_, _, name)| (*name).to_owned())
                    .unwrap_or_else(|| slug.to_owned());
                return Ok((
                    format!("https://linux.do/c/{slug}/{id}.rss"),
                    format!("LINUX DO · {label}"),
                ));
            }
        } else {
            let seg = segments[1].strip_suffix(".rss").unwrap_or(segments[1]);
            if let Ok(id) = seg.parse::<u32>() {
                let label = KNOWN_CATEGORIES
                    .iter()
                    .find(|(_, cid, _)| *cid == id)
                    .map(|(_, _, name)| (*name).to_owned())
                    .unwrap_or_else(|| format!("分类 {id}"));
                return Ok((
                    format!("https://linux.do/c/{id}.rss"),
                    format!("LINUX DO · {label}"),
                ));
            }
        }
    }
    // /tag/chatgpt or /tag/chatgpt.rss
    if segments.first() == Some(&"tag") && segments.len() >= 2 {
        let tag = segments[1].strip_suffix(".rss").unwrap_or(segments[1]);
        if !tag.is_empty() {
            return Ok((
                format!("https://linux.do/tag/{tag}.rss"),
                format!("LINUX DO · #{tag}"),
            ));
        }
    }
    if url.path().ends_with(".rss") {
        return Ok((url.to_string(), "LINUX DO".into()));
    }
    Err("无法识别的 LINUX DO 地址，请填写 latest.rss、top.rss、帖子 /t/topic/<ID>.rss、分类 /c/<slug>/<ID>.rss 或标签 /tag/<tag>.rss".into())
}

pub(crate) fn rss_url(input: &str) -> Result<String, String> {
    Ok(resolve_source(input, None)?.0)
}

pub(crate) fn is_linuxdo(url: &str) -> bool {
    Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .is_some_and(|host| host == "linux.do")
}

#[tauri::command]
pub async fn test_flaresolverr(url: String) -> Result<serde_json::Value, String> {
    let endpoint = flare_endpoint(&url)?;
    let client = network::ai_api_client(network::is_direct_target(&endpoint))?;
    let session = ensure_session(&client, &endpoint, "mudu-test").await?;
    Ok(json!({ "ok": true, "endpoint": endpoint.as_str(), "session": session }))
}

fn session_for_url(url: &Url) -> String {
    let path = url
        .path()
        .trim_matches('/')
        .replace(['/', '.', '?', '&', '='], "-");
    if path.is_empty() {
        return "mudu-linuxdo".to_owned();
    }
    format!("mudu-{path}")
}

fn with_cache_buster(url: &Url) -> Url {
    let mut target = url.clone();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    target
        .query_pairs_mut()
        .append_pair("mudu_ts", &nanos.to_string());
    target
}

pub async fn fetch_source(
    url: &str,
    flaresolverr_url: Option<&str>,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
    app: Option<&AppHandle>,
) -> Result<FetchResult, String> {
    let resolved = network::validated_url(url)?;
    let session = session_for_url(&resolved);
    match fetch_document(&resolved, flaresolverr_url, etag, last_modified, allow_private, &session).await {
        Ok(DocumentResponse::NotModified { etag, last_modified }) => {
            Ok(FetchResult::NotModified { etag, last_modified })
        }
        Ok(DocumentResponse::Body {
            url,
            bytes,
            etag,
            last_modified,
        }) => {
            let (title, site_url, entries) = feeds::parse_feed(&bytes, &url)?;
            Ok(FetchResult::Updated {
                url,
                title,
                site_url,
                entries,
                etag,
                last_modified,
            })
        }
        Err(err) => {
            if err.contains("限流") {
                return Err(err);
            }
            if let Some(handle) = app {
                if let Some(dom_state) = handle.try_state::<crate::dom_agent::DomAgentState>() {
                    if let Ok(body) = crate::dom_agent::fetch_rss_via_webview(handle, &dom_state, resolved.as_str()).await {
                        if body.contains("<rss") || body.contains("<feed") {
                            let (title, site_url, entries) = feeds::parse_feed(body.as_bytes(), resolved.as_str())?;
                            return Ok(FetchResult::Updated {
                                url: resolved.to_string(),
                                title,
                                site_url,
                                entries,
                                etag: None,
                                last_modified: None,
                            });
                        }
                    }
                }
            }
            Err(err)
        }
    }
}

async fn fetch_document(
    url: &Url,
    flaresolverr_url: Option<&str>,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
    session: &str,
) -> Result<DocumentResponse, String> {
    let direct = crate::network::fetch_document(url.as_str(), etag, last_modified, allow_private).await;
    match direct {
        Ok(value) => return Ok(value),
        Err(direct_error) => {
            if direct_error.contains("429") || direct_error.to_ascii_lowercase().contains("限流") {
                return Err("LINUX DO 本轮限流，已跳过，等待下个刷新周期".into());
            }
            let configured = flaresolverr_url
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .or_else(|| std::env::var("MUDU_FLARESOLVERR_URL").ok().map(|value| value.trim().to_owned()).filter(|value| !value.is_empty()))
                    .or_else(|| Some("http://127.0.0.1:8191".to_owned()))
                    .ok_or_else(|| format!("{direct_error}；内置 FlareSolverr 也未完成请求"))?;
            let target = with_cache_buster(url);
            let body = flaresolverr_get(&configured, target.as_str(), session).await?;
            if body.contains("<rss") || body.contains("<feed") || body.trim_start().starts_with('{') {
                Ok(DocumentResponse::Body {
                    url: url.to_string(),
                    bytes: body.into_bytes(),
                    etag: None,
                    last_modified: None,
                })
            } else {
                Err(format!("FlareSolverr 没有取到订阅内容：{}", truncate(&body, 160)))
            }
        }
    }
}

async fn flaresolverr_get(base: &str, target: &str, session: &str) -> Result<String, String> {
    let endpoint = flare_endpoint(base)?;
    let client = network::ai_api_client(network::is_direct_target(&endpoint))?;
    ensure_session(&client, &endpoint, session).await?;
    match flaresolverr_request(&client, &endpoint, target, session).await {
        Ok(body) => Ok(body),
        Err(error) if error.contains("session") => {
            ensure_session(&client, &endpoint, session).await?;
            flaresolverr_request(&client, &endpoint, target, session).await
        }
        Err(error) => Err(error),
    }
}

async fn flaresolverr_request(
    client: &reqwest::Client,
    endpoint: &Url,
    target: &str,
    session: &str,
) -> Result<String, String> {
    let payload = client
        .post(endpoint.clone())
        .header("Content-Type", "application/json").body(json!({ "cmd": "request.get", "url": target, "maxTimeout": DEFAULT_TIMEOUT_MS, "session": session }).to_string())
        .send()
        .await
        .map_err(|error| format!("请求 FlareSolverr 失败：{error}"))?;
    let raw = payload.text().await.map_err(|_| "读取 FlareSolverr 返回失败".to_owned())?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "FlareSolverr 返回内容不是 JSON".to_owned())?;
    if value.get("status").and_then(Value::as_str) != Some("ok") {
        return Err(format!("FlareSolverr 失败：{}", value.get("message").and_then(Value::as_str).unwrap_or("未知错误")));
    }
    solution_body(&value)
}

async fn ensure_session(client: &reqwest::Client, endpoint: &Url, session: &str) -> Result<String, String> {
    let response = client
        .post(endpoint.clone())
        .header("Content-Type", "application/json").body(json!({ "cmd": "sessions.create", "session": session }).to_string())
        .send()
        .await
        .map_err(|error| format!("创建 FlareSolverr session 失败：{error}"))?;
    let raw = response.text().await.map_err(|_| "读取 FlareSolverr session 返回失败".to_owned())?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "创建 FlareSolverr session 失败的返回不是 JSON".to_owned())?;
    let status = value.get("status").and_then(Value::as_str).unwrap_or("");
    let message = value.get("message").and_then(Value::as_str).unwrap_or("");
    if status == "ok" || message.to_ascii_lowercase().contains("already exists") {
        Ok(session.to_owned())
    } else {
        Err(format!("创建 FlareSolverr session 失败：{message}"))
    }
}

fn solution_body(value: &Value) -> Result<String, String> {
    let solution = value.get("solution").ok_or("FlareSolverr 没有返回 solution")?;
    let status = solution.get("status").and_then(Value::as_u64).unwrap_or(0);
    let raw = solution.get("response").and_then(Value::as_str).unwrap_or("");
    if status == 429 {
        return Err("LINUX DO 本轮限流，已跳过，等待下个刷新周期".into());
    }
    if status != 200 {
        return Err(format!("FlareSolverr 取 RSS 返回 HTTP {status}"));
    }
    if let Some(start) = raw.find("<pre") {
        if let Some(open_end) = raw[start..].find('>') {
            let content_start = start + open_end + 1;
            if let Some(close) = raw[content_start..].find("</pre>") {
                return Ok(decode_entities(&raw[content_start..content_start + close]));
            }
        }
    }
    Ok(raw.to_owned())
}

pub(crate) fn flare_endpoint(base: &str) -> Result<Url, String> {
    let base = base.trim();
    if base.is_empty() {
        return Err("FlareSolverr 地址不能为空".into());
    }
    let mut url = Url::parse(base).map_err(|_| "FlareSolverr 地址不是有效网址".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("FlareSolverr 地址只支持 http / https".into());
    }
    let path = url.path().trim_end_matches('/');
    let normalized = path.strip_suffix("/v1").unwrap_or(path);
    url.set_path(&format!("{normalized}/v1"));
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn truncate(text: &str, limit: usize) -> String {
    let value = text.trim();
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut result: String = value.chars().take(limit).collect();
    result.push('…');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_known_linuxdo_boards() {
        assert_eq!(
            resolve_source("welfare", None).unwrap(),
            ("https://linux.do/c/welfare/36.rss".into(), "LINUX DO · 福利羊毛".into())
        );
        assert_eq!(resolve_source("14", None).unwrap().0, "https://linux.do/c/resource/14.rss");
        assert_eq!(resolve_source("develop", None).unwrap().0, "https://linux.do/c/develop/4.rss");
        assert_eq!(resolve_source("news", None).unwrap().0, "https://linux.do/c/news/34.rss");
        assert_eq!(resolve_source("domestic", None).unwrap().0, "https://linux.do/c/domestic/98.rss");
        assert_eq!(
            resolve_source("https://linux.do/latest.rss", None).unwrap(),
            ("https://linux.do/latest.rss".into(), "LINUX DO · 最新主题".into())
        );
        assert_eq!(
            resolve_source("https://linux.do/top.rss", None).unwrap(),
            ("https://linux.do/top.rss".into(), "LINUX DO · 热门主题".into())
        );
        assert_eq!(
            resolve_source("https://linux.do/t/topic/16266/12", None).unwrap(),
            ("https://linux.do/t/topic/16266.rss".into(), "LINUX DO · 帖子 16266".into())
        );
        assert_eq!(
            resolve_source("https://linux.do/t/topic/16266.rss", None).unwrap(),
            ("https://linux.do/t/topic/16266.rss".into(), "LINUX DO · 帖子 16266".into())
        );
        assert_eq!(
            resolve_source("https://linux.do/c/feedback/2.rss", None).unwrap(),
            ("https://linux.do/c/feedback/2.rss".into(), "LINUX DO · 站务反馈".into())
        );
        assert_eq!(
            resolve_source("https://linux.do/tag/chatgpt.rss", None).unwrap(),
            ("https://linux.do/tag/chatgpt.rss".into(), "LINUX DO · #chatgpt".into())
        );
        assert!(resolve_source("unknown", None).is_err());
    }

    #[test]
    fn flare_endpoint_normalizes_v1() {
        assert_eq!(flare_endpoint("http://127.0.0.1:8191").unwrap().as_str(), "http://127.0.0.1:8191/v1");
        assert_eq!(flare_endpoint("http://127.0.0.1:8191/v1/").unwrap().as_str(), "http://127.0.0.1:8191/v1");
        assert!(flare_endpoint("ftp://127.0.0.1:8191").is_err());
    }

    #[test]
    fn extracts_json_wrapped_feed_from_pre() {
        let value: Value = serde_json::from_str(r#"{"solution":{"status":200,"response":"<html><body><pre>&lt;rss&gt;&lt;channel&gt;&lt;/channel&gt;&lt;/rss&gt;</pre></body></html>"}}"#).unwrap();
        assert_eq!(solution_body(&value).unwrap(), "<rss><channel></channel></rss>");
        let limited: Value = serde_json::from_str(r#"{"solution":{"status":429,"response":""}}"#).unwrap();
        assert!(solution_body(&limited).unwrap_err().contains("限流"));
    }
}


