//! Native public APIs. These sources deliberately do not pass through RSSHub.
//! API contracts: https://docs.github.com/en/rest/releases/releases and
//! https://github.com/HackerNews/API .

use crate::{
    feeds::{FeedEntry, FetchResult},
    network::{fetch_document, fetch_json_document, validated_url, DocumentResponse},
};
use chrono::NaiveDateTime;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use url::Url;

const ENTRY_LIMIT: usize = 30;
const HN_API: &str = "https://hacker-news.firebaseio.com/v0/";

pub fn resolve_source(kind: &str, input: &str) -> Result<(String, String), String> {
    match kind {
        "github" => {
            if let Some(query) = github_search_query(input)? {
                return Ok((github_search_api(&query), format!("GitHub 项目发现 · {query}")));
            }
            let (owner, repo) = github_repository(input)?;
            Ok((github_api(&owner, &repo), format!("{owner}/{repo} · Releases")))
        }
        "hackernews" => {
            let board = hn_board(input)?;
            Ok((format!("{HN_API}{}.json", board.endpoint()), board.title().to_owned()))
        }
        _ => Err("未知的平台订阅类型".into()),
    }
}

pub async fn fetch_source(
    kind: &str,
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    match kind {
        "github" => fetch_github(url, etag, last_modified, allow_private).await,
        "hackernews" => fetch_hackernews(url, allow_private).await,
        _ => Err("未知的平台订阅类型".into()),
    }
}

fn checked_input(input: &str) -> Result<&str, String> {
    let input = input.trim();
    if input.is_empty()
        || input.len() > 4096
        || input.contains('\\')
        || input.chars().any(|value| value.is_control() || value.is_whitespace())
    {
        return Err("请填写有效的平台地址或标识".into());
    }
    Ok(input)
}

fn public_url(input: &str) -> Result<Url, String> {
    let url = validated_url(input)?;
    // validated_url removes fragments; reject them before parsing as well so
    // an ambiguous repository/board identifier cannot silently change meaning.
    if url.scheme() != "https" || url.port().is_some() || input.contains('#') {
        return Err("请使用不带端口或片段的官方 HTTPS 地址".into());
    }
    Ok(url)
}

fn valid_owner(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 39
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
        && !value.contains("--")
}

fn valid_repo(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value != "."
        && value != ".."
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

fn github_repository(input: &str) -> Result<(String, String), String> {
    let input = checked_input(input)?;
    let segments = if input.contains("://") {
        let url = public_url(input)?;
        let parts: Vec<_> = url.path().trim_matches('/').split('/').map(str::to_owned).collect();
        match url.host_str() {
            Some("github.com") if url.query().is_none() => {
                if parts.len() != 2 && !(parts.len() == 3 && parts[2] == "releases") {
                    return Err("请填写 GitHub 仓库主页或 Releases 页面，例如 tauri-apps/tauri".into());
                }
                vec![parts[0].clone(), parts[1].clone()]
            }
            Some("api.github.com") if parts.len() == 4 && parts[0] == "repos" && parts[3] == "releases" => {
                let query: Vec<_> = url.query_pairs().collect();
                if query.len() != 1 || query[0].0 != "per_page" || query[0].1 != "30" {
                    return Err("GitHub Releases API 地址参数无效".into());
                }
                vec![parts[1].clone(), parts[2].clone()]
            }
            _ => return Err("请填写 github.com 的仓库地址，例如 tauri-apps/tauri".into()),
        }
    } else {
        input.split('/').map(str::to_owned).collect()
    };
    if segments.len() != 2 || !valid_owner(&segments[0]) || !valid_repo(&segments[1]) {
        return Err("GitHub 仓库格式应为 owner/repo，例如 tauri-apps/tauri".into());
    }
    // Repository names and owners are case insensitive on GitHub. Store one
    // canonical URL so variants cannot create duplicate subscriptions.
    Ok((segments[0].to_ascii_lowercase(), segments[1].to_ascii_lowercase()))
}

fn github_api(owner: &str, repo: &str) -> String {
    format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=30")
}

fn normalize_search_query(query: &str) -> Result<String, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 || query.chars().any(char::is_control) {
        return Err("GitHub 搜索条件请填写 1–200 个字符，例如 is:public 或 topic:machine-learning".into());
    }
    Ok(query.to_owned())
}

fn github_search_query(input: &str) -> Result<Option<String>, String> {
    let input = input.trim();
    if let Some(query) = input.strip_prefix("search:") {
        return normalize_search_query(query).map(Some);
    }
    if input.contains("://") {
        let url = public_url(checked_input(input)?)?;
        if url.host_str() == Some("api.github.com") && url.path() == "/search/repositories" {
            let pairs: Vec<_> = url.query_pairs().collect();
            if pairs.len() != 4
                || pairs.iter().filter(|(key, _)| key == "q").count() != 1
                || pairs.iter().filter(|(key, value)| key == "sort" && value == "stars").count() != 1
                || pairs.iter().filter(|(key, value)| key == "order" && value == "desc").count() != 1
                || pairs.iter().filter(|(key, value)| key == "per_page" && value == "30").count() != 1
            {
                return Err("GitHub 项目搜索 API 地址参数无效".into());
            }
            let query = pairs.iter().find(|(key, _)| key == "q").map(|(_, value)| value.as_ref()).unwrap_or_default();
            return normalize_search_query(query).map(Some);
        }
    }
    Ok(None)
}

fn expand_search_placeholders(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    let mut rest = query;
    while let Some(start) = rest.find("{{days_ago:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 11..];
        if let Some(end) = after.find("}}") {
            if let Ok(days) = after[..end].trim().parse::<i64>() {
                let clamped = days.clamp(1, 3650);
                let date = (chrono::Utc::now() - chrono::Duration::days(clamped)).format("%Y-%m-%d");
                out.push_str(&date.to_string());
                rest = &after[end + 2..];
                continue;
            }
        }
        out.push_str("{{days_ago:");
        rest = after;
    }
    out.push_str(rest);
    out
}

fn github_search_api(query: &str) -> String {
    let expanded = expand_search_placeholders(query);
    let mut url = Url::parse("https://api.github.com/search/repositories").expect("static GitHub search URL");
    url.query_pairs_mut().append_pair("q", &expanded).append_pair("sort", "stars")
        .append_pair("order", "desc").append_pair("per_page", "30");
    url.to_string()
}

async fn fetch_github(
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    if let Some(query) = github_search_query(url)? {
        return fetch_github_search(&query, etag, last_modified, allow_private).await;
    }
    let (owner, repo) = github_repository(url)?;
    let api_url = github_api(&owner, &repo);
    match fetch_json_document(&api_url, etag, last_modified, allow_private)
        .await
        .map_err(github_error)?
    {
        DocumentResponse::NotModified { etag, last_modified } => {
            Ok(FetchResult::NotModified { etag, last_modified })
        }
        DocumentResponse::Body { bytes, etag, last_modified, .. } => {
            let entries = parse_github(&bytes, &owner, &repo)?;
            Ok(FetchResult::Updated {
                url: api_url,
                title: format!("{owner}/{repo} · Releases"),
                site_url: Some(format!("https://github.com/{owner}/{repo}/releases")),
                entries,
                etag,
                last_modified,
            })
        }
    }
}

fn github_error(error: String) -> String {
    if error.contains("HTTP 403") || error.contains("限制请求频率") {
        "GitHub 暂时限制访问或匿名请求额度已用完，请稍后重试".into()
    } else if error.contains("HTTP 404") {
        "未找到公开 GitHub 仓库，请检查 owner/repo；私有仓库暂不支持".into()
    } else {
        format!("GitHub API 请求失败 · {error}")
    }
}

#[derive(Deserialize)]
struct GithubRelease {
    id: u64,
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    author: Option<GithubAuthor>,
}

#[derive(Deserialize)]
struct GithubAuthor {
    login: String,
}

fn parse_github(bytes: &[u8], owner: &str, repo: &str) -> Result<Vec<FeedEntry>, String> {
    let releases: Vec<GithubRelease> = serde_json::from_slice(bytes)
        .map_err(|_| "GitHub 返回的版本数据格式无效".to_owned())?;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for release in releases.into_iter().filter(|release| !release.draft && release.id > 0).take(ENTRY_LIMIT) {
        if !seen.insert(release.id) { continue; }
        let title = release.name.as_deref().map(plain_text).filter(|value| !value.is_empty())
            .unwrap_or_else(|| plain_text(&release.tag_name));
        let title = if release.prerelease { format!("[预发布] {title}") } else { title };
        let mut fallback = Url::parse(&format!("https://github.com/{owner}/{repo}/releases/tag/"))
            .map_err(|_| "GitHub 仓库地址无效".to_owned())?;
        fallback.path_segments_mut().map_err(|_| "GitHub 仓库地址无效".to_owned())?
            .pop_if_empty().push(&release.tag_name);
        let url = release.html_url.as_deref().and_then(|input| {
            let url = public_url(input).ok()?;
            let parts: Vec<_> = url.path_segments()?.collect();
            (url.host_str() == Some("github.com")
                && parts.len() >= 5
                && parts[0].eq_ignore_ascii_case(owner)
                && parts[1].eq_ignore_ascii_case(repo)
                && parts[2] == "releases" && parts[3] == "tag")
                .then(|| url.to_string())
        }).unwrap_or_else(|| fallback.to_string());
        let body = release.body.unwrap_or_default();
        let summary = plain_text(&body).chars().take(320).collect();
        // Release notes are Markdown. Render their source as escaped text
        // rather than treating remote Markdown/HTML as trusted markup.
        let content_html = format!("<p>版本：{}{} · <a href=\"{}\">查看 GitHub 发布页</a></p><p>{}</p>",
            escape_html(&release.tag_name), if release.prerelease { "（预发布）" } else { "" },
            escape_html(&url), escape_html(&body).replace('\n', "<br>"));
        let published_at = release.published_at.as_deref()
            .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
            .or_else(|| release.created_at.as_deref().and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok()))
            .map(|value| value.timestamp()).unwrap_or(0);
        entries.push(FeedEntry {
            external_id: format!("github:release:{}", release.id),
            title, url,
            author: release.author.map(|author| plain_text(&author.login)).unwrap_or_default(),
            summary, content_html, published_at,
            source_rank: None,
            kind: "article".into(), cover_url: None, bvid: None, media_url: None, media_mime: None,
        });
    }
    Ok(entries)
}

async fn fetch_github_search(
    query: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    let api_url = github_search_api(query);
    match fetch_json_document(&api_url, etag, last_modified, allow_private).await.map_err(github_error)? {
        DocumentResponse::NotModified { etag, last_modified } => Ok(FetchResult::NotModified { etag, last_modified }),
        DocumentResponse::Body { bytes, etag, last_modified, .. } => {
            let entries = parse_github_search(&bytes)?;
            let mut site_url = Url::parse("https://github.com/search").expect("static GitHub search URL");
            site_url.query_pairs_mut().append_pair("q", query).append_pair("type", "repositories")
                .append_pair("s", "stars").append_pair("o", "desc");
            Ok(FetchResult::Updated {
                url: api_url,
                title: format!("GitHub 项目发现 · {query}（按 Stars 排序）"),
                site_url: Some(site_url.to_string()), entries, etag, last_modified,
            })
        }
    }
}

#[derive(Deserialize)]
struct GithubSearch { items: Vec<GithubRepository> }

#[derive(Deserialize)]
struct GithubRepository {
    id: u64,
    full_name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    stargazers_count: u64,
    #[serde(default)]
    forks_count: u64,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    owner: Option<GithubAuthor>,
}

fn parse_github_search(bytes: &[u8]) -> Result<Vec<FeedEntry>, String> {
    let search: GithubSearch = serde_json::from_slice(bytes)
        .map_err(|_| "GitHub 返回的项目搜索数据格式无效".to_owned())?;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for (rank, item) in search.items.into_iter().take(ENTRY_LIMIT).enumerate() {
        if item.id == 0 || !seen.insert(item.id) { continue; }
        let (owner, repo) = github_repository(&item.full_name)?;
        let canonical = format!("https://github.com/{owner}/{repo}");
        let url = item.html_url.as_deref().and_then(|input| {
            let parsed = public_url(input).ok()?;
            (parsed.host_str() == Some("github.com")
                && parsed.path().trim_matches('/').eq_ignore_ascii_case(&format!("{owner}/{repo}"))
                && parsed.query().is_none()).then(|| parsed.to_string())
        }).unwrap_or(canonical);
        let description = item.description.as_deref().map(plain_text).unwrap_or_default();
        let language = item.language.as_deref().map(plain_text).filter(|value| !value.is_empty());
        let created_date = item.created_at.as_deref()
            .and_then(|value| value.get(..10))
            .filter(|value| value.len() == 10 && value.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
        let anomaly_flag = if item.stargazers_count >= 150 && item.forks_count == 0 {
            " · ⚠ 零 Fork 高 Star"
        } else {
            ""
        };
        let metadata = format!(
            "第 {} 名 · {} Stars · {} Forks{}{}{}",
            rank + 1,
            item.stargazers_count,
            item.forks_count,
            language.map(|value| format!(" · {value}")).unwrap_or_default(),
            created_date.map(|value| format!(" · 创建于 {value}")).unwrap_or_default(),
            anomaly_flag,
        );
        let summary = format!("{metadata}{}", if description.is_empty() { String::new() } else { format!(" · {description}") })
            .chars().take(320).collect();
        let content_html = format!("<p>{}</p><p>{}</p><p><a href=\"{}\">查看 GitHub 仓库</a></p>",
            escape_html(&metadata), escape_html(&description), escape_html(&url));
        let published_at = item.updated_at.as_deref().and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
            .map(|value| value.timestamp()).unwrap_or(0);
        entries.push(FeedEntry {
            external_id: format!("github:repository:{}", item.id), title: item.full_name,
            url, author: item.owner.map(|owner| plain_text(&owner.login)).unwrap_or(owner), summary,
            content_html, published_at, source_rank: Some(rank as i64), kind: "article".into(),
            cover_url: None, bvid: None, media_url: None, media_mime: None,
        });
    }
    Ok(entries)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum HnBoard { Top, New, Best, Ask, Show, Job }

impl HnBoard {
    fn endpoint(self) -> &'static str {
        match self { Self::Top => "topstories", Self::New => "newstories", Self::Best => "beststories", Self::Ask => "askstories", Self::Show => "showstories", Self::Job => "jobstories" }
    }
    fn title(self) -> &'static str {
        match self { Self::Top => "Hacker News · 热门", Self::New => "Hacker News · 最新", Self::Best => "Hacker News · 精选", Self::Ask => "Hacker News · Ask HN", Self::Show => "Hacker News · Show HN", Self::Job => "Hacker News · 招聘" }
    }
    fn site_path(self) -> &'static str {
        match self { Self::Top => "news", Self::New => "newest", Self::Best => "best", Self::Ask => "ask", Self::Show => "show", Self::Job => "jobs" }
    }
}

fn hn_board(input: &str) -> Result<HnBoard, String> {
    let input = checked_input(input)?;
    let identifier = if input.contains("://") {
        let url = public_url(input)?;
        if url.query().is_some() { return Err("Hacker News 榜单地址不能包含查询参数".into()); }
        match url.host_str() {
            Some("news.ycombinator.com") => url.path().trim_matches('/').to_owned(),
            Some("hacker-news.firebaseio.com") => {
                let path = url.path().strip_prefix("/v0/")
                    .and_then(|value| value.strip_suffix(".json"))
                    .ok_or("Hacker News API 榜单地址无效")?;
                path.to_owned()
            }
            _ => return Err("请填写 Hacker News 官方榜单地址或 top/new/best/ask/show/job".into()),
        }
    } else { input.to_owned() };
    match identifier.as_str() {
        "" | "top" | "news" | "topstories" => Ok(HnBoard::Top),
        "new" | "newest" | "newstories" => Ok(HnBoard::New),
        "best" | "beststories" => Ok(HnBoard::Best),
        "ask" | "askstories" => Ok(HnBoard::Ask),
        "show" | "showstories" => Ok(HnBoard::Show),
        "job" | "jobs" | "jobstories" => Ok(HnBoard::Job),
        _ => Err("请选择 top、new、best、ask、show 或 job 榜单".into()),
    }
}

async fn fetch_hackernews(url: &str, allow_private: bool) -> Result<FetchResult, String> {
    let board = hn_board(url)?;
    let page_url = format!("https://news.ycombinator.com/{}", board.site_path());
    let entries = match fetch_hn_via_playwright(&page_url).await {
        Ok(list) if !list.is_empty() => list,
        _ => {
            let bytes = match fetch_document(&page_url, None, None, allow_private)
                .await
                .map_err(|error| format!("Hacker News 页面请求失败 · {error}"))?
            {
                DocumentResponse::Body { bytes, .. } => bytes,
                DocumentResponse::NotModified { .. } => {
                    return Err("Hacker News 未返回页面数据，请重试".into())
                }
            };
            let html = String::from_utf8_lossy(&bytes);
            parse_hn_html(&html)?
        }
    };
    if entries.is_empty() {
        return Err("Hacker News 暂未解析到有效条目，请稍后重试".into());
    }
    Ok(FetchResult::Updated {
        url: page_url.clone(),
        title: board.title().to_owned(),
        site_url: Some(page_url),
        entries,
        etag: None,
        last_modified: None,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaywrightHnOutput {
    ok: bool,
    #[serde(default)]
    items: Vec<PlaywrightHnItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaywrightHnItem {
    id: u64,
    rank: usize,
    title: String,
    url: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    score: String,
    #[serde(default)]
    comments: String,
    #[serde(default)]
    age_title: String,
}

fn find_playwright_script() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("scripts").join("playwright-fetch.mjs"));
            candidates.push(dir.join("..").join("scripts").join("playwright-fetch.mjs"));
            candidates.push(dir.join("..").join("..").join("scripts").join("playwright-fetch.mjs"));
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("scripts")
            .join("playwright-fetch.mjs"),
    );
    candidates.into_iter().find(|p| p.is_file())
}

async fn fetch_hn_via_playwright(page_url: &str) -> Result<Vec<FeedEntry>, String> {
    let script = find_playwright_script().ok_or_else(|| "未找到 playwright-fetch.mjs".to_owned())?;
    let target = page_url.to_owned();
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(35),
        tokio::task::spawn_blocking(move || {
            let mut cmd = std::process::Command::new("node");
            cmd.arg(&script)
                .arg("--mode")
                .arg("hn")
                .arg("--url")
                .arg(&target)
                .arg("--limit")
                .arg(ENTRY_LIMIT.to_string());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.output()
        }),
    )
    .await
    .map_err(|_| "Playwright 抓取超时".to_owned())?
    .map_err(|e| format!("Playwright 任务异常: {e}"))?
    .map_err(|e| format!("启动 Playwright 失败: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Playwright 执行失败: {}", stderr.trim()));
    }
    let parsed: PlaywrightHnOutput = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Playwright 输出解析失败: {e}"))?;
    if !parsed.ok {
        return Err("Playwright 未返回成功状态".into());
    }
    let mut entries = Vec::with_capacity(parsed.items.len());
    let mut seen = HashSet::new();
    for item in parsed.items {
        if item.id == 0 || !seen.insert(item.id) {
            continue;
        }
        let title = item.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            continue;
        }
        let discussion = format!("https://news.ycombinator.com/item?id={}", item.id);
        let url = validated_url(&item.url)
            .ok()
            .map(|u| u.to_string())
            .unwrap_or_else(|| discussion.clone());
        let mut parts = vec![format!("榜单第 {} 名", item.rank)];
        if !item.score.is_empty() {
            parts.push(item.score);
        }
        if !item.comments.is_empty() {
            parts.push(item.comments);
        }
        let summary = parts.join(" · ");
        let content_html = format!(
            "<p>{} · <a href=\"{}\">查看 HN 讨论</a></p>",
            escape_html(&summary),
            escape_html(&discussion)
        );
        entries.push(FeedEntry {
            external_id: format!("hackernews:{}", item.id),
            title,
            url,
            author: item.author.trim().to_owned(),
            summary,
            content_html,
            published_at: parse_hn_timestamp(&item.age_title),
            kind: "article".into(),
            cover_url: None,
            source_rank: Some(item.rank.saturating_sub(1) as i64),
            bvid: None,
            media_url: None,
            media_mime: None,
        });
    }
    Ok(entries)
}

pub(crate) fn parse_hn_html(html: &str) -> Result<Vec<FeedEntry>, String> {
    let document = Html::parse_document(html);
    let row_sel = Selector::parse("tr.athing").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let title_sel = Selector::parse(".titleline > a").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let rank_sel = Selector::parse(".rank").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let score_sel = Selector::parse(".score").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let user_sel = Selector::parse(".hnuser").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let age_sel = Selector::parse(".age").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let link_sel = Selector::parse("a").map_err(|e| format!("HN 选择器错误: {e}"))?;
    let base = Url::parse("https://news.ycombinator.com/").expect("static HN base URL");

    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    for (idx, row) in document.select(&row_sel).enumerate() {
        if entries.len() >= ENTRY_LIMIT {
            break;
        }
        let id = row
            .value()
            .attr("id")
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .filter(|id| *id > 0);
        let Some(id) = id else { continue };
        if !seen.insert(id) {
            continue;
        }

        let Some(title_el) = row.select(&title_sel).next() else {
            continue;
        };
        let title = title_el
            .text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if title.is_empty() {
            continue;
        }

        let discussion = format!("https://news.ycombinator.com/item?id={id}");
        let raw_href = title_el.value().attr("href").unwrap_or("").trim();
        let url = base
            .join(raw_href)
            .ok()
            .and_then(|u| validated_url(u.as_str()).ok())
            .map(|u| u.to_string())
            .unwrap_or_else(|| discussion.clone());

        let rank = row
            .select(&rank_sel)
            .next()
            .and_then(|el| {
                el.text()
                    .collect::<String>()
                    .trim()
                    .trim_end_matches('.')
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or(idx + 1);

        let subtext_row = row
            .next_siblings()
            .filter_map(ElementRef::wrap)
            .find(|el| el.value().name() == "tr");

        let mut score_text = String::new();
        let mut author = String::new();
        let mut published_at = 0_i64;
        let mut comments_text = String::new();

        if let Some(sub) = subtext_row {
            if let Some(el) = sub.select(&score_sel).next() {
                score_text = el.text().collect::<String>().trim().to_owned();
            }
            if let Some(el) = sub.select(&user_sel).next() {
                author = el.text().collect::<String>().trim().to_owned();
            }
            if let Some(el) = sub.select(&age_sel).next() {
                if let Some(attr) = el.value().attr("title") {
                    published_at = parse_hn_timestamp(attr);
                }
            }
            for a in sub.select(&link_sel) {
                let href = a.value().attr("href").unwrap_or("");
                if href.starts_with("item?id=") {
                    let txt = a.text().collect::<String>().replace('\u{a0}', " ");
                    let trimmed = txt.trim();
                    if trimmed.contains("comment") || trimmed == "discuss" {
                        comments_text = trimmed.to_owned();
                    }
                }
            }
        }

        let mut parts = vec![format!("榜单第 {rank} 名")];
        if !score_text.is_empty() {
            parts.push(score_text);
        }
        if !comments_text.is_empty() {
            parts.push(comments_text);
        }
        let summary = parts.join(" · ");
        let content_html = format!(
            "<p>{} · <a href=\"{}\">查看 HN 讨论</a></p>",
            escape_html(&summary),
            escape_html(&discussion)
        );

        entries.push(FeedEntry {
            external_id: format!("hackernews:{id}"),
            title,
            url,
            author,
            summary,
            content_html,
            published_at,
            kind: "article".into(),
            cover_url: None,
            source_rank: Some(rank.saturating_sub(1) as i64),
            bvid: None,
            media_url: None,
            media_mime: None,
        });
    }

    Ok(entries)
}

fn parse_hn_timestamp(raw: &str) -> i64 {
    for part in raw.split_whitespace() {
        if let Ok(ts) = part.parse::<i64>() {
            return ts.max(0);
        }
        if let Ok(dt) = NaiveDateTime::parse_from_str(part, "%Y-%m-%dT%H:%M:%S") {
            return dt.and_utc().timestamp().max(0);
        }
    }
    0
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendingRepoMetric {
    pub repo: String,
    pub rank: usize,
    pub language: Option<String>,
    pub language_color: Option<String>,
    pub stars: Option<u64>,
    pub forks: Option<u64>,
    pub stars_added: Option<u64>,
    pub stars_added_label: Option<String>,
    pub description: String,
}

fn trending_cache() -> &'static Mutex<HashMap<String, (Instant, Vec<TrendingRepoMetric>)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<TrendingRepoMetric>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn parse_grouped_u64(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { None } else { digits.parse::<u64>().ok() }
}

pub async fn fetch_github_trending_metrics(since: &str) -> Result<Vec<TrendingRepoMetric>, String> {
    let period = match since.trim().to_ascii_lowercase().as_str() {
        "weekly" => "weekly",
        "monthly" => "monthly",
        _ => "daily",
    };
    if let Ok(guard) = trending_cache().lock() {
        if let Some((fetched_at, cached)) = guard.get(period) {
            if fetched_at.elapsed() < Duration::from_secs(600) {
                return Ok(cached.clone());
            }
        }
    }

    let url = format!("https://github.com/trending?since={period}");
    let bytes = match fetch_document(&url, None, None, false).await? {
        DocumentResponse::Body { bytes, .. } => bytes,
        DocumentResponse::NotModified { .. } => return Ok(Vec::new()),
    };
    let html = String::from_utf8_lossy(&bytes);
    let doc = Html::parse_document(&html);
    let row_sel = Selector::parse("article.Box-row").unwrap();
    let link_sel = Selector::parse("h2 a[href]").unwrap();
    let lang_sel = Selector::parse("[itemprop='programmingLanguage']").unwrap();
    let color_sel = Selector::parse(".repo-language-color").unwrap();
    let star_sel = Selector::parse("a[href$='/stargazers']").unwrap();
    let fork_sel = Selector::parse("a[href$='/forks']").unwrap();
    let added_sel = Selector::parse("span.float-sm-right").unwrap();
    let description_sel = Selector::parse("p").unwrap();

    let mut items = Vec::new();
    for (idx, row) in doc.select(&row_sel).enumerate() {
        let Some(href) = row.select(&link_sel).next().and_then(|el| el.value().attr("href")) else {
            continue;
        };
        let repo = href.trim_matches('/').to_ascii_lowercase();
        if !repo.contains('/') {
            continue;
        }
        let language = row
            .select(&lang_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_owned())
            .filter(|s| !s.is_empty());
        let language_color = row
            .select(&color_sel)
            .next()
            .and_then(|el| el.value().attr("style"))
            .and_then(|style| {
                style
                    .split(';')
                    .find_map(|part| part.trim().strip_prefix("background-color:"))
                    .map(|v| v.trim().to_owned())
            })
            .filter(|s| s.starts_with('#') && s.len() <= 9);
        let stars = row
            .select(&star_sel)
            .next()
            .and_then(|el| parse_grouped_u64(&el.text().collect::<String>()));
        let forks = row
            .select(&fork_sel)
            .next()
            .and_then(|el| parse_grouped_u64(&el.text().collect::<String>()));
        let added_raw = row
            .select(&added_sel)
            .next()
            .map(|el| el.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty());
        let stars_added = added_raw.as_deref().and_then(parse_grouped_u64);
        let description = row.select(&description_sel).next()
            .map(|el| el.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        items.push(TrendingRepoMetric {
            repo,
            description,
            rank: idx + 1,
            language,
            language_color,
            stars,
            forks,
            stars_added,
            stars_added_label: added_raw,
        });
    }

    if let Ok(mut guard) = trending_cache().lock() {
        guard.insert(period.to_owned(), (Instant::now(), items.clone()));
    }
    Ok(items)
}

#[cfg(test)]
#[derive(Deserialize)]
struct HnItem {
    id: u64,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    deleted: bool,
    #[serde(default)]
    dead: bool,
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    by: String,
    #[serde(default)]
    score: u64,
    #[serde(default)]
    descendants: u64,
    #[serde(default)]
    time: i64,
}

#[cfg(test)]
fn parse_hn_item(bytes: &[u8], expected_id: u64, rank: usize) -> Result<Option<FeedEntry>, String> {
    let item: Option<HnItem> = serde_json::from_slice(bytes)
        .map_err(|_| format!("Hacker News 条目 {expected_id} 数据格式无效"))?;
    let Some(item) = item else { return Ok(None); };
    if item.id != expected_id { return Err("Hacker News 返回的条目编号不一致".into()); }
    if item.deleted || item.dead || !matches!(item.kind.as_str(), "story" | "job") { return Ok(None); }
    let title = plain_text(&item.title);
    if title.is_empty() { return Ok(None); }
    let discussion = format!("https://news.ycombinator.com/item?id={}", item.id);
    let url = item.url.as_deref().and_then(|input| validated_url(input).ok())
        .map(|url| url.to_string()).unwrap_or_else(|| discussion.clone());
    let summary = format!("榜单第 {rank} 名 · {} 分 · {} 条评论", item.score, item.descendants);
    let text = item.text.unwrap_or_default();
    let content_html = format!("<p>{} · <a href=\"{}\">查看 HN 讨论</a></p>{}",
        escape_html(&summary), escape_html(&discussion), sanitize_hn_html(&text));
    Ok(Some(FeedEntry {
        external_id: format!("hackernews:{}", item.id),
        title, url, author: plain_text(&item.by), summary, content_html,
        published_at: item.time.max(0), kind: "article".into(), cover_url: None,
        source_rank: Some(rank.saturating_sub(1) as i64),
        bvid: None, media_url: None, media_mime: None,
    }))
}

fn plain_text(input: &str) -> String {
    let clean = ammonia::Builder::empty().clean(input).to_string();
    Html::parse_fragment(&clean).root_element().text()
        .flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ")
}

fn escape_html(input: &str) -> String {
    input.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#39;")
}

#[cfg(test)]
fn sanitize_hn_html(input: &str) -> String {
    let base = Url::parse("https://news.ycombinator.com/").expect("static HN base URL");
    ammonia::Builder::default()
        .rm_tags(&["iframe", "script", "style", "form", "input", "button", "video", "audio", "source", "object", "embed"])
        .add_clean_content_tags(&["iframe", "script", "style", "object"])
        .url_schemes(["http", "https"].into_iter().collect())
        .url_relative(ammonia::UrlRelative::RewriteWithBase(base))
        .clean(input).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_resolves_repository_and_official_urls_to_one_source() {
        let canonical = "https://api.github.com/repos/tauri-apps/tauri/releases?per_page=30";
        for input in ["Tauri-Apps/Tauri", "https://github.com/tauri-apps/tauri", "https://github.com/tauri-apps/tauri/releases/", canonical] {
            assert_eq!(resolve_source("github", input).unwrap().0, canonical);
        }
    }

    #[test]
    fn github_rejects_ambiguous_or_untrusted_repository_inputs() {
        for input in ["https://github.com.evil.example/a/b", "https://user@github.com/a/b", "https://github.com/a/b/issues", "https://github.com/a/b?tab=readme", "https://github.com/a/b#readme", "https://api.github.com/repos/a/b/releases?per_page=100", "https://api.github.com/repos/a/b/releases?per_page=30&page=2", "a/b/c", "../b", "a/%2e%2e", "a/b\\c", "http://github.com/a/b", "https://github.com:444/a/b"] {
            assert!(resolve_source("github", input).is_err(), "accepted {input}");
        }
    }

    #[test]
    fn github_releases_have_stable_ids_safe_notes_and_prerelease_labels() {
        let bytes = br#"[
          {"id":12,"tag_name":"v1","name":"First","body":"<script>alert(1)</script>\n# Notes","html_url":"javascript:alert(1)","published_at":"2026-01-01T00:00:00Z","author":{"login":"author"}},
          {"id":13,"tag_name":"v2-beta","name":null,"prerelease":true,"body":null},
          {"id":14,"tag_name":"draft","draft":true},
          {"id":12,"tag_name":"duplicate"}
        ]"#;
        let entries = parse_github(bytes, "owner", "repo").unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].external_id, "github:release:12");
        assert_eq!(entries[0].url, "https://github.com/owner/repo/releases/tag/v1");
        assert!(!entries[0].content_html.contains("<script>"));
        assert!(entries[0].content_html.contains("&lt;script&gt;"));
        assert_eq!(entries[0].published_at, 1_767_225_600);
        assert_eq!(entries[0].source_rank, None);
        assert_eq!(entries[1].title, "[预发布] v2-beta");
        assert!(parse_github(br#"{"message":"API rate limit exceeded"}"#, "o", "r").is_err());
        assert!(parse_github(b"[]", "o", "r").unwrap().is_empty());
    }

    #[test]
    fn github_search_canonicalizes_conditions_and_rejects_unknown_parameters() {
        let (canonical, title) = resolve_source("github", "search:is:public").unwrap();
        assert!(canonical.contains("q=is%3Apublic"));
        assert!(canonical.ends_with("sort=stars&order=desc&per_page=30"));
        assert!(title.contains("GitHub 项目发现"));
        assert_eq!(resolve_source("github", &canonical).unwrap().0, canonical);
        for input in ["search:", "search:a\nb", "https://api.github.com/search/repositories?q=rust&sort=updated&order=desc&per_page=30", "https://api.github.com/search/repositories?q=rust&q=python&sort=stars&order=desc&per_page=30"] {
            assert!(resolve_source("github", input).is_err(), "accepted {input}");
        }
        assert!(resolve_source("github", &format!("search:{}", "a".repeat(201))).is_err());
    }

    #[test]
    fn github_search_entries_keep_current_rank_stable_id_and_safe_description() {
        let bytes = br#"{"items":[{"id":11,"full_name":"Owner/Repo","html_url":"https://github.com.evil.example/Owner/Repo","description":"A <script>bad()</script>project","stargazers_count":321,"forks_count":45,"language":"Rust","updated_at":"2026-01-01T00:00:00Z","owner":{"login":"Owner"}},{"id":12,"full_name":"other/project","description":null}]}"#;
        let entries = parse_github_search(bytes).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].external_id, "github:repository:11");
        assert_eq!(entries[0].url, "https://github.com/owner/repo");
        assert_eq!(entries[0].source_rank, Some(0));
        assert_eq!(entries[1].source_rank, Some(1));
        assert!(entries[0].summary.contains("321 Stars"));
        assert!(entries[0].summary.contains("45 Forks"));
        assert!(!entries[0].content_html.contains("<script"));
        assert!(!entries[0].content_html.contains("bad()"));
    }

    #[test]
    fn hackernews_resolves_each_supported_board() {
        for (input, endpoint) in [("top", "topstories"), ("new", "newstories"), ("best", "beststories"), ("ask", "askstories"), ("show", "showstories"), ("job", "jobstories")] {
            let canonical = format!("{HN_API}{endpoint}.json");
            assert_eq!(resolve_source("hackernews", input).unwrap().0, canonical);
            assert_eq!(resolve_source("hackernews", &canonical).unwrap().0, canonical);
        }
        assert!(resolve_source("hackernews", "https://news.ycombinator.com/newest").unwrap().0.contains("newstories"));
        for input in ["https://news.ycombinator.com.evil.example/news", "https://user@news.ycombinator.com/news", "https://news.ycombinator.com/item?id=1", "https://hacker-news.firebaseio.com/v0/item/1.json", "https://hacker-news.firebaseio.com/v0/topstories.json?x=1", "unsupported"] {
            assert!(resolve_source("hackernews", input).is_err(), "accepted {input}");
        }
    }

    #[test]
    fn hackernews_parses_metadata_and_falls_back_to_safe_discussion_link() {
        let bytes = br#"{"id":12,"type":"story","title":"A &amp; B","url":"javascript:alert(1)","text":"<p>Ask <a href='item?id=11'>here</a><script>bad()</script>","by":"author","score":123,"descendants":45,"time":1767225600}"#;
        let item = parse_hn_item(bytes, 12, 2).unwrap().unwrap();
        assert_eq!(item.external_id, "hackernews:12");
        assert_eq!(item.title, "A & B");
        assert_eq!(item.url, "https://news.ycombinator.com/item?id=12");
        assert!(item.summary.contains("123"));
        assert!(item.summary.contains("45"));
        assert_eq!(item.source_rank, Some(1));
        assert!(!item.content_html.contains("<script"));
        assert!(!item.content_html.contains("bad()"));
        assert!(item.content_html.contains("https://news.ycombinator.com/item?id=11"));
        assert!(parse_hn_item(bytes, 13, 1).is_err());
    }

    #[test]
    fn hackernews_skips_missing_deleted_dead_and_comment_items() {
        for bytes in [b"null".as_slice(), br#"{"id":1,"deleted":true}"#, br#"{"id":1,"dead":true}"#, br#"{"id":1,"type":"comment","text":"x"}"#] {
            assert!(parse_hn_item(bytes, 1, 1).unwrap().is_none());
        }
        assert!(parse_hn_item(b"not json", 1, 1).is_err());
    }

    #[test]
    fn hackernews_html_parses_geefox_selectors() {
        let html = r#"
        <table>
          <tr class="athing submission" id="50883369">
            <td class="title"><span class="rank">1.</span></td>
            <td class="title"><span class="titleline"><a href="https://example.com/post">Example Post</a></span></td>
          </tr>
          <tr>
            <td colspan="2"></td>
            <td class="subtext"><span class="subline">
              <span class="score">47 points</span> by <a href="user?id=cyphar" class="hnuser">cyphar</a>
              <span class="age" title="2026-12-14T00:31:21"><a href="item?id=50883369">1 hour ago</a></span>
              | <a href="item?id=50883369">9&nbsp;comments</a>
            </span></td>
          </tr>
          <tr class="athing submission" id="50883370">
            <td class="title"><span class="rank">2.</span></td>
            <td class="title"><span class="titleline"><a href="item?id=50883370">Ask HN: Test</a></span></td>
          </tr>
          <tr>
            <td colspan="2"></td>
            <td class="subtext"></td>
          </tr>
        </table>"#;
        let items = parse_hn_html(html).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].external_id, "hackernews:50883369");
        assert_eq!(items[0].title, "Example Post");
        assert_eq!(items[0].url, "https://example.com/post");
        assert_eq!(items[0].author, "cyphar");
        assert_eq!(items[0].source_rank, Some(0));
        assert!(items[0].summary.contains("47 points"));
        assert!(items[0].summary.contains("9 comments"));
        assert!(items[0].published_at > 0);
        assert_eq!(items[1].url, "https://news.ycombinator.com/item?id=50883370");
        assert_eq!(items[1].source_rank, Some(1));
    }
}
