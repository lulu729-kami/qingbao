"""Persistent Playwright + Browser-Use style browser agent sidecar for mudu.

Communicates via JSON Lines over stdin/stdout so Chromium stays alive across
multi-step agent calls. Tags visible interactive elements with numbered badges
(Set-of-Marks) and returns a live JPEG screenshot + readable text + element map
after every action.
"""

from __future__ import annotations

import base64
import json
import sys
import traceback
from typing import Any

MAX_TEXT_CHARS = 10000
MAX_ELEMENTS = 80
MAX_LINKS = 40

INDEX_ELEMENTS_JS = r"""(maxElements) => {
  document.querySelectorAll('[data-mudu-id]').forEach(el => el.removeAttribute('data-mudu-id'));
  document.querySelectorAll('.__mudu_som_badge').forEach(el => el.remove());

  const isVisible = (el) => {
    const rect = el.getBoundingClientRect();
    if (rect.width < 8 || rect.height < 8) return false;
    if (rect.bottom < 0 || rect.top > window.innerHeight + 60) return false;
    const style = window.getComputedStyle(el);
    if (style.display === 'none' || style.visibility === 'hidden' || parseFloat(style.opacity || '1') < 0.05) return false;
    return true;
  };

  const candidates = document.querySelectorAll(
    'a[href], button, input:not([type="hidden"]), textarea, select, [role="button"], [role="link"], [role="tab"], [tabindex="0"]'
  );

  const elements = [];
  const overlay = document.createElement('div');
  overlay.className = '__mudu_som_badge';
  overlay.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483647;';

  let nextId = 1;
  for (const el of candidates) {
    if (nextId > maxElements) break;
    if (!isVisible(el)) continue;
    const rect = el.getBoundingClientRect();
    const tag = el.tagName.toLowerCase();
    const role = el.getAttribute('role') || '';
    const inputType = tag === 'input' ? (el.getAttribute('type') || 'text') : '';
    const label = (
      el.innerText ||
      el.getAttribute('aria-label') ||
      el.getAttribute('placeholder') ||
      el.getAttribute('title') ||
      el.getAttribute('value') ||
      ''
    ).replace(/\s+/g, ' ').trim().slice(0, 80);
    const href = tag === 'a' ? (el.href || '').slice(0, 200) : '';
    if (!label && tag !== 'input' && tag !== 'textarea' && tag !== 'select') continue;

    const id = nextId++;
    el.setAttribute('data-mudu-id', String(id));
    elements.push({ id, tag, role, inputType, text: label, href });

    const badge = document.createElement('span');
    badge.textContent = String(id);
    badge.style.cssText = [
      'position:fixed',
      `left:${Math.max(2, Math.round(rect.left - 4))}px`,
      `top:${Math.max(2, Math.round(rect.top - 4))}px`,
      'padding:0 4px',
      'border-radius:4px',
      'background:#10b981',
      'color:#fff',
      'font:700 10px/14px system-ui,sans-serif',
      'box-shadow:0 1px 3px rgba(0,0,0,.45)',
      'pointer-events:none',
    ].join(';');
    overlay.appendChild(badge);
  }

  document.documentElement.appendChild(overlay);
  return elements;
}"""

REMOVE_BADGES_JS = r"""() => {
  document.querySelectorAll('.__mudu_som_badge').forEach(el => el.remove());
}"""

EXTRACT_TEXT_AND_LINKS_JS = r"""({ maxText, maxLinks }) => {
  const clean = (s) => (s || '').replace(/\u00a0/g, ' ').replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
  const root = document.querySelector('main, article, [role="main"]') || document.body;
  const text = clean(root ? (root.innerText || root.textContent) : '').slice(0, maxText);
  const seen = new Set();
  const links = [];
  for (const a of document.querySelectorAll('a[href]')) {
    const href = a.href || '';
    if (!href || href.startsWith('javascript:') || href.startsWith('mailto:') || seen.has(href)) continue;
    const label = clean(a.innerText || a.textContent || a.getAttribute('aria-label') || '');
    if (!label) continue;
    seen.add(href);
    links.push({ text: label.slice(0, 120), href });
    if (links.length >= maxLinks) break;
  }
  return { url: location.href, title: document.title || '', text, links };
}"""


def emit_event(payload: dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


class BrowserSession:
    def __init__(self) -> None:
        self._pw = None
        self._browser = None
        self._context = None
        self._page = None
        self._cdp = None
        self._last_frame_ts = 0.0

    def _start_screencast(self) -> None:
        if self._page is None or self._context is None:
            return
        try:
            import time

            cdp = self._context.new_cdp_session(self._page)

            def on_frame(params: dict[str, Any]) -> None:
                try:
                    sid = params.get("sessionId")
                    if sid is not None:
                        cdp.send("Page.screencastFrameAck", {"sessionId": sid})
                    now = time.monotonic()
                    if now - self._last_frame_ts < 0.08:
                        return
                    data = params.get("data")
                    if not data:
                        return
                    self._last_frame_ts = now
                    emit_event({
                        "event": "activity",
                        "phase": "frame",
                        "url": self._page.url if self._page else "",
                        "title": "",
                        "detail": "",
                        "screenshot": "data:image/jpeg;base64," + data,
                    })
                except Exception:
                    pass

            cdp.on("Page.screencastFrame", on_frame)
            cdp.send(
                "Page.startScreencast",
                {
                    "format": "jpeg",
                    "quality": 48,
                    "maxWidth": 1024,
                    "maxHeight": 640,
                    "everyNthFrame": 1,
                },
            )
            self._cdp = cdp
        except Exception:
            self._cdp = None

    def ensure_page(self):
        if self._page is not None and not self._page.is_closed():
            return self._page
        from playwright.sync_api import sync_playwright

        if self._pw is None:
            self._pw = sync_playwright().start()

        launch_errors: list[str] = []
        for kwargs in (
            {"headless": True, "channel": "msedge"},
            {"headless": True, "channel": "chrome"},
            {"headless": True},
        ):
            try:
                self._browser = self._pw.chromium.launch(
                    args=["--disable-blink-features=AutomationControlled"],
                    **kwargs,
                )
                break
            except Exception as exc:
                launch_errors.append(f"{kwargs}: {exc}")

        if self._browser is None:
            raise RuntimeError("无法启动 Chromium/Edge 浏览器：" + " | ".join(launch_errors))

        self._context = self._browser.new_context(
            viewport={"width": 1120, "height": 680},
            device_scale_factor=1,
            locale="zh-CN",
            user_agent=(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
                "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
            ),
        )
        self._page = self._context.new_page()
        self._page.set_default_timeout(15000)
        self._start_screencast()
        return self._page

    def _get_element_cursor(self, target_selector: str, action: str, label: str = "") -> dict[str, Any] | None:
        page = self.ensure_page()
        try:
            info = page.evaluate(
                """(sel) => {
                  const el = document.querySelector(sel);
                  if (!el) return null;
                  const r = el.getBoundingClientRect();
                  const vw = window.innerWidth || 1120;
                  const vh = window.innerHeight || 680;
                  const text = (el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.tagName || '').replace(/\\s+/g, ' ').trim().slice(0, 32);
                  return {
                    leftPct: Math.max(0, Math.min(100, (r.left / vw) * 100)),
                    topPct: Math.max(0, Math.min(100, (r.top / vh) * 100)),
                    widthPct: Math.max(1.5, Math.min(100, (r.width / vw) * 100)),
                    heightPct: Math.max(1.8, Math.min(100, (r.height / vh) * 100)),
                    xPct: Math.max(2, Math.min(98, ((r.left + r.width * 0.5) / vw) * 100)),
                    yPct: Math.max(2, Math.min(98, ((r.top + r.height * 0.5) / vh) * 100)),
                    text
                  };
                }""",
                target_selector,
            )
            if not info:
                return None
            return {
                "xPct": round(info["xPct"], 2),
                "yPct": round(info["yPct"], 2),
                "box": {
                    "leftPct": round(info["leftPct"], 2),
                    "topPct": round(info["topPct"], 2),
                    "widthPct": round(info["widthPct"], 2),
                    "heightPct": round(info["heightPct"], 2),
                },
                "label": (label or info.get("text") or "").strip()[:36],
                "action": action,
            }
        except Exception:
            return None

    def capture_state(self, action_info: str | None = None, cursor: dict[str, Any] | None = None) -> dict[str, Any]:
        page = self.ensure_page()
        elements = page.evaluate(INDEX_ELEMENTS_JS, MAX_ELEMENTS)
        screenshot_bytes = page.screenshot(type="jpeg", quality=55, animations="disabled")
        page.evaluate(REMOVE_BADGES_JS)
        data = page.evaluate(
            EXTRACT_TEXT_AND_LINKS_JS,
            {"maxText": MAX_TEXT_CHARS, "maxLinks": MAX_LINKS},
        )
        data_url = "data:image/jpeg;base64," + base64.b64encode(screenshot_bytes).decode("ascii")
        return {
            "url": data["url"],
            "title": data["title"],
            "text": data["text"],
            "links": data["links"],
            "elements": elements,
            "screenshot": data_url,
            "cursor": cursor,
            "actionInfo": action_info,
            "error": None,
        }

    def close(self) -> None:
        try:
            if self._cdp is not None:
                self._cdp.send("Page.stopScreencast")
        except Exception:
            pass
        self._cdp = None
        try:
            if self._context is not None:
                self._context.close()
        except Exception:
            pass
        try:
            if self._browser is not None:
                self._browser.close()
        except Exception:
            pass
        try:
            if self._pw is not None:
                self._pw.stop()
        except Exception:
            pass
        self._page = None
        self._context = None
        self._browser = None
        self._pw = None

    def handle(self, req: dict[str, Any]) -> dict[str, Any]:
        action = str(req.get("action") or "").strip().lower()
        req_id = req.get("id")
        if action == "close":
            self.close()
            return {"id": req_id, "ok": True, "result": {"closed": True}}

        page = self.ensure_page()
        wait_ms = int(req.get("waitMs") or 800)
        wait_ms = max(100, min(8000, wait_ms))

        if action in ("goto", "navigate", "open"):
            url = str(req.get("url") or "").strip()
            if not url:
                return {"id": req_id, "ok": False, "error": "缺少目标网址 url"}
            emit_event({"event": "activity", "phase": "navigating", "url": url, "title": "", "detail": "Playwright 正在打开网页…"})
            page.goto(url, wait_until="domcontentloaded", timeout=25000)
            page.wait_for_timeout(wait_ms)
            res = self.capture_state(f"打开：{page.url}")
            return {"id": req_id, "ok": True, "result": res}

        if action == "click":
            elem_id = req.get("elementId")
            selector = str(req.get("selector") or "").strip()
            target = f'[data-mudu-id="{int(elem_id)}"]' if elem_id is not None else selector
            if not target:
                return {"id": req_id, "ok": False, "error": "请提供 elementId 或 selector"}
            cursor = self._get_element_cursor(target, "click", f"[{elem_id}]" if elem_id is not None else "")
            emit_event({
                "event": "activity",
                "phase": "interacting",
                "url": page.url,
                "title": page.title(),
                "detail": f"正在点击元素 [{elem_id}]" if elem_id is not None else f"正在点击 {selector}",
                "cursor": cursor,
            })
            loc = page.locator(target).first
            loc.click(timeout=10000)
            page.wait_for_timeout(wait_ms)
            res = self.capture_state(f"已点击：[{elem_id}]" if elem_id is not None else f"已点击：{selector}", cursor=cursor)
            return {"id": req_id, "ok": True, "result": res}

        if action in ("fill", "type", "input"):
            elem_id = req.get("elementId")
            selector = str(req.get("selector") or "").strip()
            value = str(req.get("value") or "")
            submit = bool(req.get("submit"))
            target = f'[data-mudu-id="{int(elem_id)}"]' if elem_id is not None else selector
            if not target:
                return {"id": req_id, "ok": False, "error": "请提供 elementId 或 selector"}
            cursor = self._get_element_cursor(target, "fill", f"[{elem_id}] {value[:18]}" if elem_id is not None else value[:18])
            emit_event({
                "event": "activity",
                "phase": "interacting",
                "url": page.url,
                "title": page.title(),
                "detail": f"正在向 [{elem_id or selector}] 输入：{value[:24]}",
                "cursor": cursor,
            })
            loc = page.locator(target).first
            loc.fill(value, timeout=10000)
            if submit:
                loc.press("Enter")
                page.wait_for_timeout(max(wait_ms, 900))
            else:
                page.wait_for_timeout(250)
            res = self.capture_state(f"已输入：{value[:40]}" + (" 并回车" if submit else ""), cursor=cursor)
            return {"id": req_id, "ok": True, "result": res}

        if action == "press":
            key = str(req.get("key") or "Enter").strip()
            page.keyboard.press(key)
            page.wait_for_timeout(wait_ms)
            res = self.capture_state(f"已按键：{key}")
            return {"id": req_id, "ok": True, "result": res}

        if action == "scroll":
            direction = str(req.get("direction") or req.get("value") or "down").strip().lower()
            amount = int(req.get("amount") or 650)
            if direction == "top":
                page.evaluate("window.scrollTo(0, 0)")
                desc = "已滚动到顶部"
            elif direction == "bottom":
                page.evaluate("window.scrollTo(0, document.body.scrollHeight)")
                desc = "已滚动到底部"
            elif direction == "up":
                page.evaluate(f"window.scrollBy(0, -{abs(amount)})")
                desc = f"已向上滚动 {abs(amount)}px"
            else:
                page.evaluate(f"window.scrollBy(0, {abs(amount)})")
                desc = f"已向下滚动 {abs(amount)}px"
            page.wait_for_timeout(max(300, min(wait_ms, 1500)))
            res = self.capture_state(desc)
            return {"id": req_id, "ok": True, "result": res}

        if action == "back":
            page.go_back(wait_until="domcontentloaded", timeout=15000)
            page.wait_for_timeout(wait_ms)
            res = self.capture_state("已返回上一页")
            return {"id": req_id, "ok": True, "result": res}

        if action in ("reload", "refresh"):
            page.reload(wait_until="domcontentloaded", timeout=20000)
            page.wait_for_timeout(wait_ms)
            res = self.capture_state("已刷新页面")
            return {"id": req_id, "ok": True, "result": res}

        if action == "snapshot":
            res = self.capture_state("已获取当前页面快照")
            return {"id": req_id, "ok": True, "result": res}

        return {"id": req_id, "ok": False, "error": f"不支持的操作：{action}"}


def main() -> None:
    session = BrowserSession()
    try:
        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            try:
                req = json.loads(line)
            except Exception as exc:
                emit_event({"id": None, "ok": False, "error": f"无效 JSON：{exc}"})
                continue
            try:
                resp = session.handle(req)
                emit_event(resp)
            except Exception as exc:
                emit_event({
                    "id": req.get("id"),
                    "ok": False,
                    "error": f"{exc}",
                    "trace": traceback.format_exc()[-400:],
                })
    finally:
        session.close()


if __name__ == "__main__":
    main()
