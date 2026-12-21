(() => {
  // WebView2 also injects initialization scripts into subframes.
  if (window.top !== window || window.__muduTranslation) return;

  const CLASS_NAME = "mudu-embedded-translation";
  const BLOCKS = "p, li, h1, h2, h3, h4, h5, h6, blockquote, td, th, figcaption, dd, dt, summary";
  const SKIP = `script, style, pre, code, kbd, samp, textarea, input, select, button, nav, header, footer, svg, iframe, [contenteditable], .${CLASS_NAME}`;
  const encoder = new TextEncoder();
  let state = "off";
  let generation = 0;
  let locationKey = location.origin + location.pathname + location.search;

  function invoke(command, args) {
    const bridge = window.__TAURI_INTERNALS__;
    if (!bridge?.invoke) return Promise.reject(new Error("网页翻译连接尚未就绪，请重新打开页面。"));
    return bridge.invoke(command, args);
  }

  function report(next, message = null) {
    state = next;
    invoke("report_embedded_translation", { state: next, message }).catch(() => {});
  }

  function errorText(error) {
    if (typeof error === "string") return error;
    return error?.message || "网页翻译失败，请检查网络或系统代理后重试。";
  }

  // Preserve the visible original paragraph as translations are inserted or
  // removed above it. No focus(), scrollIntoView(), or page reload is needed.
  function mutatePreservingScroll(change) {
    let anchor = document.elementFromPoint(innerWidth / 2, Math.min(80, innerHeight / 3));
    const translation = anchor?.closest(`.${CLASS_NAME}`);
    if (translation) anchor = translation.previousElementSibling;
    const top = anchor?.getBoundingClientRect().top;
    const root = document.documentElement;
    const previous = root.style.overflowAnchor;
    root.style.overflowAnchor = "none";
    change();
    if (anchor?.isConnected && top !== undefined) {
      const delta = anchor.getBoundingClientRect().top - top;
      if (delta) window.scrollBy({ top: delta, behavior: "instant" });
    }
    root.style.overflowAnchor = previous;
  }

  function reset(message = null) {
    generation += 1;
    mutatePreservingScroll(() => {
      document.querySelectorAll(`.${CLASS_NAME}`).forEach((node) => node.remove());
    });
    report("off", message);
  }

  function visible(element) {
    if (!element.getClientRects().length || element.closest("[hidden], [aria-hidden='true']")) return false;
    const style = getComputedStyle(element);
    return style.visibility !== "hidden" && style.display !== "none";
  }

  function collect() {
    // README prose is substantially more useful than a repository's file
    // navigation. Other sites use their article/main region when available.
    const selectors = ["#readme .markdown-body", "article.markdown-body", ".markdown-body", "main", "[role='main']", "main article", "article"];
    const root = selectors.map((selector) => [...document.querySelectorAll(selector)].find((node) => visible(node) && node.textContent.trim().length > 20)).find(Boolean) || document.body;
    if (!root) return [];
    const candidates = [...(root.matches(BLOCKS) ? [root] : []), ...root.querySelectorAll(BLOCKS)];
    const paragraphs = [];
    for (const node of candidates) {
      if (node.closest(SKIP) || node.querySelector(BLOCKS) || !visible(node)) continue;
      const text = node.textContent.replace(/\s+/g, " ").trim();
      const letters = text.match(/\p{L}/gu) || [];
      const chinese = text.match(/[\u4e00-\u9fff]/g) || [];
      if (letters.length < 2 || chinese.length / letters.length >= 0.6) continue;
      paragraphs.push({ node, text, parts: [], completed: 0, failed: false });
      if (paragraphs.length >= 500) break;
    }
    return paragraphs;
  }

  function escapeText(text) {
    return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function batchesFor(paragraphs) {
    const batches = [];
    let batch = [];
    let bytes = 0;
    for (const paragraph of paragraphs) {
      // Chunk long paragraphs on Unicode characters. Even HTML-escaped input
      // remains below the native command's per-fragment and request limits.
      const characters = Array.from(paragraph.text);
      for (let start = 0; start < characters.length; start += 1000) {
        const fragment = escapeText(characters.slice(start, start + 1000).join(""));
        const cost = encoder.encode(fragment).length;
        if (batch.length && (batch.length === 4 || bytes + cost > 24 * 1024)) {
          batches.push(batch);
          batch = [];
          bytes = 0;
        }
        const position = paragraph.parts.length;
        paragraph.parts.push(null);
        batch.push({ paragraph, position, fragment });
        bytes += cost;
      }
    }
    if (batch.length) batches.push(batch);
    return batches;
  }

  function insert(paragraph) {
    if (!paragraph.node.isConnected || paragraph.failed) return false;
    const translated = document.createElement("div");
    translated.className = CLASS_NAME;
    // Extract plain text from translated HTML instead of injecting markup
    // returned by the network into a remote page's existing DOM.
    translated.textContent = paragraph.parts.map((html) => new DOMParser().parseFromString(html, "text/html").body.textContent).join("");
    if (!translated.textContent.trim()) return false;
    translated.lang = "zh-CN";
    translated.style.cssText = "display:block!important;color:#45b989!important;font-size:0.95em!important;line-height:1.8!important;margin:0.45em 0 1em!important;white-space:normal!important;overflow-wrap:anywhere!important;font-weight:400!important;";
    mutatePreservingScroll(() => paragraph.node.after(translated));
    return true;
  }

  async function toggle(silent = false) {
    if (state !== "off") {
      reset();
      return;
    }
    const paragraphs = collect();
    if (!paragraphs.length) {
      if (!silent) report("off", "没有检测到需要翻译的外文段落。");
      return;
    }
    const token = ++generation;
    const page = locationKey;
    const current = () => token === generation && page === location.origin + location.pathname + location.search;
    report("loading");
    const batches = batchesFor(paragraphs);
    let index = 0;
    let inserted = 0;
    let firstError = "";
    await Promise.all(Array.from({ length: Math.min(3, batches.length) }, async () => {
      while (current() && index < batches.length) {
        const batch = batches[index++];
        try {
          let result = await invoke("translate_html", { texts: batch.map((item) => item.fragment) });
          if (!current()) return;
          if (!Array.isArray(result) || result.length !== batch.length) {
            result = [];
            for (const item of batch) {
              if (!current()) return;
              const single = await invoke("translate_html", { texts: [item.fragment] });
              if (!Array.isArray(single) || single.length !== 1) throw new Error("翻译结果无法对齐，请稍后重试。");
              result.push(single[0]);
            }
          }
          if (!current()) return;
          batch.forEach((item, position) => {
            if (typeof result[position] !== "string" || !result[position].trim()) throw new Error("翻译服务返回了空内容，请稍后重试。");
            item.paragraph.parts[item.position] = result[position];
            item.paragraph.completed += 1;
            if (item.paragraph.completed === item.paragraph.parts.length && insert(item.paragraph)) inserted += 1;
          });
        } catch (error) {
          batch.forEach((item) => { item.paragraph.failed = true; });
          if (!firstError) firstError = errorText(error).slice(0, 400);
        }
      }
    }));
    if (!current()) return;
    if (!inserted) report("off", silent ? null : (firstError || "没有可显示的译文，请等待页面加载后重试。"));
    else report("on", firstError ? `部分段落翻译失败：${firstError}` : null);
  }

  function safeToggle() {
    return toggle(false).catch((error) => report("off", errorText(error).slice(0, 400)));
  }

  let autoTimer = 0;
  function scheduleAutoTranslate() {
    if (window !== window.top) return;
    clearTimeout(autoTimer);
    autoTimer = setTimeout(() => {
      if (state !== "off") return;
      const paragraphs = collect();
      const hasEnglish = paragraphs.some((p) => {
        const txt = p.node.textContent || "";
        return (txt.match(/[A-Za-z]+/g) || []).length >= 3;
      });
      if (hasEnglish) {
        toggle(true).catch(() => report("off"));
      }
    }, 350);
  }
  if (window === window.top) {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", scheduleAutoTranslate, { once: true });
    } else {
      scheduleAutoTranslate();
    }
    window.addEventListener("load", scheduleAutoTranslate, { once: true });
  }
  Object.defineProperty(window, "__muduTranslation", { value: Object.freeze({ toggle: safeToggle }), configurable: false });
  window.addEventListener("keydown", (event) => {
    if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.repeat || event.code !== "KeyE" || event.getModifierState("AltGraph")) return;
    if (event.composedPath().some((node) => node instanceof HTMLElement && (node.isContentEditable || node.matches("input, textarea, select")))) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    safeToggle();
  }, true);

  function navigationChanged() {
    const next = location.origin + location.pathname + location.search;
    if (next === locationKey) return;
    locationKey = next;
    reset();
    scheduleAutoTranslate();
  }
  for (const method of ["pushState", "replaceState"]) {
    const original = history[method];
    history[method] = function (...args) {
      const result = Reflect.apply(original, this, args);
      navigationChanged();
      return result;
    };
  }
  window.addEventListener("popstate", navigationChanged);
  window.addEventListener("pagehide", () => { generation += 1; });
  window.addEventListener("pageshow", (event) => {
    if (event.persisted) reset();
  });
  report("off");
})();
