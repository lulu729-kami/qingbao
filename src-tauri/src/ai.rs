use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use url::Url;

use crate::network;

const MAX_MESSAGES: usize = 60;
const MAX_MESSAGE_BYTES: usize = 128 * 1024;
const DEFAULT_MAX_TOKENS: u32 = 4096;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    pub model: String,
    #[serde(default = "default_api_type")]
    pub api_type: String,
}

fn default_api_type() -> String {
    "openai".to_owned()
}

#[derive(Deserialize, Serialize)]
pub struct AiMessage {
    pub role: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModel {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
}

/// Streamed back through a Tauri channel so the panel can render tokens as
/// they arrive instead of waiting for the whole completion.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum AiEvent {
    Reasoning { text: String },
    Delta { text: String },
    #[serde(rename_all = "camelCase")]
    ToolCalls { tool_calls: Value },
    Done,
    Error { message: String },
}

fn api_kind(config: &AiConfig) -> &str {
    match config.api_type.as_str() {
        "openai" => "openai",
        "responses" => "responses",
        "anthropic" => "anthropic",
        "gemini" => "gemini",
        "systemone" => "systemone",
        _ => "openai",
    }
}

/// Streams a chat completion. The request runs in Rust so the app is not
/// subject to webview CORS and so self-hosted routers on loopback keep
/// working with a system proxy switched on.
#[tauri::command]
pub async fn ai_chat_stream(
    config: AiConfig,
    messages: Vec<AiMessage>,
    on_event: Channel<AiEvent>,
    tools: Option<Vec<Value>>,
) -> Result<(), String> {
    let kind = api_kind(&config);
    let endpoint = endpoint_for(kind, &config.base_url, &config.model)?;
    let model = config.model.trim();
    if model.is_empty() {
        return Err("请先在 AI 设置里填写模型名称".into());
    }
    validate_messages(&messages)?;

    let client = network::ai_api_client(network::is_direct_target(&endpoint))?;
    let body = request_body(kind, model, &messages, tools.as_deref());
    let mut request = client
        .post(endpoint.clone())
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .body(body.to_string());
    request = apply_auth(kind, request, &config.api_key);
    let response = request.send().await.map_err(|error| {
        if error.is_timeout() {
            "AI 请求超时，请稍后重试".to_owned()
        } else if error.is_connect() {
            format!(
                "无法连接 AI 服务（{}），请检查 Base URL 和网络",
                endpoint.host_str().unwrap_or("?")
            )
        } else {
            format!("发送 AI 请求失败：{error}")
        }
    })?;

    let status = response.status();
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        return Err(format!(
            "AI 服务返回 HTTP {}：{}",
            status.as_u16(),
            api_error(&detail)
        ));
    }

    let streaming = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("event-stream"));

    if streaming {
        stream_response(kind, response, on_event).await;
    } else {
        // A proxy or provider that ignores `stream` still returns usable JSON.
        let raw = response
            .text()
            .await
            .map_err(|_| "读取 AI 回复失败".to_owned())?;
        let text = plain_content(kind, &raw).unwrap_or_default();
        let tool_calls = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v.pointer("/choices/0/message/tool_calls").cloned())
            .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()));
        if text.is_empty() && tool_calls.is_none() {
            return Err(format!("AI 服务返回格式异常：{}", truncate(&raw, 160)));
        }
        if !text.is_empty() {
            let _ = on_event.send(AiEvent::Delta { text });
        }
        if let Some(tool_calls) = tool_calls {
            let _ = on_event.send(AiEvent::ToolCalls { tool_calls });
        }
        let _ = on_event.send(AiEvent::Done);
    }
    Ok(())
}

/// Fetch the provider's model catalogue. Most routers expose the
/// OpenAI-compatible `GET /models`; Gemini also returns `{ models: [...] }`.
#[tauri::command]
pub async fn ai_list_models(config: AiConfig) -> Result<Vec<AiModel>, String> {
    let kind = api_kind(&config);
    let base = api_base(&config.base_url)?;
    let mut endpoint = base.clone();
    let path = base.path().trim_end_matches('/');
    endpoint.set_path(&format!("{path}/models"));
    let client = network::ai_api_client(network::is_direct_target(&endpoint))?;
    let mut request = client
        .get(endpoint.clone())
        .header("Accept", "application/json");
    request = apply_auth(kind, request, &config.api_key);
    let response = request.send().await.map_err(|error| {
        if error.is_timeout() {
            "获取模型列表超时".to_owned()
        } else if error.is_connect() {
            format!(
                "无法连接 AI 服务（{}）",
                endpoint.host_str().unwrap_or("?")
            )
        } else {
            format!("获取模型列表失败：{error}")
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        return Err(format!(
            "模型列表返回 HTTP {}：{}",
            status.as_u16(),
            api_error(&detail)
        ));
    }
    let raw = response
        .text()
        .await
        .map_err(|_| "读取模型列表失败".to_owned())?;
    parse_models(&raw)
}

async fn stream_response(
    kind: &str,
    mut response: reqwest::Response,
    on_event: Channel<AiEvent>,
) {
    let mut buffer = String::new();
    let mut tool_calls: BTreeMap<u64, Value> = BTreeMap::new();
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => {
                let _ = on_event.send(AiEvent::Error {
                    message: format!("AI 回复中断：{error}"),
                });
                return;
            }
        };
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        loop {
            let Some(index) = buffer.find('\n') else { break };
            let line: String = buffer.drain(..=index).collect();
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            // Anthropic and Responses send `event:` lines before `data:`.
            let Some(payload) = line.strip_prefix("data:") else {
                continue;
            };
            let payload = payload.trim();
            if payload == "[DONE]" {
                if !tool_calls.is_empty() {
                    let list: Vec<Value> = tool_calls.into_values().collect();
                    let _ = on_event.send(AiEvent::ToolCalls {
                        tool_calls: Value::Array(list),
                    });
                }
                let _ = on_event.send(AiEvent::Done);
                return;
            }
            let Ok(value) = serde_json::from_str::<Value>(payload) else {
                continue;
            };
            if let Some(message) = error_text(&value) {
                let _ = on_event.send(AiEvent::Error { message });
                return;
            }
            if let Some(text) = reasoning_text(kind, &value) {
                if !text.is_empty() && on_event.send(AiEvent::Reasoning { text }).is_err() {
                    return;
                }
            }
            if let Some(text) = chunk_text(kind, &value) {
                if !text.is_empty() && on_event.send(AiEvent::Delta { text }).is_err() {
                    return;
                }
            }
            if let Some(deltas) = value
                .pointer("/choices/0/delta/tool_calls")
                .and_then(Value::as_array)
            {
                for part in deltas {
                    let idx = part.get("index").and_then(Value::as_u64).unwrap_or(0);
                    let entry = tool_calls.entry(idx).or_insert_with(|| {
                        json!({
                            "id": part.get("id").and_then(Value::as_str).unwrap_or(""),
                            "type": "function",
                            "function": { "name": "", "arguments": "" }
                        })
                    });
                    if let Some(id) = part.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            entry["id"] = json!(id);
                        }
                    }
                    if let Some(name) = part.pointer("/function/name").and_then(Value::as_str) {
                        let prev = entry["function"]["name"].as_str().unwrap_or("");
                        entry["function"]["name"] = json!(format!("{prev}{name}"));
                    }
                    if let Some(args) = part.pointer("/function/arguments").and_then(Value::as_str) {
                        let prev = entry["function"]["arguments"].as_str().unwrap_or("");
                        entry["function"]["arguments"] = json!(format!("{prev}{args}"));
                    }
                }
            }
        }
    }
    if !tool_calls.is_empty() {
        let list: Vec<Value> = tool_calls.into_values().collect();
        let _ = on_event.send(AiEvent::ToolCalls {
            tool_calls: Value::Array(list),
        });
    }
    // Not every provider closes the stream with `[DONE]`.
    let _ = on_event.send(AiEvent::Done);
}

fn error_text(value: &Value) -> Option<String> {
    value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| {
            (value.get("type").and_then(Value::as_str) == Some("error"))
                .then(|| value.get("message").and_then(Value::as_str))
                .flatten()
        })
        .map(str::to_owned)
}

fn chunk_text(kind: &str, value: &Value) -> Option<String> {
    match kind {
        "responses" => value
            .get("delta")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                value
                    .pointer("/response/output/0/content/0/text")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            }),
        "anthropic" => value
            .pointer("/delta/text")
            .and_then(Value::as_str)
            .map(str::to_owned),
        "gemini" => gemini_text(value),
        _ => {
            let choice = value.get("choices")?.get(0)?;
            choice
                .pointer("/delta/content")
                .and_then(Value::as_str)
                .or_else(|| choice.pointer("/message/content").and_then(Value::as_str))
                .map(str::to_owned)
        }
    }
}

/// Many reasoning-capable routes expose thinking as a sibling of `content`,
/// usually as `reasoning_content`, `reasoning`, `thinking`, or `thought`.
/// We only forward what the provider actually streams; if a provider hides
/// reasoning, the UI simply shows the normal answer stream.
fn reasoning_text(kind: &str, value: &Value) -> Option<String> {
    let item = if kind == "responses" {
        value.get("item").filter(|item| item.is_object())
    } else {
        None
    };
    let candidates: Vec<&Value> = match item {
        Some(item) => vec![item],
        None => vec![value],
    };
    let mut texts: Vec<String> = Vec::new();
    for candidate in candidates {
        let deltas: Vec<&Value> = candidate
            .get("choices")
            .and_then(Value::as_array)
            .map(|choices| choices.iter().map(|choice| choice.get("delta").unwrap_or(choice)).collect())
            .unwrap_or_else(|| vec![candidate.get("delta").filter(|v| v.is_object()).unwrap_or(candidate)]);
        for delta in deltas {
            for key in ["reasoning_content", "reasoning", "thinking", "thought"] {
                let text = delta.get(key).and_then(Value::as_str)
                    .or_else(|| delta.get("delta").and_then(|d| d.get(key)).and_then(Value::as_str));
                if let Some(text) = text {
                    texts.push(text.to_owned());
                    break;
                }
            }
        }
    }
    (!texts.is_empty()).then(|| texts.join(""))
}

fn gemini_text(value: &Value) -> Option<String> {
    let parts = value.pointer("/candidates/0/content/parts")?.as_array()?;
    let text: String = parts
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect();
    (!text.is_empty()).then_some(text)
}

fn plain_content(kind: &str, raw: &str) -> Option<String> {
    let value: Value = serde_json::from_str(raw).ok()?;
    match kind {
        "responses" => {
            if let Some(text) = value.get("output_text").and_then(Value::as_str) {
                return Some(text.to_owned());
            }
            let mut text = String::new();
            for item in value.get("output")?.as_array()? {
                for part in item.get("content")?.as_array()? {
                    if let Some(chunk) = part.get("text").and_then(Value::as_str) {
                        text.push_str(chunk);
                    }
                }
            }
            Some(text)
        }
        "anthropic" => {
            let mut text = String::new();
            for part in value.get("content")?.as_array()? {
                if let Some(chunk) = part.get("text").and_then(Value::as_str) {
                    text.push_str(chunk);
                }
            }
            Some(text)
        }
        "gemini" => gemini_text(&value),
        _ => value
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .or_else(|| value.pointer("/choices/0/text").and_then(Value::as_str))
            .map(str::to_owned),
    }
}

fn request_body(kind: &str, model: &str, messages: &[AiMessage], tools: Option<&[Value]>) -> Value {
    match kind {
        "responses" => {
            let system: Vec<&str> = messages
                .iter()
                .filter(|message| message.role == "system")
                .filter_map(|message| message.content.as_deref())
                .collect();
            let input: Vec<Value> = messages
                .iter()
                .filter(|message| message.role != "system")
                .map(|message| {
                    let content_type = if message.role == "assistant" {
                        "output_text"
                    } else {
                        "input_text"
                    };
                    json!({
                        "role": message.role,
                        "content": [{ "type": content_type, "text": message.content.as_deref().unwrap_or("") }],
                    })
                })
                .collect();
            let mut body = json!({ "model": model, "input": input, "stream": true });
            if !system.is_empty() {
                body["instructions"] = json!(system.join("\n\n"));
            }
            body
        }
        "anthropic" => {
            let system: Vec<&str> = messages
                .iter()
                .filter(|message| message.role == "system")
                .filter_map(|message| message.content.as_deref())
                .collect();
            let turns: Vec<Value> = messages
                .iter()
                .filter(|message| message.role != "system")
                .map(|message| {
                    json!({ "role": message.role, "content": message.content.as_deref().unwrap_or("") })
                })
                .collect();
            let mut body = json!({
                "model": model,
                "max_tokens": DEFAULT_MAX_TOKENS,
                "messages": turns,
                "stream": true,
            });
            if !system.is_empty() {
                body["system"] = json!(system.join("\n\n"));
            }
            body
        }
        "gemini" => {
            let system: Vec<&str> = messages
                .iter()
                .filter(|message| message.role == "system")
                .filter_map(|message| message.content.as_deref())
                .collect();
            let contents: Vec<Value> = messages
                .iter()
                .filter(|message| message.role != "system")
                .map(|message| {
                    let role = if message.role == "assistant" {
                        "model"
                    } else {
                        "user"
                    };
                    json!({
                        "role": role,
                        "parts": [{ "text": message.content.as_deref().unwrap_or("") }],
                    })
                })
                .collect();
            let mut body = json!({ "contents": contents });
            if !system.is_empty() {
                body["systemInstruction"] =
                    json!({ "parts": [{ "text": system.join("\n\n") }] });
            }
            body
        }
        _ => {
            let mut body = json!({ "model": model, "messages": messages, "stream": true });
            if let Some(tools) = tools.filter(|t| !t.is_empty()) {
                body["tools"] = json!(tools);
                body["tool_choice"] = json!("auto");
            }
            body
        }
    }
}

fn apply_auth(
    kind: &str,
    mut request: reqwest::RequestBuilder,
    api_key: &str,
) -> reqwest::RequestBuilder {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return request;
    }
    match kind {
        "anthropic" => {
            request = request
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01");
        }
        "gemini" => {
            request = request.header("x-goog-api-key", api_key);
        }
        _ => {
            request = request.bearer_auth(api_key);
        }
    }
    request
}

fn api_error(raw: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(raw) {
        if let Some(message) = value.pointer("/error/message").and_then(Value::as_str) {
            return message.to_owned();
        }
        if let Some(message) = value.get("message").and_then(Value::as_str) {
            return message.to_owned();
        }
    }
    let text = raw.trim();
    if text.is_empty() {
        "没有返回错误详情".to_owned()
    } else {
        truncate(text, 200)
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut result: String = text.chars().take(limit).collect();
    result.push('…');
    result
}

/// Extract a compact plain-text excerpt from cached article HTML for the
/// in-app AI context. This is deliberately bounded so a large saved article
/// cannot blow past the transport limits of the chat API.
pub fn plain_text_excerpt(html: &str, limit: usize) -> String {
    let document = scraper::Html::parse_fragment(html);
    let text = document
        .root_element()
        .text()
        .collect::<Vec<_>>()
        .join(" ");
    truncate(
        &text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string(),
        limit,
    )
}

fn validate_messages(messages: &[AiMessage]) -> Result<(), String> {
    if messages.is_empty() {
        return Err("没有可发送的内容".into());
    }
    if messages.len() > MAX_MESSAGES {
        return Err("对话太长了，请新开一轮".into());
    }
    for message in messages {
        if !matches!(message.role.as_str(), "system" | "user" | "assistant" | "tool") {
            return Err("消息角色无效".into());
        }
        if message.content.as_deref().unwrap_or("").len() > MAX_MESSAGE_BYTES {
            return Err("单条消息太长".into());
        }
    }
    Ok(())
}

/// Parses and validates the base URL, then strips a known endpoint suffix so
/// `.../v1/chat/completions` and `.../v1` both become `.../v1`.
fn api_base(raw: &str) -> Result<Url, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("请先在 AI 设置里填写 Base URL".into());
    }
    let mut url = Url::parse(raw).map_err(|_| "Base URL 不是有效网址".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Base URL 只支持 http / https".into());
    }
    if url.host_str().map_or(true, str::is_empty) {
        return Err("Base URL 缺少主机名".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Base URL 里不要带账号密码".into());
    }
    let mut path = url.path().trim_end_matches('/').to_owned();
    for suffix in [
        "/chat/completions",
        "/responses",
        "/messages",
        "/systemone",
        "/models",
    ] {
        if path.ends_with(suffix) {
            path.truncate(path.len() - suffix.len());
            break;
        }
    }
    if path.is_empty() {
        path.push('/');
    }
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// Accepts the common shapes: `https://host/v1`, trailing slash variants, and
/// a URL that already points at `.../chat/completions` (Azure-style query
/// strings are preserved).
fn chat_endpoint(base: &str) -> Result<Url, String> {
    let raw = base.trim();
    if raw.is_empty() {
        return Err("请先在 AI 设置里填写 Base URL".into());
    }
    let mut url = Url::parse(raw).map_err(|_| "Base URL 不是有效网址".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Base URL 只支持 http / https".into());
    }
    if url.host_str().map_or(true, str::is_empty) {
        return Err("Base URL 缺少主机名".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Base URL 里不要带账号密码".into());
    }
    let path = url.path().trim_end_matches('/').to_owned();
    if !path.ends_with("/chat/completions") {
        url.set_path(&format!("{path}/chat/completions"));
    }
    Ok(url)
}

fn append_endpoint(base: &str, suffix: &str) -> Result<Url, String> {
    let mut url = api_base(base)?;
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&format!("{path}{suffix}"));
    Ok(url)
}

fn endpoint_for(kind: &str, base: &str, model: &str) -> Result<Url, String> {
    match kind {
        "openai" => chat_endpoint(base),
        "responses" => append_endpoint(base, "/responses"),
        "anthropic" => append_endpoint(base, "/messages"),
        "systemone" => append_endpoint(base, "/systemone"),
        "gemini" => {
            let model = model.trim();
            if model.is_empty() {
                return Err("请先在 AI 设置里填写模型名称".into());
            }
            let base = api_base(base)?;
            let root = base.as_str().trim_end_matches('/');
            let url = format!(
                "{root}/models/{}:streamGenerateContent?alt=sse",
                encode_path_segment(model)
            );
            Url::parse(&url).map_err(|_| "Gemini 接口地址无效".to_owned())
        }
        _ => chat_endpoint(base),
    }
}

/// Gemini model ids look like `gemini-2.0-flash` or `group/gpt-666`; the
/// slash must be percent-encoded so it stays inside one path segment.
fn encode_path_segment(value: &str) -> String {
    let mut result = String::new();
    for byte in value.as_bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(*byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            result.push(*byte as char);
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

fn parse_models(raw: &str) -> Result<Vec<AiModel>, String> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|_| format!("模型列表格式异常：{}", truncate(raw, 160)))?;
    let items = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .ok_or_else(|| "模型列表里没有 data / models 字段".to_owned())?;
    let mut models = Vec::new();
    for item in items {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .or_else(|| item.get("name").and_then(Value::as_str))
            .or_else(|| item.get("model").and_then(Value::as_str))
            .map(|id| id.strip_prefix("models/").unwrap_or(id).to_owned());
        let Some(id) = id.filter(|id| !id.is_empty()) else {
            continue;
        };
        let display_name = item
            .get("display_name")
            .and_then(Value::as_str)
            .or_else(|| item.get("displayName").and_then(Value::as_str))
            .map(str::to_owned);
        let context_length = item
            .get("context_length")
            .and_then(Value::as_u64)
            .or_else(|| item.get("contextLength").and_then(Value::as_u64))
            .or_else(|| item.get("inputTokenLimit").and_then(Value::as_u64))
            .or_else(|| item.get("max_input_tokens").and_then(Value::as_u64));
        models.push(AiModel {
            id,
            display_name,
            context_length,
        });
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: &str, content: &str) -> AiMessage {
        AiMessage {
            role: role.into(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
        }
    }

    #[test]
    fn endpoint_accepts_root_version_and_full_paths() {
        for (input, expected) in [
            ("http://127.0.0.1:3425/v1", "http://127.0.0.1:3425/v1/chat/completions"),
            ("https://api.example.com/v1/", "https://api.example.com/v1/chat/completions"),
            ("https://api.example.com", "https://api.example.com/chat/completions"),
            (
                "https://api.example.com/v1/chat/completions",
                "https://api.example.com/v1/chat/completions",
            ),
        ] {
            assert_eq!(chat_endpoint(input).unwrap().as_str(), expected);
        }
        assert_eq!(
            chat_endpoint("https://x.example/openai/deployments/a/chat/completions?api-version=2024-06-01")
                .unwrap()
                .as_str(),
            "https://x.example/openai/deployments/a/chat/completions?api-version=2024-06-01"
        );
    }

    #[test]
    fn endpoint_rejects_unsafe_inputs() {
        for input in ["", "ftp://host/v1", "file:///etc/passwd", "https://user:pass@host/v1"] {
            assert!(chat_endpoint(input).is_err(), "accepted {input}");
        }
    }

    #[test]
    fn each_api_type_gets_its_own_path() {
        let base = "http://127.0.0.1:3425/v1";
        assert_eq!(
            endpoint_for("openai", base, "group/gpt-666").unwrap().as_str(),
            "http://127.0.0.1:3425/v1/chat/completions"
        );
        assert_eq!(
            endpoint_for("responses", base, "group/gpt-666").unwrap().as_str(),
            "http://127.0.0.1:3425/v1/responses"
        );
        assert_eq!(
            endpoint_for("anthropic", base, "group/gpt-666").unwrap().as_str(),
            "http://127.0.0.1:3425/v1/messages"
        );
        assert_eq!(
            endpoint_for("systemone", base, "group/gpt-666").unwrap().as_str(),
            "http://127.0.0.1:3425/v1/systemone"
        );
        assert_eq!(
            endpoint_for("gemini", "http://127.0.0.1:3425/v1beta", "group/gpt-666")
                .unwrap()
                .as_str(),
            "http://127.0.0.1:3425/v1beta/models/group%2Fgpt-666:streamGenerateContent?alt=sse"
        );
        assert_eq!(
            endpoint_for("responses", "https://api.example.com/v1/chat/completions", "m")
                .unwrap()
                .as_str(),
            "https://api.example.com/v1/responses"
        );
    }

    #[test]
    fn request_bodies_match_each_protocol() {
        let messages = [
            message("system", "你是助手"),
            message("user", "你好"),
            message("assistant", "在的"),
            message("user", "继续"),
        ];

        let openai = request_body("openai", "m", &messages, None);
        assert_eq!(openai["messages"][0]["role"], "system");
        assert_eq!(openai["stream"], true);

        let responses = request_body("responses", "m", &messages, None);
        assert_eq!(responses["instructions"], "你是助手");
        assert_eq!(responses["input"][0]["content"][0]["type"], "input_text");
        assert_eq!(responses["input"][1]["content"][0]["type"], "output_text");
        assert_eq!(responses["stream"], true);

        let anthropic = request_body("anthropic", "m", &messages, None);
        assert_eq!(anthropic["system"], "你是助手");
        assert_eq!(anthropic["max_tokens"], DEFAULT_MAX_TOKENS);
        assert_eq!(anthropic["messages"].as_array().unwrap().len(), 3);
        assert_eq!(anthropic["stream"], true);

        let gemini = request_body("gemini", "m", &messages, None);
        assert_eq!(
            gemini["systemInstruction"]["parts"][0]["text"],
            "你是助手"
        );
        assert_eq!(gemini["contents"][1]["role"], "model");
        assert_eq!(gemini["contents"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn stream_chunks_map_to_text_for_every_api_type() {
        let cases = [
            (
                "openai",
                r#"{"choices":[{"delta":{"content":"你好"}}]}"#,
                "你好",
            ),
            (
                "systemone",
                r#"{"choices":[{"delta":{"content":"你好"}}]}"#,
                "你好",
            ),
            (
                "responses",
                r#"{"type":"response.output_text.delta","delta":"你好"}"#,
                "你好",
            ),
            (
                "anthropic",
                r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"你好"}}"#,
                "你好",
            ),
            (
                "gemini",
                r#"{"candidates":[{"content":{"parts":[{"text":"你好"}]}}]}"#,
                "你好",
            ),
        ];
        for (kind, raw, expected) in cases {
            let value: Value = serde_json::from_str(raw).unwrap();
            assert_eq!(chunk_text(kind, &value).as_deref(), Some(expected), "{kind}");
        }
        let usage: Value =
            serde_json::from_str(r#"{"choices":[],"usage":{"total_tokens":3}}"#).unwrap();
        assert_eq!(chunk_text("openai", &usage), None);
    }

    #[test]
    fn reasoning_chunks_are_detected_without_hiding_answer_text() {
        let value: Value = serde_json::from_str(
            r#"{"choices":[{"delta":{"reasoning_content":"我先确认日期","content":"结论"}}]}"#,
        )
        .unwrap();
        assert_eq!(reasoning_text("openai", &value).as_deref(), Some("我先确认日期"));
        assert_eq!(chunk_text("openai", &value).as_deref(), Some("结论"));

        let value: Value = serde_json::from_str(
            r#"{"choices":[{"delta":{"reasoning":"检查上下文"}}]}"#,
        )
        .unwrap();
        assert_eq!(reasoning_text("openai", &value).as_deref(), Some("检查上下文"));
        assert_eq!(chunk_text("openai", &value), None);
    }

    #[test]
    fn plain_responses_match_each_protocol() {
        let cases = [
            (
                "openai",
                r#"{"choices":[{"message":{"content":"完整回复"}}]}"#,
                "完整回复",
            ),
            (
                "responses",
                r#"{"output":[{"content":[{"type":"output_text","text":"完整回复"}]}]}"#,
                "完整回复",
            ),
            (
                "anthropic",
                r#"{"content":[{"type":"text","text":"完整回复"}]}"#,
                "完整回复",
            ),
            (
                "gemini",
                r#"{"candidates":[{"content":{"parts":[{"text":"完整"},{"text":"回复"}]}}]}"#,
                "完整回复",
            ),
        ];
        for (kind, raw, expected) in cases {
            assert_eq!(
                plain_content(kind, raw).as_deref(),
                Some(expected),
                "{kind}"
            );
        }
    }

    #[test]
    fn parses_openai_and_gemini_model_lists() {
        let openai = parse_models(
            r#"{"data":[{"id":"group/gpt-666","display_name":"难题给强模型","context_length":500000}]}"#,
        )
        .unwrap();
        assert_eq!(openai[0].id, "group/gpt-666");
        assert_eq!(openai[0].display_name.as_deref(), Some("难题给强模型"));
        assert_eq!(openai[0].context_length, Some(500000));

        let gemini = parse_models(
            r#"{"models":[{"name":"models/gemini-2.0-flash","displayName":"Gemini 2.0","inputTokenLimit":1048576}]}"#,
        )
        .unwrap();
        assert_eq!(gemini[0].id, "gemini-2.0-flash");
        assert_eq!(gemini[0].context_length, Some(1048576));
    }
}
