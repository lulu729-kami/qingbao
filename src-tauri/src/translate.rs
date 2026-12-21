use serde_json::json;

/// Free Google Translate endpoint used by Google's own web widgets. It accepts
/// HTML fragments and returns translated HTML, so inline markup (<b>, <a>)
/// survives translation. Unofficial yet stable for years; the only credential
/// is the public widget key. Requests go through `network::remote_api_client`,
/// so they follow the Windows system proxy — the usual route to Google.
const ENDPOINT: &str = "https://translate-pa.googleapis.com/v1/translateHtml";
const API_KEY: &str = "AIzaSyATBXajvzQLTDHEQbcpq0Ihe0vWDHmO520";
const CLIENT_LABEL: &str = "wt_lib";
const SEPARATOR: &str = r#"<br data-tf-sep="1">"#;

/// Translate a batch of HTML fragments as one request. Fragments are stitched
/// together with a double marker line break; Google preserves the tags, so the
/// response can be split back into per-fragment translations. When the split
/// no longer lines up (a marker got dropped or merged), the whole translated
/// blob is returned as a single item and the caller falls back to translating
/// one fragment per request.
pub(crate) async fn translate_html_batch(
    texts: &[String],
    source: &str,
    target: &str,
) -> Result<Vec<String>, String> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let joined = texts.join(&format!("{SEPARATOR}{SEPARATOR}"));
    let body = json!([[[joined], source, target], CLIENT_LABEL]);

    let client = crate::network::remote_api_client()?;
    let response = client
        .post(ENDPOINT)
        // Protobuf-encoded JSON endpoint: a plain .json() call would send the
        // wrong Content-Type and get rejected.
        .header("Content-Type", "application/json+protobuf")
        .header("X-Goog-API-Key", API_KEY)
        .body(body.to_string())
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "翻译请求超时，请稍后重试".to_owned()
            } else if error.is_connect() {
                "无法连接翻译服务，请检查网络（可能需要系统代理）".to_owned()
            } else {
                "发送翻译请求失败，请稍后重试".to_owned()
            }
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("翻译服务返回 HTTP {}", status.as_u16()));
    }
    let raw = response
        .text()
        .await
        .map_err(|_| "读取翻译结果失败".to_owned())?;
    let payload: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|_| "翻译服务返回内容无法解析".to_owned())?;
    let translated = payload
        .pointer("/0/0")
        .and_then(|value| value.as_str())
        .ok_or("翻译服务返回格式异常")?;

    let segments = split_on_separators(translated);
    if segments.len() == texts.len() {
        Ok(segments)
    } else {
        // Marker lost or merged: hand back one blob and let the caller retry
        // fragment by fragment.
        Ok(vec![translated.to_owned()])
    }
}

/// Split a translated HTML string on every `<br data-tf-sep="1">` marker.
/// All boundaries fall on ASCII tag characters, so slicing is UTF-8 safe.
fn split_on_separators(html: &str) -> Vec<String> {
    let mut marks = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = html[cursor..].find("<br") {
        let tag_start = cursor + offset;
        let Some(close_rel) = html[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + close_rel + 1;
        if html[tag_start..tag_end].contains("data-tf-sep") {
            marks.push((tag_start, tag_end));
        }
        cursor = tag_end;
    }
    if marks.is_empty() {
        return vec![html.to_owned()];
    }
    let mut segments = Vec::with_capacity(marks.len() + 1);
    let mut start = 0;
    for (tag_start, tag_end) in marks {
        segments.push(&html[start..tag_start]);
        start = tag_end;
    }
    segments.push(&html[start..]);
    // A joined pair always leaves an empty gap between its two tags; drop
    // empty segments so the result lines up with the submitted fragments.
    segments
        .into_iter()
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_stitched_fragments_back_into_the_original_count() {
        let stitched = "Hello<br data-tf-sep=\"1\"><br data-tf-sep=\"1\"><b>World</b>";
        assert_eq!(
            split_on_separators(stitched),
            vec!["Hello".to_owned(), "<b>World</b>".to_owned()]
        );
    }

    #[test]
    fn keeps_a_single_fragment_without_markers_intact() {
        assert_eq!(split_on_separators("你好，世界"), vec!["你好，世界".to_owned()]);
    }

    #[test]
    fn returns_the_whole_blob_when_markers_are_gone() {
        assert_eq!(
            split_on_separators("你好<br><br>世界"),
            vec!["你好<br><br>世界".to_owned()]
        );
    }
}
