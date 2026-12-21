use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{
    webview::{Color, PageLoadEvent, WebviewBuilder},
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl,
};
use tokio::sync::{oneshot, Mutex as AsyncMutex};

use crate::network;

const WORKER_LABEL: &str = "ai-dom-worker";
const MAX_TEXT_CHARS: usize = 12_000;
const MAX_LINKS: usize = 40;

static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomLink {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomPageResult {
    pub url: String,
    pub title: String,
    pub text: String,
    pub links: Vec<DomLink>,
    #[serde(default)]
    pub action_info: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Default)]
pub struct DomAgentState {
    op_lock: Arc<AsyncMutex<()>>,
    pending_load: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    pending_result: Arc<Mutex<Option<(String, oneshot::Sender<DomPageResult>)>>>,
}

fn next_request_id() -> String {
    let seq = NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("dom-{nanos}-{seq}")
}

fn ensure_worker_webview(
    app: &AppHandle,
    state: &DomAgentState,
    target: url::Url,
) -> Result<(tauri::Webview, oneshot::Receiver<()>), String> {
    let (load_tx, load_rx) = oneshot::channel();
    {
        let mut slot = state.pending_load.lock().map_err(|_| "状态锁异常".to_owned())?;
        *slot = Some(load_tx);
    }

    if let Some(existing) = app.get_webview(WORKER_LABEL) {
        let _ = existing.hide();
        existing
            .navigate(target)
            .map_err(|e| format!("无法导航 AI 抓取视图 · {e}"))?;
        return Ok((existing, load_rx));
    }

    let window = app.get_window("main").ok_or("主窗口不存在")?;
    let pending_load = Arc::clone(&state.pending_load);
    let webview = window
        .add_child(
            WebviewBuilder::new(WORKER_LABEL, WebviewUrl::External(target))
                .background_color(Color(23, 23, 23, 255))
                .focused(false)
                .on_page_load(move |_webview, payload| {
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        if let Ok(mut guard) = pending_load.lock() {
                            if let Some(tx) = guard.take() {
                                let _ = tx.send(());
                            }
                        }
                    }
                }),
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(1280.0, 800.0),
        )
        .map_err(|e| format!("无法创建 AI 抓取视图 · {e}"))?;
    let _ = webview.hide();
    Ok((webview, load_rx))
}

fn build_extract_script(
    request_id: &str,
    selector: Option<&str>,
    extract_mode: &str,
) -> String {
    let req_json = serde_json::to_string(request_id).unwrap_or_else(|_| "\"\"".into());
    let sel_json = serde_json::to_string(&selector).unwrap_or_else(|_| "null".into());
    let mode_json = serde_json::to_string(extract_mode).unwrap_or_else(|_| "\"readable\"".into());
    format!(
        r#"(() => {{
  const requestId = {req_json};
  const selector = {sel_json};
  const mode = {mode_json};
  const maxText = {MAX_TEXT_CHARS};
  const maxLinks = {MAX_LINKS};
  const send = (payload) => {{
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {{
      window.__TAURI_INTERNALS__.invoke('report_ai_dom_result', {{ requestId, payload }}).catch(() => {{}});
    }}
  }};
  try {{
    const clean = (s) => (s || '').replace(/\u00a0/g, ' ').replace(/[ \t]+\n/g, '\n').replace(/\n{{3,}}/g, '\n\n').trim();
    let text = '';
    if (selector) {{
      const nodes = Array.from(document.querySelectorAll(selector)).slice(0, 30);
      if (nodes.length === 0) {{
        text = '';
      }} else if (mode === 'html') {{
        text = nodes.map(n => n.outerHTML).join('\n').slice(0, maxText);
      }} else {{
        text = nodes.map(n => clean(n.innerText || n.textContent)).filter(Boolean).join('\n\n').slice(0, maxText);
      }}
    }} else if (mode === 'html') {{
      const root = document.querySelector('main, article, #main-outlet, [role="main"]') || document.body;
      text = (root ? root.innerHTML : '').slice(0, maxText);
    }} else {{
      const root = document.querySelector('main, article, #main-outlet, .topic-list, [role="main"]') || document.body;
      text = clean(root ? (root.innerText || root.textContent) : '').slice(0, maxText);
    }}
    const seen = new Set();
    const links = [];
    const scope = selector ? (document.querySelector(selector) || document) : document;
    for (const a of scope.querySelectorAll('a[href]')) {{
      const href = a.href || '';
      if (!href || href.startsWith('javascript:') || href.startsWith('mailto:') || seen.has(href)) continue;
      const label = clean(a.innerText || a.textContent || a.getAttribute('aria-label') || '');
      if (!label) continue;
      seen.add(href);
      links.push({{ text: label.slice(0, 120), href }});
      if (links.length >= maxLinks) break;
    }}
    send({{
      url: location.href,
      title: document.title || '',
      text,
      links,
      actionInfo: null,
      error: null
    }});
  }} catch (err) {{
    send({{
      url: location.href || '',
      title: document.title || '',
      text: '',
      links: [],
      actionInfo: null,
      error: String(err && err.message ? err.message : err)
    }});
  }}
}})();"#
    )
}

fn build_interact_script(
    request_id: &str,
    action: &str,
    selector: Option<&str>,
    value: Option<&str>,
    extract_selector: Option<&str>,
    wait_ms: u64,
) -> String {
    let req_json = serde_json::to_string(request_id).unwrap_or_else(|_| "\"\"".into());
    let act_json = serde_json::to_string(action).unwrap_or_else(|_| "\"query\"".into());
    let sel_json = serde_json::to_string(&selector).unwrap_or_else(|_| "null".into());
    let val_json = serde_json::to_string(&value).unwrap_or_else(|_| "null".into());
    let ext_json = serde_json::to_string(&extract_selector).unwrap_or_else(|_| "null".into());
    format!(
        r#"(() => {{
  const requestId = {req_json};
  const action = {act_json};
  const selector = {sel_json};
  const value = {val_json};
  const extractSelector = {ext_json};
  const waitMs = {wait_ms};
  const maxText = {MAX_TEXT_CHARS};
  const maxLinks = {MAX_LINKS};
  const send = (payload) => {{
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {{
      window.__TAURI_INTERNALS__.invoke('report_ai_dom_result', {{ requestId, payload }}).catch(() => {{}});
    }}
  }};
  const collect = (actionInfo, error) => {{
    const clean = (s) => (s || '').replace(/\u00a0/g, ' ').replace(/[ \t]+\n/g, '\n').replace(/\n{{3,}}/g, '\n\n').trim();
    const sel = extractSelector || null;
    let text = '';
    if (sel) {{
      const nodes = Array.from(document.querySelectorAll(sel)).slice(0, 30);
      text = nodes.map(n => clean(n.innerText || n.textContent)).filter(Boolean).join('\n\n').slice(0, maxText);
    }} else {{
      const root = document.querySelector('main, article, #main-outlet, .topic-list, [role="main"]') || document.body;
      text = clean(root ? (root.innerText || root.textContent) : '').slice(0, maxText);
    }}
    const seen = new Set();
    const links = [];
    for (const a of document.querySelectorAll('a[href]')) {{
      const href = a.href || '';
      if (!href || href.startsWith('javascript:') || href.startsWith('mailto:') || seen.has(href)) continue;
      const label = clean(a.innerText || a.textContent || a.getAttribute('aria-label') || '');
      if (!label) continue;
      seen.add(href);
      links.push({{ text: label.slice(0, 120), href }});
      if (links.length >= maxLinks) break;
    }}
    send({{ url: location.href, title: document.title || '', text, links, actionInfo, error }});
  }};
  try {{
    let info = '';
    if (action === 'click') {{
      const el = selector ? document.querySelector(selector) : null;
      if (!el) return collect(null, '未找到可点击元素: ' + selector);
      el.scrollIntoView({{ block: 'center' }});
      el.click();
      info = '已点击 ' + selector;
    }} else if (action === 'fill') {{
      const el = selector ? document.querySelector(selector) : null;
      if (!el) return collect(null, '未找到输入框元素: ' + selector);
      el.focus();
      el.value = value ?? '';
      el.dispatchEvent(new Event('input', {{ bubbles: true }}));
      el.dispatchEvent(new Event('change', {{ bubbles: true }}));
      info = '已输入内容到 ' + selector;
    }} else if (action === 'scroll') {{
      const dy = Number(value);
      if (Number.isFinite(dy) && dy !== 0) {{
        window.scrollBy(0, dy);
        info = '已滚动 ' + dy + 'px';
      }} else {{
        window.scrollTo(0, document.body.scrollHeight);
        info = '已滚动到页面底部';
      }}
    }} else {{
      info = '已查询当前页面 DOM';
    }}
    setTimeout(() => collect(info, null), waitMs);
  }} catch (err) {{
    collect(null, String(err && err.message ? err.message : err));
  }}
}})();"#
    )
}

async fn await_dom_callback(
    state: &DomAgentState,
    webview: &tauri::Webview,
    script: &str,
    request_id: String,
    timeout: Duration,
) -> Result<DomPageResult, String> {
    let (res_tx, res_rx) = oneshot::channel();
    {
        let mut slot = state.pending_result.lock().map_err(|_| "状态锁异常".to_owned())?;
        *slot = Some((request_id, res_tx));
    }
    webview
        .eval(script)
        .map_err(|e| format!("注入 DOM 脚本失败 · {e}"))?;
    match tokio::time::timeout(timeout, res_rx).await {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(_)) => Err("页面数据回传中断".into()),
        Err(_) => {
            if let Ok(mut slot) = state.pending_result.lock() {
                *slot = None;
            }
            Err("提取页面 DOM 超时".into())
        }
    }
}

pub async fn fetch_webpage(
    app: &AppHandle,
    state: &DomAgentState,
    url: &str,
    selector: Option<&str>,
    wait_ms: Option<u64>,
    extract_mode: Option<&str>,
) -> Result<DomPageResult, String> {
    let _guard = state.op_lock.lock().await;
    let target = network::validated_navigation_url(url)?;
    let (webview, load_rx) = ensure_worker_webview(app, state, target)?;

    let _ = tokio::time::timeout(Duration::from_secs(20), load_rx).await;
    let settle_ms = wait_ms.unwrap_or(1200).clamp(200, 8000);
    tokio::time::sleep(Duration::from_millis(settle_ms)).await;

    let request_id = next_request_id();
    let mode = extract_mode.unwrap_or("readable");
    let script = build_extract_script(&request_id, selector, mode);
    await_dom_callback(state, &webview, &script, request_id, Duration::from_secs(10)).await
}

fn resolve_target_label(label: Option<&str>) -> Result<&'static str, String> {
    match label.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("ai-dom-worker") => Ok("ai-dom-worker"),
        Some("linuxdo-embed") => Ok("linuxdo-embed"),
        Some("site-embed") => Ok("site-embed"),
        Some(other) => Err(format!("不支持的目标浏览视图：{other}")),
    }
}

pub async fn read_active_webview(
    app: &AppHandle,
    state: &DomAgentState,
    target_label: Option<&str>,
    selector: Option<&str>,
    extract_mode: Option<&str>,
) -> Result<DomPageResult, String> {
    let _guard = state.op_lock.lock().await;
    let label = resolve_target_label(target_label)?;
    let webview = app
        .get_webview(label)
        .ok_or("当前没有打开的浏览器页面")?;
    let request_id = next_request_id();
    let mode = extract_mode.unwrap_or("readable");
    let script = build_extract_script(&request_id, selector, mode);
    await_dom_callback(state, &webview, &script, request_id, Duration::from_secs(10)).await
}

pub async fn interact_webpage(
    app: &AppHandle,
    state: &DomAgentState,
    target_label: Option<&str>,
    action: &str,
    selector: Option<&str>,
    value: Option<&str>,
    extract_selector: Option<&str>,
    wait_ms: Option<u64>,
) -> Result<DomPageResult, String> {
    let _guard = state.op_lock.lock().await;
    let label = resolve_target_label(target_label)?;
    let webview = app
        .get_webview(label)
        .ok_or("尚未打开任何网页，请先打开目标网页或调用 browse_webpage")?;
    let settle_ms = wait_ms.unwrap_or(800).clamp(100, 8000);
    let request_id = next_request_id();
    let script = build_interact_script(
        &request_id,
        action,
        selector,
        value,
        extract_selector,
        settle_ms,
    );
    let timeout = Duration::from_millis(settle_ms + 8000);
    await_dom_callback(state, &webview, &script, request_id, timeout).await
}

pub fn accept_result(state: &DomAgentState, request_id: &str, payload: DomPageResult) -> Result<(), String> {
    let mut slot = state.pending_result.lock().map_err(|_| "状态锁异常".to_owned())?;
    if let Some((expected_id, _)) = slot.as_ref() {
        if expected_id == request_id {
            if let Some((_, tx)) = slot.take() {
                let _ = tx.send(payload);
            }
            return Ok(());
        }
    }
    Err("无效或已过期的 DOM 回传请求".into())
}

fn build_rss_fetch_script(request_id: &str, target_url: &str) -> String {
    let req_json = serde_json::to_string(request_id).unwrap_or_else(|_| "\"\"".into());
    let url_json = serde_json::to_string(target_url).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(() => {{
  const requestId = {req_json};
  const targetUrl = {url_json};
  const send = (text, error) => {{
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {{
      window.__TAURI_INTERNALS__.invoke('report_ai_dom_result', {{
        requestId,
        payload: {{ url: targetUrl, title: '', text: text || '', links: [], actionInfo: null, error: error || null }}
      }}).catch(() => {{}});
    }}
  }};
  fetch(targetUrl, {{ credentials: 'include' }})
    .then(async (resp) => {{
      const body = await resp.text();
      if (!resp.ok) {{
        send('', 'HTTP ' + resp.status);
        return;
      }}
      send(body, null);
    }})
    .catch((err) => send('', String(err && err.message ? err.message : err)));
}})();"#
    )
}

pub async fn fetch_rss_via_webview(
    app: &AppHandle,
    state: &DomAgentState,
    target_url: &str,
) -> Result<String, String> {
    let _guard = state.op_lock.lock().await;
    let parsed = network::validated_navigation_url(target_url)?;
    let target_host = parsed.host_str().unwrap_or_default().to_owned();

    // Prefer the live embedded LINUX DO webview when it is already on the same origin.
    let webview = if let Some(live) = app
        .get_webview("linuxdo-embed")
        .filter(|w| w.url().ok().and_then(|u| u.host_str().map(|h| h == target_host)).unwrap_or(false))
    {
        live
    } else {
        let origin = url::Url::parse(&format!("{}://{}/", parsed.scheme(), target_host))
            .map_err(|_| "目标站点地址无效".to_owned())?;
        let (worker, load_rx) = ensure_worker_webview(app, state, origin)?;
        let _ = tokio::time::timeout(Duration::from_secs(15), load_rx).await;
        tokio::time::sleep(Duration::from_millis(600)).await;
        worker
    };

    let request_id = next_request_id();
    let script = build_rss_fetch_script(&request_id, parsed.as_str());
    let result = await_dom_callback(state, &webview, &script, request_id, Duration::from_secs(15)).await?;
    if let Some(err) = result.error {
        return Err(format!("浏览器拉取 RSS 失败：{err}"));
    }
    Ok(result.text)
}
