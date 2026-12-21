use crate::network::{fetch_document, validated_url, DocumentResponse, MAX_RESPONSE_BYTES};
use feed_rs::model::{Entry, Link};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::HashSet;
use url::Url;

pub(crate) const JUYA_FEED_URL: &str = "https://daily.juya.uk/rss.xml";

/// The Bilibili Toy is a presentation page for the author's own publication.
/// Resolve only its known pages; ordinary Bilibili links keep their old path.
pub(crate) fn resolve_source_url(input: &str) -> Result<Url, String> {
    let url = validated_url(input)?;
    if url.port().is_some() {
        return Ok(url);
    }
    if let Some(resolved) = crate::newshub::resolve_url(&url)? {
        return Ok(resolved);
    }
    let path = url.path().trim_end_matches('/');
    let juya = match url.host_str() {
        Some("www.bilibili.com" | "bilibili.com" | "www.bilibilitoy.com" | "bilibilitoy.com") => {
            matches!(path, "/toy/juya-ai-daily" | "/toy/juya-ai-daily/index.html")
        }
        Some("daily.juya.uk") => {
            matches!(path, "" | "/index.html" | "/rss.xml") ||
                path.strip_prefix("/issues/").is_some_and(|date| {
                    date.len() == 10 && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
                })
        }
        _ => false,
    };
    if juya {
        validated_url(JUYA_FEED_URL)
    } else {
        Ok(url)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedEntry {
    pub external_id: String,
    pub title: String,
    pub url: String,
    pub author: String,
    pub summary: String,
    pub content_html: String,
    pub cover_url: Option<String>,
    pub kind: String,
    pub published_at: i64,
    #[serde(default)]
    pub source_rank: Option<i64>,
    pub bvid: Option<String>,
    pub media_url: Option<String>,
    pub media_mime: Option<String>,
}

pub enum FetchResult {
    NotModified {
        etag: Option<String>,
        last_modified: Option<String>,
    },
    Updated {
        url: String,
        title: String,
        site_url: Option<String>,
        entries: Vec<FeedEntry>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

pub async fn fetch_feed(
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    let resolved = resolve_source_url(url)?;
    match fetch_document(resolved.as_str(), etag, last_modified, allow_private).await? {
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
            if let Ok((title, site_url, entries)) =
                parse_off_thread(bytes.clone(), url.clone()).await
            {
                return Ok(FetchResult::Updated {
                    url,
                    title,
                    site_url,
                    entries,
                    etag,
                    last_modified,
                });
            }
            let candidates = discover_feeds(&bytes, &url);
            for candidate in candidates {
                // Discovered addresses are fetched without the HTML page's
                // cache validators. Discovery stops after this single level.
                let response = fetch_document(&candidate, None, None, allow_private).await;
                if let Ok(DocumentResponse::Body {
                    url,
                    bytes,
                    etag,
                    last_modified,
                }) = response
                {
                    if let Ok((title, site_url, entries)) =
                        parse_off_thread(bytes, url.clone()).await
                    {
                        return Ok(FetchResult::Updated {
                            url,
                            title,
                            site_url,
                            entries,
                            etag,
                            last_modified,
                        });
                    }
                }
            }
            Err("未找到可读取的 RSS、Atom 或 JSON Feed，请粘贴订阅地址".to_owned())
        }
    }
}

async fn parse_off_thread(
    bytes: Vec<u8>,
    url: String,
) -> Result<(String, Option<String>, Vec<FeedEntry>), String> {
    tokio::task::spawn_blocking(move || parse_feed(&bytes, &url))
        .await
        .map_err(|_| "解析订阅任务失败".to_owned())?
}

pub fn parse_feed(
    bytes: &[u8],
    base_url: &str,
) -> Result<(String, Option<String>, Vec<FeedEntry>), String> {
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err("订阅内容超过 4 MiB".to_owned());
    }
    let base = validated_url(base_url)?;
    let feed = feed_rs::parser::Builder::new()
        .base_uri(Some(base.as_str()))
        .sanitize_content(false)
        .id_generator(|links, title, content| {
            let link = links
                .iter()
                .find(|link| link.rel.as_deref() != Some("self"));
            if let Some(link) = link {
                return link.href.clone();
            }
            let mut hash = Sha256::new();
            hash.update(
                title
                    .as_ref()
                    .map(|title| title.content.as_str())
                    .unwrap_or_default(),
            );
            hash.update([0]);
            hash.update(content.unwrap_or_default());
            format!("sha256:{:x}", hash.finalize())
        })
        .build()
        .parse(bytes)
        .map_err(|_| "来源内容不是有效的 RSS、Atom 或 JSON Feed".to_owned())?;
    let title = feed
        .title
        .as_ref()
        .map(|title| plain_text(&title.content))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| base.host_str().unwrap_or("未命名订阅").to_owned());
    let site_url = article_link(&feed.links, &base);
    let feed_author = feed
        .authors
        .iter()
        .filter_map(|author| author.name.as_deref())
        .collect::<Vec<_>>()
        .join("、");
    let feed_published = feed
        .published
        .or(feed.updated)
        .map(|value| value.timestamp())
        .unwrap_or(0);
    let is_github_trending = {
        let lower = base.as_str().to_ascii_lowercase();
        lower.contains("githubtrendingrss") || lower.contains("/github/trending")
    };
    let mut entries = Vec::with_capacity(feed.entries.len());
    let mut ids = HashSet::new();
    for entry in feed.entries {
        let mut normalized = normalize_entry(entry, &base, &feed_author);
        if is_github_trending {
            normalized.source_rank = Some(entries.len() as i64);
            if normalized.published_at == 0 && feed_published > 0 {
                normalized.published_at = feed_published;
            }
        }
        if ids.insert(normalized.external_id.clone()) {
            entries.push(normalized);
        }
    }
    Ok((title, site_url, entries))
}

fn normalize_entry(entry: Entry, base: &Url, feed_author: &str) -> FeedEntry {
    let title = entry
        .title
        .as_ref()
        .map(|value| plain_text(&value.content))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| "无标题".to_owned());
    let url = article_link(&entry.links, base)
        .or_else(|| {
            Url::parse(&entry.id)
                .ok()
                .and_then(|url| safe_url(url.as_str(), base))
        })
        .unwrap_or_default();
    let author = if entry.authors.is_empty() {
        feed_author.to_owned()
    } else {
        entry
            .authors
            .iter()
            .filter_map(|author| author.name.as_deref())
            .map(plain_text)
            .collect::<Vec<_>>()
            .join("、")
    };
    let raw_body =
        entry
            .content
            .as_ref()
            .and_then(|content| content.body.as_ref())
            .map(|body| {
                if entry.content.as_ref().is_some_and(|content| {
                    content.content_type.to_string().starts_with("text/plain")
                }) {
                    format!("<p>{}</p>", escape_html(body).replace('\n', "<br>"))
                } else {
                    body.clone()
                }
            })
            .or_else(|| {
                entry
                    .summary
                    .as_ref()
                    .map(|summary| summary.content.clone())
            })
            .unwrap_or_default();
    let content_base = safe_url(&url, base)
        .and_then(|value| Url::parse(&value).ok())
        .unwrap_or_else(|| base.clone());
    let content_html = sanitize_html(&raw_body, &content_base);
    let summary_source = entry
        .summary
        .as_ref()
        .map(|summary| summary.content.as_str())
        .unwrap_or(&content_html);
    let summary = strip_summary_noise(&plain_text(summary_source))
        .chars()
        .take(320)
        .collect();
    let bvid = extract_bvid(&url);
    let media = find_media(&entry, base);
    let kind = if bvid.is_some()
        || media
            .as_ref()
            .is_some_and(|(_, mime)| mime.starts_with("video/"))
    {
        "video"
    } else if media.is_some() {
        "audio"
    } else {
        "article"
    }
    .to_owned();
    let cover_url = entry
        .media
        .iter()
        .flat_map(|media| &media.thumbnails)
        .find_map(|thumbnail| safe_url(&thumbnail.image.uri, base))
        .or_else(|| first_image(&content_html, &content_base));
    let published_at = entry
        .published
        .or(entry.updated)
        .map(|time| time.timestamp())
        .unwrap_or(0);
    let external_id = if let Some(bvid) = &bvid {
        format!("bilibili:{bvid}")
    } else if !entry.id.trim().is_empty() {
        entry.id
    } else {
        format!(
            "sha256:{:x}",
            Sha256::digest(format!("{url}\0{title}\0{content_html}").as_bytes())
        )
    };
    let (media_url, media_mime) = match media {
        Some((url, mime)) => (Some(url), Some(mime)),
        None => (None, None),
    };
    FeedEntry {
        external_id,
        title,
        url,
        author,
        summary,
        content_html,
        cover_url,
        kind,
        published_at,
        source_rank: None,
        bvid,
        media_url,
        media_mime,
    }
}

fn article_link(links: &[Link], base: &Url) -> Option<String> {
    links
        .iter()
        .filter(|link| matches!(link.rel.as_deref(), None | Some("alternate")))
        .filter(|link| {
            link.media_type.as_deref().is_none_or(|mime| {
                mime.starts_with("text/html") || mime.starts_with("application/xhtml")
            })
        })
        .find_map(|link| safe_url(&link.href, base))
}

fn find_media(entry: &Entry, base: &Url) -> Option<(String, String)> {
    for link in &entry.links {
        if link.rel.as_deref() == Some("enclosure") {
            if let Some(media) = media_candidate(&link.href, link.media_type.as_deref(), base) {
                return Some(media);
            }
        }
    }
    if let Some(content) = &entry.content {
        if let Some(link) = &content.src {
            if let Some(media) =
                media_candidate(&link.href, Some(&content.content_type.to_string()), base)
            {
                return Some(media);
            }
        }
    }
    entry
        .media
        .iter()
        .flat_map(|media| &media.content)
        .find_map(|content| {
            let url = content.url.as_ref()?;
            let mime = content.content_type.as_ref().map(ToString::to_string);
            media_candidate(url.as_str(), mime.as_deref(), base)
        })
}

fn media_candidate(input: &str, mime: Option<&str>, base: &Url) -> Option<(String, String)> {
    let url = safe_url(input, base)?;
    let mime = mime.map(|mime| {
        mime.split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    });
    if let Some(mime) = mime.filter(|mime| mime.starts_with("audio/") || mime.starts_with("video/"))
    {
        return Some((url, mime));
    }
    let parsed = Url::parse(&url).ok()?;
    let extension = parsed.path().rsplit('.').next()?.to_ascii_lowercase();
    let mime = match extension.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        _ => return None,
    };
    Some((url, mime.to_owned()))
}

fn safe_url(input: &str, base: &Url) -> Option<String> {
    if input.trim().is_empty() {
        return None;
    }
    let url = base.join(input.trim()).ok()?;
    crate::network::validated_navigation_url(url.as_str()).ok().map(String::from)
}

pub(crate) fn extract_bvid(input: &str) -> Option<String> {
    let url = Url::parse(input).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?;
    if host != "bilibili.com" && !host.ends_with(".bilibili.com") {
        return None;
    }
    let value = url
        .path_segments()?
        .find(|segment| valid_bvid(segment))
        .map(str::to_owned)
        .or_else(|| {
            url.query_pairs()
                .find(|(name, value)| name == "bvid" && valid_bvid(value))
                .map(|(_, value)| value.into_owned())
        });
    value
}

pub(crate) fn valid_bvid(value: &str) -> bool {
    value.starts_with("BV")
        && value.len() == 12
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(crate) fn sanitize_html(input: &str, base: &Url) -> String {
    let attribute_base = base.clone();
    ammonia::Builder::default()
        .rm_tags(&[
            "iframe", "script", "style", "form", "input", "button", "video", "audio", "source",
            "object", "embed",
        ])
        .add_clean_content_tags(&["iframe", "script", "style", "object"])
        .add_generic_attributes(["id"])
        .id_prefix(Some("mudu-content-"))
        .url_schemes(["http", "https"].into_iter().collect())
        .url_relative(ammonia::UrlRelative::RewriteWithBase(base.clone()))
        .attribute_filter(move |_tag, attribute, value| {
            if matches!(attribute, "src" | "href") {
                safe_url(value, &attribute_base).map(Cow::Owned)
            } else {
                Some(Cow::Borrowed(value))
            }
        })
        .clean(input)
        .to_string()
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

/// Remove GitHub README language-switcher bars and trailing Sponsor blocks
/// before truncating the feed summary to 320 characters.
fn strip_summary_noise(input: &str) -> String {
    const LANG_TOKENS: &[&str] = &[
        "English",
        "简体中文",
        "繁體中文",
        "正體中文",
        "中文",
        "日本語",
        "한국어",
        "Español",
        "Français",
        "Deutsch",
        "Русский",
        "Português",
        "Italiano",
        "Tiếng Việt",
        "Bahasa Indonesia",
        "Українська",
        "العربية",
        "Türkçe",
    ];
    let mut text = input.to_owned();
    for sep in ['|', '·', '/', '｜', '•'] {
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        let bytes = text.as_bytes();
        while cursor < text.len() {
            let Some(token) = LANG_TOKENS.iter().find(|t| text[cursor..].starts_with(**t)) else {
                let ch = text[cursor..].chars().next().unwrap();
                out.push(ch);
                cursor += ch.len_utf8();
                continue;
            };
            let mut end = cursor + token.len();
            let mut count = 1;
            loop {
                let rest = text[end..].trim_start();
                let Some(after_sep) = rest.strip_prefix(sep) else {
                    break;
                };
                let after_sep = after_sep.trim_start();
                if let Some(next_tok) = LANG_TOKENS
                    .iter()
                    .chain(["简", "繁", "En"].iter())
                    .find(|t| after_sep.starts_with(**t))
                {
                    end = text.len() - after_sep.len() + next_tok.len();
                    count += 1;
                } else {
                    break;
                }
            }
            let _ = bytes;
            if count >= 2 {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
                cursor = end;
            } else {
                let ch = text[cursor..].chars().next().unwrap();
                out.push(ch);
                cursor += ch.len_utf8();
            }
        }
        text = out;
    }

    let mut lower = text.to_ascii_lowercase();
    for marker in ["sponsored by", "sponsors", "sponsor"] {
        let mut search = 0;
        while let Some(pos) = lower[search..].find(marker) {
            let idx = search + pos;
            if idx > text.len() || !text.is_char_boundary(idx) {
                break;
            }
            let before_ok = idx == 0
                || text[..idx]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_whitespace() || matches!(c, '。' | '.' | '!' | '?' | ')'));
            let after_idx = idx + marker.len();
            if after_idx > text.len() || !text.is_char_boundary(after_idx) {
                break;
            }
            let after_ok = after_idx >= text.len()
                || text[after_idx..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_whitespace() || matches!(c, ':' | '：'));
            if before_ok && after_ok && idx > 0 {
                text.truncate(idx);
                lower.truncate(idx);
                break;
            }
            search = after_idx;
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn first_image(html: &str, base: &Url) -> Option<String> {
    let selector = Selector::parse("img[src]").expect("static image selector");
    Html::parse_fragment(html)
        .select(&selector)
        .find_map(|image| {
            let width = image
                .value()
                .attr("width")
                .and_then(|value| value.parse::<u32>().ok());
            let height = image
                .value()
                .attr("height")
                .and_then(|value| value.parse::<u32>().ok());
            if width.is_some_and(|value| value <= 1) || height.is_some_and(|value| value <= 1) {
                return None;
            }
            safe_url(image.value().attr("src")?, base)
        })
}

fn discover_feeds(bytes: &[u8], base_url: &str) -> Vec<String> {
    let Ok(base) = Url::parse(base_url) else {
        return Vec::new();
    };
    let html = Html::parse_document(&String::from_utf8_lossy(bytes));
    let selector = Selector::parse("link[rel][href][type]").expect("static discovery selector");
    let mut candidates = Vec::new();
    for link in html.select(&selector) {
        let element = link.value();
        let alternate = element.attr("rel").is_some_and(|rel| {
            rel.split_ascii_whitespace()
                .any(|part| part.eq_ignore_ascii_case("alternate"))
        });
        let mime = element
            .attr("type")
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if alternate
            && matches!(
                mime.as_str(),
                "application/rss+xml"
                    | "application/atom+xml"
                    | "application/feed+json"
                    | "application/json"
            )
        {
            if let Some(url) = element
                .attr("href")
                .and_then(|value| safe_url(value, &base))
            {
                if !candidates.contains(&url) {
                    candidates.push(url);
                }
            }
        }
        if candidates.len() == 3 {
            break;
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn juya_display_pages_resolve_to_the_authors_feed_only() {
        for input in [
            "https://www.bilibili.com/toy/juya-ai-daily/index.html",
            "https://www.bilibili.com/toy/juya-ai-daily/index.html?from=share#today",
            "https://www.bilibilitoy.com/toy/juya-ai-daily/index.html",
            "https://daily.juya.uk/",
            "https://daily.juya.uk/issues/2026-11-21/",
            JUYA_FEED_URL,
        ] {
            assert_eq!(resolve_source_url(input).unwrap().as_str(), JUYA_FEED_URL);
        }
        for input in [
            "https://www.bilibili.com/video/BV1ZcybzgEV2",
            "https://www.bilibili.com/toy/another-toy/index.html",
            "https://www.bilibili.com.evil.example/toy/juya-ai-daily/index.html",
            "https://daily.juya.uk.evil.example/",
            "https://daily.juya.uk/issues/2026-99-99/",
            "https://www.bilibili.com:8443/toy/juya-ai-daily/index.html",
        ] {
            assert_eq!(resolve_source_url(input).unwrap().as_str(), input);
        }
        assert!(resolve_source_url("https://name:secret@daily.juya.uk/").is_err());
    }

    #[test]
    fn article_anchors_keep_safe_fragments_and_use_scoped_ids() {
        let base = Url::parse("https://example.com/articles/today/?edition=1").unwrap();
        let body = r##"<nav><a href="#models">Models</a><a href="../other/#section-2">Other article</a>
          <a href="https://other.example/post#details">External</a><a href="javascript:bad()#models">Bad</a></nav>
          <h2 id="models">Models</h2><p id="search" onclick="bad()">Text</p><script id="app">bad()</script>"##;
        let clean = sanitize_html(body, &base);
        assert!(clean.contains("id=\"mudu-content-models\""));
        assert!(clean.contains("id=\"mudu-content-search\""));
        assert!(!clean.contains("id=\"search\""));
        assert!(clean.contains("href=\"https://example.com/articles/today/?edition=1#models\""));
        assert!(clean.contains("href=\"https://example.com/articles/other/#section-2\""));
        assert!(clean.contains("href=\"https://other.example/post#details\""));
        assert!(!clean.contains("javascript:"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("<script"));
        assert_eq!(sanitize_html(&clean, &base), clean, "sanitization must not prefix IDs repeatedly");
    }

    #[test]
    fn juya_fulltext_is_an_article_even_with_bilibili_video_links() {
        let feed = r#"<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/">
          <channel><title>橘鸦AI早报</title><link>https://daily.juya.uk/</link><description>每日AI新闻</description>
          <item><title>2026-11-21 AI早报</title><link>https://daily.juya.uk/issues/2026-11-21/</link>
          <guid isPermaLink="true">https://daily.juya.uk/issues/2026-11-21/</guid><pubDate>Sat, 21 Nov 2026 00:53:02 GMT</pubDate>
          <content:encoded><![CDATA[<h2>今日新闻</h2><p>完整正文与出处</p><img src="https://assets.juya.uk/news.png">
          <p><a href="https://www.bilibili.com/video/BV1ZcybzgEV2">视频版</a></p><script>alert(1)</script>]]></content:encoded>
          </item></channel></rss>"#;
        let (_, site, entries) = parse_feed(feed.as_bytes(), JUYA_FEED_URL).unwrap();
        assert_eq!(site.as_deref(), Some("https://daily.juya.uk/"));
        let entry = &entries[0];
        assert_eq!(entry.kind, "article");
        assert!(entry.bvid.is_none());
        assert!(entry.published_at > 0);
        assert_eq!(entry.external_id, "https://daily.juya.uk/issues/2026-11-21/");
        assert!(entry.content_html.contains("完整正文与出处"));
        assert!(entry.content_html.contains("<img"));
        assert!(entry.content_html.contains("BV1ZcybzgEV2"));
        assert!(!entry.content_html.contains("<script"));
        assert_eq!(parse_feed(feed.as_bytes(), JUYA_FEED_URL).unwrap().2[0].external_id, entry.external_id);
    }

    #[test]
    fn rss_preserves_guid_and_removes_active_content() {
        let bytes = br#"<rss version="2.0"><channel><title>Example</title><link>https://example.com</link><description>feed</description><item><guid>stable-123</guid><title>Entry</title><link>https://example.com/post</link><description><![CDATA[<p onclick="bad()">Hello<script>bad()</script><iframe src="https://evil.example"></iframe><img src="/cover.jpg"><a href="javascript:bad()">link</a></p>]]></description></item></channel></rss>"#;
        let (_, _, entries) = parse_feed(bytes, "https://example.com/feed.xml").unwrap();
        let entry = &entries[0];
        assert_eq!(entry.external_id, "stable-123");
        assert!(!entry.content_html.contains("script"));
        assert!(!entry.content_html.contains("iframe"));
        assert!(!entry.content_html.contains("onclick"));
        assert!(!entry.content_html.contains("javascript:"));
        assert_eq!(
            entry.cover_url.as_deref(),
            Some("https://example.com/cover.jpg")
        );
    }

    #[test]
    fn atom_resolves_relative_urls_and_audio_enclosures() {
        let bytes = br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed</id><title>Audio</title><updated>2026-11-21T00:00:00Z</updated><link href="/" rel="alternate"/><entry><id>episode-1</id><title>Episode</title><updated>2026-11-20T00:00:00Z</updated><link href="/episode"/><link rel="enclosure" href="/episode.mp3" type="audio/mpeg"/><content type="text">A &lt; B</content></entry></feed>"#;
        let (_, site, entries) = parse_feed(bytes, "https://example.com/feed/atom.xml").unwrap();
        assert_eq!(site.as_deref(), Some("https://example.com/"));
        assert_eq!(
            entries[0].media_url.as_deref(),
            Some("https://example.com/episode.mp3")
        );
        assert_eq!(entries[0].kind, "audio");
        assert!(entries[0].content_html.contains("&lt;"));
    }

    #[test]
    fn json_feed_recognizes_bilibili_video_and_rejects_spoofed_hosts() {
        let bytes = br#"{"version":"https://jsonfeed.org/version/1.1","title":"Videos","items":[{"id":"item-1","url":"https://www.bilibili.com/video/BV1B7411m7LV","title":"Video","content_html":"<p>Video</p>"}]}"#;
        let (_, _, entries) = parse_feed(bytes, "https://example.com/feed.json").unwrap();
        assert_eq!(entries[0].bvid.as_deref(), Some("BV1B7411m7LV"));
        assert_eq!(entries[0].kind, "video");
        assert!(extract_bvid("https://bilibili.com.evil.example/video/BV1B7411m7LV").is_none());
    }

    #[test]
    fn discovery_is_bounded_and_filters_non_feed_links() {
        let html = br#"<html><head><link rel="alternate" type="text/html" href="/page"><link rel="alternate" type="application/rss+xml" href="/rss"><link rel="alternate" type="application/rss+xml" href="/rss"><link rel="ALTERNATE" type="application/atom+xml" href="/atom"><link rel="alternate" type="application/feed+json" href="/json"><link rel="alternate" type="application/rss+xml" href="/fourth"></head></html>"#;
        assert_eq!(
            discover_feeds(html, "https://example.com/"),
            vec![
                "https://example.com/rss",
                "https://example.com/atom",
                "https://example.com/json"
            ]
        );
    }

    #[test]
    fn missing_ids_and_dates_are_stable_across_refreshes() {
        let bytes = br#"<rss version="2.0"><channel><title>Example</title><description>feed</description><item><title>No ID</title><description>Hello</description></item></channel></rss>"#;
        let (_, _, first) = parse_feed(bytes, "https://example.com/rss").unwrap();
        let (_, _, second) = parse_feed(bytes, "https://example.com/rss").unwrap();
        assert_eq!(first[0].external_id, second[0].external_id);
        assert_eq!(first[0].published_at, 0);
    }
}
