use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use crate::feeds::{sanitize_html, FeedEntry, FetchResult};
use crate::network::{self, DocumentResponse};
use chrono::NaiveDateTime;
use scraper::{Html, Selector};
use serde::Deserialize;
use url::Url;

const DEFAULT_LIMIT: usize = 24;
const MAX_LIMIT: usize = 60;
const ORIGIN: &str = "https://news.cctv.com";

#[derive(Debug, Clone, Deserialize)]
struct CctvArticle {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    brief: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    keywords: String,
    #[serde(default)]
    focus_date: String,
}

#[derive(Debug, Deserialize)]
struct CctvPayload {
    data: CctvData,
}

#[derive(Debug, Deserialize)]
struct CctvData {
    list: Vec<CctvArticle>,
}

pub(crate) fn resolve_source(input: &str, title: Option<&str>) -> Result<(String, String), String> {
    let value = input.trim();
    let (channel, category) = match value {
        "" | "news" | "要闻" | "重要新闻" => ("news", "重要新闻"),
        "china" | "国内" | "时政国内" => ("china", "时政国内"),
        "world" | "国际" | "国际要闻" => ("world", "国际要闻"),
        "society" | "社会" => ("society", "社会新闻"),
        "law" | "法治" => ("law", "法治新闻"),
        "economy_zixun" | "economy" | "财经" | "财经经济" => ("economy_zixun", "财经经济"),
        "tech" | "科技" | "科技前沿" => ("tech", "科技前沿"),
        _ if value.starts_with("cctv:") => {
            let channel = value.trim_start_matches("cctv:").trim();
            if channel.is_empty()
                || channel.len() > 40
                || !channel
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err("央视新闻栏目格式无效，例如 cctv:news".into());
            }
            (channel, "央视新闻")
        }
        _ => {
            return Err("未知央视新闻栏目，请选择要闻、国内、国际、社会、法治、财经或科技".into());
        }
    };
    let callback = format!("cctv_{channel}");
    let url = format!(
        "{ORIGIN}/2019/07/gaiban/cmsdatainterface/page/{channel}_1.jsonp?cb={callback}"
    );
    let title = title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("央视新闻 · {category}"));
    Ok((url, title))
}

pub(crate) async fn fetch_source(
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    fetch_channel(url, etag, last_modified, allow_private, true).await
}

pub(crate) async fn fetch_headlines() -> Result<FetchResult, String> {
    let (url, _) = resolve_source("news", None)?;
    fetch_channel(&url, None, None, false, false).await
}

async fn fetch_channel(
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
    include_article_bodies: bool,
) -> Result<FetchResult, String> {
    let resolved = network::validated_url(url)?;
    let callback = resolved
        .query_pairs()
        .find(|(key, _)| key == "cb")
        .map(|(_, value)| value.into_owned())
        .filter(|value| !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .ok_or_else(|| "央视新闻接口缺少回调参数".to_owned())?;
    match network::fetch_document(
        resolved.as_str(),
        etag,
        last_modified,
        allow_private,
    )
    .await?
    {
        DocumentResponse::NotModified {
            etag,
            last_modified,
        } => Ok(FetchResult::NotModified {
            etag,
            last_modified,
        }),
        DocumentResponse::Body {
            url,
            bytes,
            etag,
            last_modified,
        } => {
            let body = String::from_utf8_lossy(&bytes);
            let payload = parse_jsonp(&body, &callback)?;
            let site_url = Some(ORIGIN.to_owned());
            let title = "央视新闻".to_owned();
            let mut entries = payload
                .data
                .list
                .into_iter()
                .take(DEFAULT_LIMIT.min(MAX_LIMIT))
                .filter_map(|article| normalize_article(article))
                .collect::<Vec<_>>();
            if entries.is_empty() {
                return Err("央视新闻栏目暂时没有可用内容".into());
            }
            if include_article_bodies {
                hydrate_articles(&mut entries).await;
            }
            let entries = dedupe_by_title(entries);
            Ok(FetchResult::Updated {
                url,
                title,
                site_url,
                entries,
                etag,
                last_modified,
            })
        }
    }
}

async fn hydrate_articles(entries: &mut [FeedEntry]) {
    let semaphore = Arc::new(Semaphore::new(6));
    let mut set = JoinSet::new();
    for (idx, entry) in entries.iter().enumerate() {
        let permit = semaphore.clone();
        let url = entry.url.clone();
        set.spawn(async move {
            let _guard = permit.acquire().await.ok();
            let body = fetch_article(&url).await;
            (idx, body)
        });
    }
    while let Some(res) = set.join_next().await {
        if let Ok((idx, Some(html))) = res {
            if let Some(entry) = entries.get_mut(idx) {
                entry.content_html = html;
            }
        }
    }
}

fn dedupe_by_title(entries: Vec<FeedEntry>) -> Vec<FeedEntry> {
    let mut best_by_title: HashMap<String, (usize, FeedEntry)> = HashMap::new();
    for (idx, entry) in entries.into_iter().enumerate() {
        let key = entry.title.trim().to_owned();
        let score = entry.content_html.chars().count() + entry.summary.chars().count();
        match best_by_title.get(&key) {
            Some((_, existing))
                if existing.content_html.chars().count() + existing.summary.chars().count()
                    >= score => {}
            Some((first_idx, _)) => {
                let keep_idx = *first_idx;
                best_by_title.insert(key, (keep_idx, entry));
            }
            None => {
                best_by_title.insert(key, (idx, entry));
            }
        }
    }
    let mut deduped: Vec<(usize, FeedEntry)> = best_by_title.into_values().collect();
    deduped.sort_by_key(|(idx, _)| *idx);
    deduped.into_iter().map(|(_, entry)| entry).collect()
}

fn parse_jsonp(body: &str, callback: &str) -> Result<CctvPayload, String> {
    let trimmed = body.trim();
    let prefix = format!("{callback}(");
    let stripped = trimmed
        .strip_prefix(&prefix)
        .or_else(|| trimmed.strip_prefix("news("))
        .or_else(|| {
            trimmed.find('(').and_then(|start| {
                let head = &trimmed[..start];
                if head.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
                    Some(&trimmed[start + 1..])
                } else {
                    None
                }
            })
        })
        .ok_or_else(|| "央视新闻返回内容不是有效的 JSONP".to_owned())?;
    let json = stripped
        .trim()
        .trim_end_matches(';')
        .trim()
        .strip_suffix(')')
        .unwrap_or(stripped.trim())
        .trim();
    serde_json::from_str(json).map_err(|error| format!("央视新闻数据解析失败：{error}"))
}

fn normalize_article(article: CctvArticle) -> Option<FeedEntry> {
    let title = clean_text(&article.title);
    let url = network::validated_navigation_url(&article.url).ok()?.to_string();
    if title.is_empty() || !url.starts_with("https://") {
        return None;
    }
    let external_id = if article.id.is_empty() {
        url.clone()
    } else {
        article.id
    };
    let summary: String = clean_text(&article.brief).chars().take(320).collect();
    let published_at = NaiveDateTime::parse_from_str(&article.focus_date, "%Y-%m-%d %H:%M:%S")
        .map(|value| value.and_utc().timestamp())
        .unwrap_or(0);
    let keywords = article
        .keywords
        .split_whitespace()
        .take(6)
        .collect::<Vec<_>>()
        .join("、");
    let author = if keywords.is_empty() {
        "央视新闻".to_owned()
    } else {
        format!("央视新闻 · {keywords}")
    };
    let cover_url = network::validated_navigation_url(&article.image)
        .ok()
        .map(|url| url.to_string())
        .filter(|url| url.starts_with("https://"));
    Some(FeedEntry {
        external_id,
        title,
        url,
        author,
        summary,
        content_html: String::new(),
        cover_url,
        kind: "article".to_owned(),
        published_at,
        source_rank: None,
        bvid: None,
        media_url: None,
        media_mime: None,
    })
}

fn article_url(input: &str) -> Option<Url> {
    let url = network::validated_url(input).ok()?;
    let host = url.host_str()?;
    let file = url.path_segments()?.next_back()?;
    (url.scheme() == "https"
        && url.port().is_none()
        && (host == "cctv.com" || host.ends_with(".cctv.com"))
        && file.starts_with("ARTI")
        && file.ends_with(".shtml"))
        .then_some(url)
}

pub(crate) async fn fetch_article(input: &str) -> Option<String> {
    let url = article_url(input)?;
    let DocumentResponse::Body { url, bytes, .. } =
        network::fetch_document(url.as_str(), None, None, false).await.ok()?
    else {
        return None;
    };
    let html = std::str::from_utf8(&bytes).ok()?;
    let resolved = article_url(&url)?;
    if let Some(body) = extract_article(html, &resolved) {
        return Some(body);
    }
    let cookie = extract_challenge_cookies(html)?;
    let DocumentResponse::Body { url: url2, bytes: bytes2, .. } =
        network::fetch_document_with_cookie(resolved.as_str(), &cookie, false).await.ok()?
    else {
        return None;
    };
    extract_article(std::str::from_utf8(&bytes2).ok()?, &article_url(&url2)?)
}

fn extract_challenge_cookies(html: &str) -> Option<String> {
    let mut parts = Vec::new();
    for key in ["HOY_TR=", "HBB_HC="] {
        if let Some(idx) = html.find(key) {
            let rest = &html[idx + key.len()..];
            let end = rest.find([';', '"', '\'']).unwrap_or(rest.len());
            let val = rest[..end].trim();
            if !val.is_empty() {
                parts.push(format!("{key}{val}"));
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn extract_article(page: &str, base: &Url) -> Option<String> {
    let page = Html::parse_document(page);
    let containers =
        Selector::parse("#content_area, .content_area, #text_area, .text_area")
            .expect("static CCTV selector");
    let scripts = Selector::parse("script:not([src])").expect("static script selector");
    // Older templates render the body directly. The current one leaves the
    // container empty and puts the HTML in an inline contentdate string.
    page.select(&containers)
        .find_map(|element| clean_article(&element.inner_html(), base))
        .or_else(|| {
            page.select(&scripts)
                .flat_map(|script| script.text())
                .flat_map(str::lines)
                .find_map(|line| clean_article(&embedded_article(line)?, base))
        })
}

fn embedded_article(line: &str) -> Option<String> {
    let line = line.trim_start().strip_prefix("var ")?.trim_start();
    let (name, value) = line.split_once('=')?;
    if name.trim_end() != "contentdate" {
        return None;
    }
    let value = value.trim().trim_end_matches(';').trim_end();
    let quote = value.chars().next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    let literal = value.strip_prefix(quote)?.strip_suffix(quote)?;
    let mut body = String::with_capacity(literal.len());
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            body.push(c);
            continue;
        }
        match chars.next()? {
            escaped @ ('\\' | '\'' | '"' | '/') => body.push(escaped),
            'n' => body.push('\n'),
            'r' => body.push('\r'),
            't' => body.push('\t'),
            escaped => {
                body.push('\\');
                body.push(escaped);
            }
        }
    }
    Some(body)
}

fn clean_article(html: &str, base: &Url) -> Option<String> {
    const VIDEO_START: &str = "[!--begin:htmlVideoCode--]";
    const VIDEO_END: &str = "[!--end:htmlVideoCode--]";
    let mut body = String::from("<div>");
    let mut rest = html;
    while let Some((before, video)) = rest.split_once(VIDEO_START) {
        body.push_str(before);
        let Some((_, after)) = video.split_once(VIDEO_END) else {
            rest = video;
            break;
        };
        rest = after;
    }
    body.push_str(rest);
    body.push_str("</div>");
    let clean = sanitize_html(&body, base);
    let document = Html::parse_fragment(&clean);
    let root = document.root_element();
    let images = Selector::parse("img[src]").expect("static image selector");
    (root.text().any(|text| !text.trim().is_empty()) || root.select(&images).next().is_some())
        .then_some(clean)
}

fn clean_text(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cctv_channels_resolve_to_public_jsonp_endpoints() {
        let (url, title) = resolve_source("news", None).unwrap();
        assert_eq!(url, "https://news.cctv.com/2019/07/gaiban/cmsdatainterface/page/news_1.jsonp?cb=cctv_news");
        assert_eq!(title, "央视新闻 · 重要新闻");
        let (url, title) = resolve_source("cctv:economy_zixun", Some(" 我的财经 ".into())).unwrap();
        assert!(url.contains("/economy_zixun_1.jsonp?cb=cctv_economy_zixun"));
        assert_eq!(title, "我的财经");
    }

    #[test]
    fn extracts_current_cctv_template_with_empty_body_container() {
        let url = article_url("https://news.cctv.com/2026/12/03/ARTI123.shtml").unwrap();
        let page = r#"
            <script>
                var contentdate = '<p>[!--begin:htmlVideoCode--]abc,0,1[!--end:htmlVideoCode--]</p><p>央视报道</p><p>正文第二段 It\'s here<img src="/image.jpg" onerror="bad()"></p>';
            </script>
            <div id="content_area"> </div>
            <p>网页推荐内容</p>
        "#;
        let body = extract_article(page, &url).unwrap();
        assert!(body.contains("央视报道"));
        assert!(body.contains("正文第二段 It's here"));
        assert!(body.contains("https://news.cctv.com/image.jpg"));
        for unwanted in ["abc,0,1", "htmlVideoCode", "onerror", "网页推荐内容"] {
            assert!(!body.contains(unwanted));
        }
    }

    #[test]
    fn extracts_static_cctv_body_and_requires_article_content() {
        let url = article_url("https://news.cctv.com/2026/12/03/ARTI123.shtml").unwrap();
        assert!(extract_article(r#"<div id="content_area"><p>旧版模板正文</p></div>"#, &url)
            .unwrap()
            .contains("旧版模板正文"));
        assert!(extract_article(r#"<div id="content_area"></div><p>推荐内容</p>"#, &url).is_none());
        assert!(article_url("https://fake-cctv.com/ARTI123.shtml").is_none());
    }

    #[test]
    fn cctv_jsonp_parser_accepts_named_callback() {
        let body = r#"cctv_news({"data":{"list":[{"id":"1","title":"测试标题","brief":"摘要","url":"https://news.cctv.com/2026/11/24/ARTI1.shtml","focus_date":"2026-11-24 15:15:52"}]}});"#;
        let payload = parse_jsonp(body, "cctv_news").unwrap();
        assert_eq!(payload.data.list.len(), 1);
        let entry = normalize_article(payload.data.list.into_iter().next().unwrap()).unwrap();
        assert_eq!(entry.title, "测试标题");
        assert_eq!(entry.external_id, "1");
        assert!(entry.published_at > 0);
    }
}
