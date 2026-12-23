use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{
    webview::{Color, PageLoadEvent, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl,
};
use tokio::sync::{oneshot, Mutex as AsyncMutex};

use crate::network;

const WORKER_LABEL: &str = "ai-dom-worker";
const MAX_TEXT_CHARS: usize = 12_000;
const MAX_LINKS: usize = 300;

static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomLink {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomElement {
    pub id: u32,
    pub tag: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomCardItem {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub meta: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub stats: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomApiTap {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub sample: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomListCandidate {
    #[serde(default)]
    pub selector: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub sample_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomPagination {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub selector: String,
    #[serde(default)]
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
    pub elements: Vec<DomElement>,
    #[serde(default)]
    pub cards: Vec<DomCardItem>,
    #[serde(default)]
    pub api_taps: Vec<DomApiTap>,
    #[serde(default)]
    pub list_candidates: Vec<DomListCandidate>,
    #[serde(default)]
    pub pagination: Option<DomPagination>,
    #[serde(default)]
    pub action_info: Option<String>,
    #[serde(default)]
    pub preview_image: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DomActivityEvent {
    pub phase: String,
    pub url: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
struct PersistedCursor {
    origin: String,
    selector: String,
    label: String,
}

#[derive(Default)]
pub struct DomAgentState {
    op_lock: Arc<AsyncMutex<()>>,
    pending_load: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    pending_result: Arc<Mutex<Option<(String, oneshot::Sender<DomPageResult>)>>>,
    preview_visible: Arc<Mutex<bool>>,
    last_preview_rect: Arc<Mutex<Option<(f64, f64, f64, f64)>>>,
    last_cursor: Arc<Mutex<Option<PersistedCursor>>>,
}

fn origin_of(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_default()
}

/// GeeFox-inspired lightweight NetworkTap + DOMDistiller JS library injected into WebView2.
fn geefox_extract_js_lib() -> &'static str {
    r##"const installNetworkTap = () => {
    if (window.__muduNetTapInstalled) return;
    window.__muduNetTapInstalled = true;
    const taps = [];
    window.__muduNetTaps = taps;
    const record = (method, url, status, ct, text) => {
      try {
        if (!url || !/^https?:\/\//i.test(url)) return;
        const lower = (ct || '').toLowerCase();
        const isJson = lower.includes('json') || (text && (text.trim().startsWith('{') || text.trim().startsWith('[')));
        if (!isJson) return;
        if (taps.some(t => t.url === url && t.method === method)) return;
        let keys = [];
        try {
          const parsed = JSON.parse(text || '{}');
          if (Array.isArray(parsed)) keys = ['array[' + parsed.length + ']'];
          else if (parsed && typeof parsed === 'object') keys = Object.keys(parsed).slice(0, 8);
        } catch {}
        taps.unshift({
          url: String(url).slice(0, 260),
          method: String(method || 'GET').toUpperCase(),
          status: Number(status) || 0,
          contentType: String(ct || '').split(';')[0].slice(0, 48),
          keys,
          sample: String(text || '').replace(/\s+/g, ' ').slice(0, 220)
        });
        if (taps.length > 24) taps.pop();
      } catch {}
    };
    const origFetch = window.fetch;
    if (typeof origFetch === 'function') {
      window.fetch = async function(...args) {
        const req = args[0];
        const init = args[1] || {};
        const method = init.method || (req && req.method) || 'GET';
        const resp = await origFetch.apply(this, args);
        try {
          const url = resp.url || (typeof req === 'string' ? req : (req && req.url)) || '';
          const ct = resp.headers ? (resp.headers.get('content-type') || '') : '';
          if (ct.toLowerCase().includes('json')) {
            resp.clone().text().then(t => record(method, url, resp.status, ct, t)).catch(() => {});
          }
        } catch {}
        return resp;
      };
    }
    const origOpen = XMLHttpRequest.prototype.open;
    const origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(m, u) {
      this.__muduMethod = m;
      this.__muduUrl = u;
      return origOpen.apply(this, arguments);
    };
    XMLHttpRequest.prototype.send = function() {
      this.addEventListener('load', function() {
        try {
          const ct = this.getResponseHeader('content-type') || '';
          if (ct.toLowerCase().includes('json')) {
            const fullUrl = (() => { try { return new URL(this.__muduUrl, location.href).href; } catch { return this.__muduUrl || ''; } })();
            record(this.__muduMethod || 'GET', fullUrl, this.status, ct, this.responseText || '');
          }
        } catch {}
      });
      return origSend.apply(this, arguments);
    };
  };
  installNetworkTap();
  const isHashLikeCls = (cls) => {
    if (!cls || cls.length < 2) return true;
    if (/^(css|sc|jsx|svelte|tw)-[a-z0-9_-]+$/i.test(cls)) return true;
    if (/^_[a-f0-9]{5,}$/i.test(cls)) return true;
    if (/[0-9].*[0-9].*[0-9]/.test(cls) && cls.length > 10) return true;
    if (/^(hover:|focus:|sm:|md:|lg:|xl:|dark:|flex|grid|block|inline|hidden|relative|absolute|p-|px-|py-|m-|mx-|my-|text-|bg-|border-|rounded|w-|h-|gap-)/.test(cls)) return true;
    return false;
  };
  const stableClassesOf = (el) => {
    if (!el || !el.classList) return [];
    return Array.from(el.classList).filter(c => !isHashLikeCls(c)).slice(0, 2);
  };
  const buildSimpleSelector = (el) => {
    if (!el || el === document.body) return 'body';
    if (el.id && !/[0-9]{4,}/.test(el.id)) return '#' + CSS.escape(el.id);
    const cls = stableClassesOf(el);
    return el.tagName.toLowerCase() + (cls.length ? '.' + cls.map(c => CSS.escape(c)).join('.') : '');
  };
  const distillListCandidates = (cleanFn) => {
    const map = new Map();
    const containers = document.querySelectorAll('main *, #main-outlet *, [role="main"] *, body > div *');
    let checked = 0;
    for (const parent of containers) {
      if (checked++ > 450) break;
      if (parent.children.length < 3 || parent.children.length > 200) continue;
      const groups = new Map();
      for (const ch of parent.children) {
        const tag = ch.tagName.toLowerCase();
        if (['script', 'style', 'meta', 'link', 'svg', 'br', 'hr'].includes(tag)) continue;
        const cls = stableClassesOf(ch)[0] || '';
        const key = cls ? `${tag}.${CSS.escape(cls)}` : tag;
        if (!groups.has(key)) groups.set(key, []);
        groups.get(key).push(ch);
      }
      for (const [key, items] of groups.entries()) {
        if (items.length < 3) continue;
        const linkItems = items.filter(el => el.querySelector('a[href]'));
        if (linkItems.length < 3) continue;
        const parentSel = buildSimpleSelector(parent);
        const sel = parentSel === 'body' ? key : `${parentSel} > ${key}`;
        if (map.has(sel)) continue;
        const firstA = linkItems[0].querySelector('a[href]');
        const sampleTitle = cleanFn(firstA ? (firstA.innerText || firstA.textContent) : (linkItems[0].innerText || '')).slice(0, 80);
        if (sampleTitle.length < 4) continue;
        map.set(sel, { selector: sel, count: linkItems.length, sampleTitle });
      }
    }
    return Array.from(map.values()).sort((a, b) => b.count - a.count).slice(0, 6);
  };
  const extractStructuredCards = (sel, candidates, cleanFn, maxCards) => {
    let nodes = [];
    if (sel) {
      try { nodes = Array.from(document.querySelectorAll(sel)); } catch {}
    } else if (candidates.length > 0) {
      try { nodes = Array.from(document.querySelectorAll(candidates[0].selector)); } catch {}
    }
    if (nodes.length === 0) {
      nodes = Array.from(document.querySelectorAll('.topic-list-item, article, [data-testid*="card"], .athing'));
    }
    const seen = new Set();
    const cards = [];
    for (const el of nodes) {
      const links = Array.from(el.querySelectorAll('a[href]')).filter(a => {
        const h = a.href || '';
        return h && /^https?:\/\//i.test(h) && !h.includes('javascript:');
      });
      if (links.length === 0) continue;
      // Pick the link with the most descriptive title text
      const mainLink = links.reduce((best, cur) => {
        const bt = cleanFn(best.innerText || best.textContent || '');
        const ct = cleanFn(cur.innerText || cur.textContent || '');
        return ct.length > bt.length ? cur : best;
      }, links[0]);
      const url = mainLink.href || '';
      const title = cleanFn(mainLink.innerText || mainLink.textContent || mainLink.getAttribute('aria-label') || '').slice(0, 160);
      if (!url || title.length < 3 || seen.has(url)) continue;
      seen.add(url);
      const rawText = cleanFn(el.innerText || el.textContent || '');
      const statsMatch = rawText.match(/\b(\d+\s*(?:replies|views|likes|upvotes|points|comments|赞|回复|浏览|评论))\b/gi);
      const stats = statsMatch ? statsMatch.slice(0, 3).join(' · ') : '';
      const timeEl = el.querySelector('time, .relative-date, [title*="202"]');
      const authorEl = el.querySelector('[rel="author"], .author, .username, .hnuser, .poster');
      const metaParts = [];
      if (authorEl) metaParts.push(cleanFn(authorEl.innerText || authorEl.textContent).slice(0, 30));
      if (timeEl) metaParts.push(cleanFn(timeEl.innerText || timeEl.getAttribute('title') || '').slice(0, 28));
      const summary = rawText.replace(title, '').replace(/\s+/g, ' ').trim().slice(0, 140);
      cards.push({
        title,
        url,
        meta: metaParts.filter(Boolean).join(' · '),
        summary,
        stats
      });
      if (cards.length >= maxCards) break;
    }
    return cards;
  };
  const detectPagination = (cleanFn) => {
    const controls = document.querySelectorAll('a[href], button, [role="button"]');
    const re = /^(next|next page|load more|show more|more|下一页|下页|加载更多|查看更多|更多)$/i;
    for (const el of controls) {
      if (typeof el.checkVisibility === 'function' && !el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) continue;
      const label = cleanFn(el.innerText || el.getAttribute('aria-label') || el.getAttribute('title') || '');
      if (!label || label.length > 24) continue;
      if (re.test(label) || el.getAttribute('rel') === 'next') {
        const href = el.tagName.toLowerCase() === 'a' ? (el.href || '') : '';
        return { text: label, selector: buildSimpleSelector(el), href };
      }
    }
    return null;
  };"##
}

fn cursor_overlay_js_lib() -> &'static str {
    r##"const ensureCursorNodes = () => {
    let box = document.getElementById('__mudu_cursor_box');
    if (!box) {
      box = document.createElement('div');
      box.id = '__mudu_cursor_box';
      box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483646;border:2px solid #10b981;background:rgba(16,185,129,0.14);border-radius:6px;box-shadow:0 0 0 3px rgba(16,185,129,0.22);transition:left 120ms ease-out,top 120ms ease-out,width 120ms ease-out,height 120ms ease-out;';
      (document.documentElement || document.body).appendChild(box);
    }
    let cur = document.getElementById('__mudu_agent_cursor');
    if (!cur) {
      cur = document.createElement('div');
      cur.id = '__mudu_agent_cursor';
      cur.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;display:inline-flex;align-items:flex-start;gap:4px;transform:translate(-3px,-2px);transition:left 140ms ease-out,top 140ms ease-out;filter:drop-shadow(0 2px 6px rgba(0,0,0,0.45));';
      cur.innerHTML = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none"><path d="M4 2L20 11L12.5 13L10 21L4 2Z" fill="#10b981" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg><span style="margin-top:14px;padding:2px 8px;border-radius:999px;background:#10b981;color:#fff;font:600 11px/16px system-ui,sans-serif;white-space:nowrap;"></span>';
      (document.documentElement || document.body).appendChild(cur);
    }
    return { box, cur };
  };
  const renderCursorState = () => {
    const st = window.__muduCursorState;
    if (!st) return;
    const { box, cur } = ensureCursorNodes();
    const tag = cur.querySelector('span');
    if (tag) tag.textContent = st.label || 'Browser Use';
    let el = document.querySelector('[data-mudu-cursor-target="1"]');
    if (!el && st.selector) {
      try { el = document.querySelector(st.selector); } catch {}
      if (el) el.setAttribute('data-mudu-cursor-target', '1');
    }
    if (el && el.isConnected) {
      const r = el.getBoundingClientRect();
      if (r.width >= 2 && r.height >= 2) {
        box.style.display = 'block';
        box.style.left = Math.max(0, r.left - 3) + 'px';
        box.style.top = Math.max(0, r.top - 3) + 'px';
        box.style.width = (r.width + 6) + 'px';
        box.style.height = (r.height + 6) + 'px';
        cur.style.display = 'inline-flex';
        cur.style.left = Math.max(8, Math.min(window.innerWidth - 24, r.left + r.width * 0.5)) + 'px';
        cur.style.top = Math.max(8, Math.min(window.innerHeight - 24, r.top + r.height * 0.5)) + 'px';
        st.lastRect = {
          left: r.left, top: r.top, width: r.width, height: r.height,
          x: r.left + r.width * 0.5, y: r.top + r.height * 0.5,
        };
        try { sessionStorage.setItem('__mudu_agent_cursor_state', JSON.stringify({ label: st.label, selector: st.selector, lastRect: st.lastRect })); } catch {}
        return;
      }
    }
    // Keep cursor & label persistently visible even if target element left the DOM.
    box.style.display = 'none';
    cur.style.display = 'inline-flex';
    const fallbackX = st.lastRect ? Math.max(12, Math.min(window.innerWidth - 160, st.lastRect.x)) : Math.max(16, window.innerWidth - 180);
    const fallbackY = st.lastRect ? Math.max(12, Math.min(window.innerHeight - 48, st.lastRect.y)) : 18;
    cur.style.left = fallbackX + 'px';
    cur.style.top = fallbackY + 'px';
  };
  const installCursorTracker = () => {
    if (window.__muduCursorTrackerInstalled) return;
    window.__muduCursorTrackerInstalled = true;
    let rafId = 0;
    const schedule = () => {
      if (rafId) return;
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        renderCursorState();
      });
    };
    window.addEventListener('scroll', schedule, { passive: true, capture: true });
    window.addEventListener('resize', schedule, { passive: true });
    try {
      const obs = new MutationObserver(() => {
        if (!document.getElementById('__mudu_agent_cursor') || !document.getElementById('__mudu_cursor_box')) {
          schedule();
        }
      });
      obs.observe(document.documentElement, { childList: true, subtree: true });
    } catch {}
  };
  const showAgentCursor = (el, label, selectorHint) => {
    document.querySelectorAll('[data-mudu-cursor-target]').forEach(n => n.removeAttribute('data-mudu-cursor-target'));
    if (el && el.setAttribute) el.setAttribute('data-mudu-cursor-target', '1');
    let savedRect = null;
    try {
      const prev = JSON.parse(sessionStorage.getItem('__mudu_agent_cursor_state') || 'null');
      if (prev && prev.lastRect) savedRect = prev.lastRect;
    } catch {}
    window.__muduCursorState = {
      label: label || (window.__muduCursorState && window.__muduCursorState.label) || 'Browser Use',
      selector: selectorHint || '',
      lastRect: savedRect,
    };
    try {
      sessionStorage.setItem('__mudu_agent_cursor_state', JSON.stringify({
        label: window.__muduCursorState.label,
        selector: window.__muduCursorState.selector,
        lastRect: window.__muduCursorState.lastRect,
      }));
    } catch {}
    installCursorTracker();
    renderCursorState();
  };"##
}

fn build_restore_cursor_script(selector: &str, label: &str) -> String {
    let sel_json = serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".into());
    let label_json = serde_json::to_string(label).unwrap_or_else(|_| "\"\"".into());
    let lib = cursor_overlay_js_lib();
    format!(
        r##"(() => {{
  {lib}
  let sel = {sel_json};
  let lbl = {label_json};
  if (!lbl) {{
    try {{
      const saved = JSON.parse(sessionStorage.getItem('__mudu_agent_cursor_state') || 'null');
      if (saved) {{
        sel = sel || saved.selector || '';
        lbl = saved.label || '';
      }}
    }} catch {{}}
  }}
  if (!lbl) return;
  let el = null;
  if (sel) {{
    try {{ el = document.querySelector(sel); }} catch {{}}
  }}
  showAgentCursor(el, lbl, sel);
}})();"##
    )
}

fn emit_activity(app: &AppHandle, phase: &str, url: &str, title: &str, detail: &str) {
    let _ = app.emit(
        "ai-dom-activity",
        DomActivityEvent {
            phase: phase.to_owned(),
            url: url.to_owned(),
            title: title.to_owned(),
            detail: detail.to_owned(),
        },
    );
}

fn is_preview_visible(state: &DomAgentState) -> bool {
    state.preview_visible.lock().map(|g| *g).unwrap_or(false)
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

    let keep_visible = is_preview_visible(state);
    if let Some(existing) = app.get_webview(WORKER_LABEL) {
        if !keep_visible {
            let _ = existing.hide();
        }
        existing
            .navigate(target)
            .map_err(|e| format!("无法导航 AI 抓取视图 · {e}"))?;
        return Ok((existing, load_rx));
    }

    let saved_rect = state.last_preview_rect.lock().ok().and_then(|g| *g);
    let (init_x, init_y, init_w, init_h) = saved_rect.unwrap_or((0.0, 0.0, 120.0, 120.0));
    let show_now = keep_visible && saved_rect.is_some();
    let window = app.get_window("main").ok_or("主窗口不存在")?;
    let pending_load = Arc::clone(&state.pending_load);
    let last_cursor = Arc::clone(&state.last_cursor);
    let webview = window
        .add_child(
            WebviewBuilder::new(WORKER_LABEL, WebviewUrl::External(target))
                .background_color(Color(23, 23, 23, 255))
                .focused(false)
                .on_page_load(move |wv, payload| {
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        if let Ok(mut guard) = pending_load.lock() {
                            if let Some(tx) = guard.take() {
                                let _ = tx.send(());
                            }
                        }
                        let restored = last_cursor.lock().ok().and_then(|g| g.clone());
                        if let Some(cur) = restored {
                            let page_origin = payload.url().origin().ascii_serialization();
                            if cur.origin.is_empty() || cur.origin == page_origin {
                                let script = build_restore_cursor_script(&cur.selector, &cur.label);
                                let _ = wv.eval(&script);
                            }
                        } else {
                            let script = build_restore_cursor_script("", "");
                            let _ = wv.eval(&script);
                        }
                    }
                }),
            LogicalPosition::new(init_x, init_y),
            LogicalSize::new(init_w, init_h),
        )
        .map_err(|e| format!("无法创建 AI 抓取视图 · {e}"))?;
    if !show_now {
        let _ = webview.hide();
    }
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
    let cursor_lib = cursor_overlay_js_lib();
    let geefox_lib = geefox_extract_js_lib();
    format!(
        r##"(() => {{
  const requestId = {req_json};
  const selector = {sel_json};
  const mode = {mode_json};
  const maxText = {MAX_TEXT_CHARS};
  const maxLinks = {MAX_LINKS};
  {geefox_lib}
  const send = (payload) => {{
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {{
      window.__TAURI_INTERNALS__.invoke('report_ai_dom_result', {{ requestId, payload }}).catch(() => {{}});
    }}
  }};
  try {{
    const clean = (s) => (s || '').replace(/\u00a0/g, ' ').replace(/[ \t]+\n/g, '\n').replace(/\n{{3,}}/g, '\n\n').trim();
    const bodyTextRaw = (document.querySelector('pre')?.textContent || document.body?.textContent || '').trim();
    const isJsonDoc = (document.contentType || '').toLowerCase().includes('json')
      || mode === 'raw'
      || bodyTextRaw.startsWith('[{{')
      || bodyTextRaw.startsWith('{{"');
    const effMaxText = isJsonDoc ? 400000 : maxText;
    let text = '';
    if (isJsonDoc && !selector) {{
      text = bodyTextRaw.slice(0, effMaxText);
    }} else if (selector) {{
      const nodes = Array.from(document.querySelectorAll(selector)).slice(0, 30);
      if (nodes.length === 0) {{
        text = '';
      }} else if (mode === 'html') {{
        text = nodes.map(n => n.outerHTML).join('\n').slice(0, effMaxText);
      }} else {{
        text = nodes.map(n => clean(n.innerText || n.textContent)).filter(Boolean).join('\n\n').slice(0, effMaxText);
      }}
    }} else if (mode === 'html') {{
      const root = document.querySelector('main, article, #main-outlet, [role="main"]') || document.body;
      text = (root ? root.innerHTML : '').slice(0, effMaxText);
    }} else {{
      const root = document.querySelector('main, article, #main-outlet, .topic-list, [role="main"]') || document.body;
      text = clean(root ? (root.innerText || root.textContent) : '').slice(0, effMaxText);
    }}
    const seen = new Set();
    const links = [];
    const scope = selector
      ? (document.querySelector(selector) || document)
      : (document.querySelector('main, #main-outlet, .topic-list, [role="main"]') || document);
    for (const a of scope.querySelectorAll('a[href]')) {{
      const href = a.href || '';
      if (!href || href.startsWith('javascript:') || href.startsWith('mailto:') || seen.has(href)) continue;
      const label = clean(a.innerText || a.textContent || a.getAttribute('aria-label') || '');
      if (!label) continue;
      seen.add(href);
      links.push({{ text: label.slice(0, 120), href }});
      if (links.length >= maxLinks) break;
    }}
    let ogImg =
      document.querySelector('meta[property="og:image"]')?.content ||
      document.querySelector('meta[name="twitter:image"]')?.content ||
      document.querySelector('meta[property="og:image:secure_url"]')?.content ||
      '';
    let previewImage = '';
    if (ogImg) {{
      try {{ previewImage = new URL(ogImg, location.href).href; }} catch {{}}
    }}
    if (!previewImage) {{
      for (const img of Array.from(document.querySelectorAll('main img, article img, img'))) {{
        const src = img.currentSrc || img.getAttribute('src') || '';
        if (!src || src.startsWith('data:')) continue;
        const w = img.naturalWidth || img.width || 0;
        const h = img.naturalHeight || img.height || 0;
        if (w >= 240 && h >= 120) {{
          try {{ previewImage = new URL(src, location.href).href; }} catch {{}}
          if (previewImage) break;
        }}
      }}
    }}
    const indexElements = () => {{
      document.querySelectorAll('[data-mudu-id]').forEach(el => el.removeAttribute('data-mudu-id'));
      const candidates = document.querySelectorAll(
        'a[href], button, input:not([type="hidden"]), textarea, select, [role="button"], [role="link"], [role="tab"]'
      );
      const list = [];
      let nextId = 1;
      for (const el of candidates) {{
        if (nextId > 60) break;
        if (typeof el.checkVisibility === 'function' && !el.checkVisibility({{ checkOpacity: true, checkVisibilityCSS: true }})) continue;
        const r = el.getBoundingClientRect();
        if (r.width < 10 || r.height < 10) continue;
        if (r.bottom < 0 || r.top > window.innerHeight + 120) continue;
        const tag = el.tagName.toLowerCase();
        const role = el.getAttribute('role') || '';
        const label = clean(el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('title') || '');
        if (!label && tag !== 'input' && tag !== 'textarea' && tag !== 'select') continue;
        const id = nextId++;
        el.setAttribute('data-mudu-id', String(id));
        list.push({{ id, tag, role, text: label.slice(0, 80), href: tag === 'a' ? (el.href || '').slice(0, 180) : '' }});
      }}
      return list;
    }};
    const elements = indexElements();
    const listCandidates = distillListCandidates(clean);
    const cards = extractStructuredCards(selector, listCandidates, clean, 120);
    const apiTaps = Array.isArray(window.__muduNetTaps) ? window.__muduNetTaps.slice(0, 20) : [];
    const pagination = detectPagination(clean);
    try {{
      const saved = JSON.parse(sessionStorage.getItem('__mudu_agent_cursor_state') || 'null');
      if (saved && saved.label && !document.getElementById('__mudu_agent_cursor')) {{
        {cursor_lib}
        let targetEl = null;
        if (saved.selector) {{
          try {{ targetEl = document.querySelector(saved.selector); }} catch {{}}
        }}
        showAgentCursor(targetEl, saved.label, saved.selector || '');
      }}
    }} catch {{}}
    send({{
      url: location.href,
      title: document.title || '',
      text,
      links,
      elements,
      cards,
      apiTaps,
      listCandidates,
      pagination,
      actionInfo: null,
      previewImage: previewImage || null,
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
}})();"##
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
    let cursor_lib = cursor_overlay_js_lib();
    let geefox_lib = geefox_extract_js_lib();
    format!(
        r##"(() => {{
  const requestId = {req_json};
  const action = {act_json};
  const selector = {sel_json};
  const value = {val_json};
  const extractSelector = {ext_json};
  const waitMs = {wait_ms};
  const maxText = {MAX_TEXT_CHARS};
  const maxLinks = {MAX_LINKS};
  {geefox_lib}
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
    const indexElements = () => {{
      document.querySelectorAll('[data-mudu-id]').forEach(el => el.removeAttribute('data-mudu-id'));
      const candidates = document.querySelectorAll(
        'a[href], button, input:not([type="hidden"]), textarea, select, [role="button"], [role="link"], [role="tab"]'
      );
      const list = [];
      let nextId = 1;
      for (const el of candidates) {{
        if (nextId > 60) break;
        if (typeof el.checkVisibility === 'function' && !el.checkVisibility({{ checkOpacity: true, checkVisibilityCSS: true }})) continue;
        const r = el.getBoundingClientRect();
        if (r.width < 10 || r.height < 10) continue;
        if (r.bottom < 0 || r.top > window.innerHeight + 120) continue;
        const tag = el.tagName.toLowerCase();
        const role = el.getAttribute('role') || '';
        const label = clean(el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('title') || '');
        if (!label && tag !== 'input' && tag !== 'textarea' && tag !== 'select') continue;
        const id = nextId++;
        el.setAttribute('data-mudu-id', String(id));
        list.push({{ id, tag, role, text: label.slice(0, 80), href: tag === 'a' ? (el.href || '').slice(0, 180) : '' }});
      }}
      return list;
    }};
    const elements = indexElements();
    const listCandidates = distillListCandidates(clean);
    const cards = extractStructuredCards(sel, listCandidates, clean, 120);
    const apiTaps = Array.isArray(window.__muduNetTaps) ? window.__muduNetTaps.slice(0, 20) : [];
    const pagination = detectPagination(clean);
    send({{ url: location.href, title: document.title || '', text, links, elements, cards, apiTaps, listCandidates, pagination, actionInfo, error }});
  }};
  {cursor_lib}
  try {{
    let info = '';
    if (action === 'click') {{
      const el = selector ? document.querySelector(selector) : null;
      if (!el) return collect(null, '未找到可点击元素: ' + selector);
      el.scrollIntoView({{ block: 'center', behavior: 'smooth' }});
      showAgentCursor(el, 'click · ' + ((el.innerText || selector || '').trim().slice(0, 18)), selector || '');
      setTimeout(() => {{
        el.click();
      }}, 180);
      info = '已点击 ' + selector;
    }} else if (action === 'fill') {{
      const el = selector ? document.querySelector(selector) : null;
      if (!el) return collect(null, '未找到输入框元素: ' + selector);
      el.scrollIntoView({{ block: 'center', behavior: 'smooth' }});
      showAgentCursor(el, 'fill · ' + String(value || '').slice(0, 16), selector || '');
      el.focus();
      el.value = value ?? '';
      el.dispatchEvent(new Event('input', {{ bubbles: true }}));
      el.dispatchEvent(new Event('change', {{ bubbles: true }}));
      info = '已输入内容到 ' + selector;
    }} else if (action === 'scroll') {{
      const dy = Number(value);
      const target = (Number.isFinite(dy) && dy !== 0) ? dy : Math.max(400, document.body.scrollHeight - window.scrollY);
      // Humanized segmented scroll (inspired by GeeFox humanize.py)
      const steps = Math.max(3, Math.min(7, Math.round(Math.abs(target) / 260)));
      const chunk = target / steps;
      let done = 0;
      const stepScroll = () => {{
        if (done >= steps) return;
        const jitter = 0.8 + Math.random() * 0.4;
        const delta = Math.round(chunk * jitter);
        window.scrollBy({{ top: delta, behavior: 'smooth' }});
        done++;
        if (done < steps) setTimeout(stepScroll, 95 + Math.round(Math.random() * 140));
      }};
      stepScroll();
      info = '已拟人分段滚动约 ' + Math.round(target) + 'px（' + steps + ' 段）';
    }} else {{
      info = '已查询当前页面 DOM';
    }}
    setTimeout(() => {{
      if (window.__muduCursorState) renderCursorState();
      collect(info, null);
    }}, Math.max(waitMs, 350));
  }} catch (err) {{
    collect(null, String(err && err.message ? err.message : err));
  }}
}})();"##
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
    let target_str = target.to_string();
    emit_activity(app, "navigating", &target_str, "", "正在打开目标网页…");
    let (webview, load_rx) = match ensure_worker_webview(app, state, target) {
        Ok(pair) => pair,
        Err(err) => {
            emit_activity(app, "error", &target_str, "", &err);
            return Err(err);
        }
    };

    let _ = tokio::time::timeout(Duration::from_secs(20), load_rx).await;
    emit_activity(app, "extracting", &target_str, "", "页面加载完成，正在读取内容…");
    let settle_ms = wait_ms.unwrap_or(1200).clamp(200, 8000);
    tokio::time::sleep(Duration::from_millis(settle_ms)).await;

    let request_id = next_request_id();
    let mode = extract_mode.unwrap_or("readable");
    let script = build_extract_script(&request_id, selector, mode);
    match await_dom_callback(state, &webview, &script, request_id, Duration::from_secs(10)).await {
        Ok(res) => {
            let summary = format!("已读取 {} 字 · {} 条链接", res.text.chars().count(), res.links.len());
            emit_activity(app, "done", &res.url, &res.title, &summary);
            Ok(res)
        }
        Err(err) => {
            emit_activity(app, "error", &target_str, "", &err);
            Err(err)
        }
    }
}

pub fn set_worker_preview(
    app: &AppHandle,
    state: &DomAgentState,
    visible: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    url: Option<&str>,
) -> Result<(), String> {
    if let Ok(mut g) = state.preview_visible.lock() {
        *g = visible;
    }
    let safe_w = width.max(120.0);
    let safe_h = height.max(120.0);
    if visible {
        if let Ok(mut r) = state.last_preview_rect.lock() {
            *r = Some((x, y, safe_w, safe_h));
        }
    }

    let Some(existing) = app.get_webview(WORKER_LABEL) else {
        // Worker webview is created lazily by fetch_webpage; it will pick up last_preview_rect.
        return Ok(());
    };

    if !visible {
        let _ = existing.hide();
        return Ok(());
    }

    // Only navigate when explicitly requested AND no fetch/interact op is actively running.
    if let Some(raw) = url.map(str::trim).filter(|s| !s.is_empty()) {
        if state.op_lock.try_lock().is_ok() {
            let target = network::validated_navigation_url(raw)?;
            let same = existing
                .url()
                .ok()
                .map(|cur| cur.as_str() == target.as_str())
                .unwrap_or(false);
            if !same {
                let _ = existing.navigate(target);
            }
        }
    }

    let _ = existing.set_position(LogicalPosition::new(x, y));
    let _ = existing.set_size(LogicalSize::new(safe_w, safe_h));
    let _ = existing.show();
    if let Ok(guard) = state.last_cursor.lock() {
        if let Some(cur) = guard.as_ref() {
            let current_origin = existing
                .url()
                .ok()
                .map(|u| u.origin().ascii_serialization())
                .unwrap_or_default();
            if cur.origin.is_empty() || cur.origin == current_origin {
                let script = build_restore_cursor_script(&cur.selector, &cur.label);
                let _ = existing.eval(&script);
            }
        }
    }
    Ok(())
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
    let action_detail = format!("正在执行页面操作：{action}");
    emit_activity(app, "interacting", "", "", &action_detail);
    let timeout = if action == "click" {
        Duration::from_millis(settle_ms + 4500)
    } else {
        Duration::from_millis(settle_ms + 8000)
    };

    // Register a load listener before clicking so full-page navigations recover cleanly instead of failing.
    let mut load_rx_opt = if action == "click" {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut slot) = state.pending_load.lock() {
            *slot = Some(tx);
        }
        Some(rx)
    } else {
        None
    };

    let primary = await_dom_callback(state, &webview, &script, request_id, timeout).await;
    let navigated = load_rx_opt
        .as_mut()
        .map(|rx| rx.try_recv().is_ok())
        .unwrap_or(false);
    if let Ok(mut slot) = state.pending_load.lock() {
        *slot = None;
    }

    let final_res = if action == "click" && (primary.is_err() || navigated) {
        emit_activity(app, "extracting", "", "", "页面已跳转，正在读取新页面…");
        tokio::time::sleep(Duration::from_millis(settle_ms.clamp(400, 1500))).await;
        let recovery_id = next_request_id();
        let extract_script = build_extract_script(&recovery_id, extract_selector, "readable");
        match await_dom_callback(state, &webview, &extract_script, recovery_id, Duration::from_secs(10)).await {
            Ok(mut data) => {
                if data.action_info.is_none() {
                    data.action_info = Some("已点击并跳转至新页面".to_owned());
                }
                Ok(data)
            }
            Err(rec_err) => primary.or(Err(rec_err)),
        }
    } else {
        primary
    };

    match final_res {
        Ok(res) => {
            if matches!(action, "click" | "fill") {
                if let Some(sel) = selector.map(str::trim).filter(|s| !s.is_empty()) {
                    let label_text = if action == "fill" {
                        let preview: String = value.unwrap_or("").chars().take(16).collect();
                        format!("fill · {preview}")
                    } else {
                        let preview: String = sel.chars().take(18).collect();
                        format!("click · {preview}")
                    };
                    if let Ok(mut guard) = state.last_cursor.lock() {
                        *guard = Some(PersistedCursor {
                            origin: origin_of(&res.url),
                            selector: sel.to_owned(),
                            label: label_text,
                        });
                    }
                }
            }
            let detail = res
                .action_info
                .clone()
                .unwrap_or_else(|| format!("已完成 {action}"));
            emit_activity(app, "done", &res.url, &res.title, &detail);
            Ok(res)
        }
        Err(err) => {
            emit_activity(app, "error", "", "", &err);
            Err(err)
        }
    }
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
        r##"(() => {{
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
}})();"##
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
