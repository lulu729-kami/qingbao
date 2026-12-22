use crate::feeds::{FeedEntry, FetchResult};
use crate::network::{fetch_document, validated_url, DocumentResponse};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) const DEFAULT_OPENALEX_BASE: &str = "https://api.openalex.org/works";

/// Resolve either a full OpenAlex API URL or a free-text research topic into a validated API URL.
pub fn resolve_source(raw: &str, title: Option<&str>) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请输入 OpenAlex API 地址或检索主题（如 LLM agent）".into());
    }

    let is_url = trimmed.starts_with("https://") || trimmed.starts_with("http://");
    let (url_str, fallback_title) = if is_url {
        let parsed = validated_url(trimmed)?;
        let host = parsed.host_str().unwrap_or("");
        if host != "api.openalex.org" {
            return Err("OpenAlex 订阅地址仅支持 api.openalex.org".into());
        }
        let topic = parsed
            .query_pairs()
            .find(|(k, _)| k == "search")
            .map(|(_, v)| v.into_owned())
            .filter(|v| !v.trim().is_empty());
        let label = topic
            .map(|t| format!("OpenAlex · {t}"))
            .unwrap_or_else(|| "OpenAlex 学术流".to_owned());
        (parsed.to_string(), label)
    } else {
        let mut parsed = url::Url::parse(DEFAULT_OPENALEX_BASE)
            .map_err(|_| "构造 OpenAlex 地址失败".to_owned())?;
        parsed
            .query_pairs_mut()
            .append_pair("search", trimmed)
            .append_pair("filter", "type:preprint|dataset")
            .append_pair("sort", "publication_date:desc")
            .append_pair("per-page", "25");
        (parsed.to_string(), format!("OpenAlex · {trimmed}"))
    };

    let final_title = title
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(fallback_title);

    Ok((url_str, final_title))
}

pub async fn fetch_source(
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<FetchResult, String> {
    let parsed = validated_url(url)?;
    match fetch_document(parsed.as_str(), etag, last_modified, allow_private).await? {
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
            let entries = parse_works(&bytes)?;
            let topic_label = url::Url::parse(&url)
                .ok()
                .and_then(|u| {
                    u.query_pairs()
                        .find(|(k, _)| k == "search")
                        .map(|(_, v)| format!("OpenAlex · {v}"))
                })
                .unwrap_or_else(|| "OpenAlex 学术流".to_owned());
            Ok(FetchResult::Updated {
                url,
                title: topic_label,
                site_url: Some("https://openalex.org".to_owned()),
                entries,
                etag,
                last_modified,
            })
        }
    }
}

/// Reconstructs readable abstract text from OpenAlex's `abstract_inverted_index`.
pub fn reconstruct_abstract(index: &Value) -> String {
    let Some(map) = index.as_object() else {
        return String::new();
    };
    let mut positions: BTreeMap<usize, &str> = BTreeMap::new();
    for (word, pos_list) in map {
        if let Some(arr) = pos_list.as_array() {
            for pos in arr {
                if let Some(idx) = pos.as_u64() {
                    positions.insert(idx as usize, word.as_str());
                }
            }
        }
    }
    if positions.is_empty() {
        return String::new();
    }
    positions
        .into_values()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn parse_published_ts(date_str: &str) -> i64 {
    if let Ok(d) = chrono::NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d") {
        if let Some(dt) = d.and_hms_opt(8, 0, 0) {
            return dt.and_utc().timestamp();
        }
    }
    chrono::Utc::now().timestamp()
}

pub fn parse_works(bytes: &[u8]) -> Result<Vec<FeedEntry>, String> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("解析 OpenAlex JSON 失败：{e}"))?;
    let Some(results) = root.get("results").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };

    let mut entries = Vec::with_capacity(results.len());
    for (idx, work) in results.iter().enumerate() {
        let raw_id = work
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let short_id = raw_id.rsplit('/').next().unwrap_or(raw_id);
        let title = work
            .get("title")
            .and_then(Value::as_str)
            .or_else(|| work.get("display_name").and_then(Value::as_str))
            .unwrap_or("")
            .trim();
        if title.is_empty() || short_id.is_empty() {
            continue;
        }

        let oa_url = work
            .pointer("/open_access/oa_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let landing_url = work
            .pointer("/primary_location/landing_page_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let doi = work
            .get("doi")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let url = if !oa_url.is_empty() {
            oa_url
        } else if !landing_url.is_empty() {
            landing_url
        } else if !doi.is_empty() {
            doi
        } else {
            raw_id
        };

        let authors: Vec<&str> = work
            .get("authorships")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .take(8)
                    .filter_map(|a| a.pointer("/author/display_name").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        let author_text = authors.join(", ");

        let venue = work
            .pointer("/primary_location/source/display_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let work_type = work
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("preprint")
            .trim();
        let cited_by = work
            .get("cited_by_count")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let pub_date = work
            .get("publication_date")
            .and_then(Value::as_str)
            .unwrap_or("");
        let published_at = parse_published_ts(pub_date);

        let abstract_text = work
            .get("abstract_inverted_index")
            .map(reconstruct_abstract)
            .unwrap_or_default();

        let mut meta_parts = Vec::new();
        if !work_type.is_empty() {
            meta_parts.push(work_type.to_owned());
        }
        if !venue.is_empty() {
            meta_parts.push(venue.to_owned());
        }
        if cited_by > 0 {
            meta_parts.push(format!("被引 {cited_by}"));
        }
        if !doi.is_empty() {
            meta_parts.push(doi.to_owned());
        }
        let meta_line = meta_parts.join(" · ");

        let summary = if !abstract_text.is_empty() {
            let trimmed: String = abstract_text.chars().take(280).collect();
            if abstract_text.chars().count() > 280 {
                format!("{trimmed}…")
            } else {
                trimmed
            }
        } else if !meta_line.is_empty() {
            meta_line.clone()
        } else {
            author_text.clone()
        };

        let mut html = String::new();
        if !meta_line.is_empty() {
            html.push_str(&format!("<p><strong>{}</strong></p>", escape_html(&meta_line)));
        }
        if !author_text.is_empty() {
            html.push_str(&format!("<p>作者：{}</p>", escape_html(&author_text)));
        }
        if !abstract_text.is_empty() {
            html.push_str(&format!("<p>{}</p>", escape_html(&abstract_text)));
        }
        if !url.is_empty() {
            html.push_str(&format!(
                "<p><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">查看原文 / PDF</a></p>",
                escape_html(url)
            ));
        }

        entries.push(FeedEntry {
            external_id: format!("openalex:{short_id}"),
            title: title.to_owned(),
            url: url.to_owned(),
            author: author_text,
            summary,
            content_html: html,
            cover_url: None,
            kind: "article".to_owned(),
            published_at,
            source_rank: Some((idx + 1) as i64),
            bvid: None,
            media_url: None,
            media_mime: None,
        });
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_abstract_in_order() {
        let idx = serde_json::json!({
            "Agents": [0],
            "can": [1],
            "plan": [2],
            "tasks.": [3]
        });
        assert_eq!(reconstruct_abstract(&idx), "Agents can plan tasks.");
    }

    #[test]
    fn resolves_free_text_topic_to_openalex_api() {
        let (url, title) = resolve_source("LLM agent", None).unwrap();
        assert!(url.starts_with("https://api.openalex.org/works?"));
        assert!(url.contains("filter=type%3Apreprint%7Cdataset"));
        assert_eq!(title, "OpenAlex · LLM agent");
    }
}
