/**
 * @typedef {{
 *   title: string,
 *   summary: string,
 *   source?: string,
 *   url?: string,
 *   tag?: string,
 *   coverUrl?: string,
 *   mediaUrl?: string,
 *   bvid?: string,
 *   videoUrl?: string,
 *   consensusLabel?: string,
 *   consensusCount?: number
 * }} BriefingItem
 *
 * @typedef {{
 *   name: string,
 *   items: BriefingItem[]
 * }} BriefingSection
 *
 * @typedef {{
 *   title?: string,
 *   date?: string,
 *   overview?: string,
 *   highlights?: string[],
 *   sections: BriefingSection[]
 * }} BriefingData
 */

/**
 * 容错提取并解析大模型返回的简报 JSON。
 * @param {string} rawText
 * @returns {BriefingData | null}
 */
export function parseBriefingJson(rawText) {
  const text = String(rawText || "").trim();
  if (!text) return null;

  let candidate = text;
  const fenced = text.match(/```(?:json)?\s*([\s\S]*?)```/i);
  if (fenced && fenced[1]) {
    candidate = fenced[1].trim();
  }

  const firstBrace = candidate.indexOf("{");
  const lastBrace = candidate.lastIndexOf("}");
  if (firstBrace === -1 || lastBrace <= firstBrace) return null;
  candidate = candidate.slice(firstBrace, lastBrace + 1);

  try {
    const parsed = JSON.parse(candidate);
    if (!parsed || typeof parsed !== "object") return null;
    const sections = Array.isArray(parsed.sections)
      ? parsed.sections
          .filter((sec) => sec && typeof sec === "object" && Array.isArray(sec.items))
          .map((sec) => ({
            name: String(sec.name || "精选动态").trim(),
            items: sec.items
              .filter((it) => it && typeof it === "object" && (it.title || it.summary))
              .map((it) => ({
                title: String(it.title || "").trim(),
                summary: String(it.summary || "").trim(),
                source: String(it.source || "").trim(),
                url: sanitizeHttpUrl(it.url),
                tag: String(it.tag || "").trim(),
                coverUrl: sanitizeHttpUrl(it.coverUrl),
                mediaUrl: sanitizeHttpUrl(it.mediaUrl),
                bvid: typeof it.bvid === "string" ? it.bvid.trim() : "",
                videoUrl: sanitizeHttpUrl(it.videoUrl),
                consensusLabel: typeof it.consensusLabel === "string" ? it.consensusLabel.trim() : "",
                consensusCount: Number(it.consensusCount) || 0,
              })),
          }))
          .filter((sec) => sec.items.length > 0)
      : [];

    if (sections.length === 0 && !parsed.overview) return null;

    const highlights = Array.isArray(parsed.highlights)
      ? parsed.highlights.map((h) => String(h || "").trim()).filter(Boolean)
      : [];

    return {
      title: String(parsed.title || "").trim(),
      date: String(parsed.date || "").trim(),
      overview: String(parsed.overview || "").trim(),
      highlights,
      sections,
    };
  } catch {
    return null;
  }
}

/**
 * 将解析后的简报条目与原始订阅文档关联，自动补全真实的封面图、视频链接、B站 BV 号及多源共振标记。
 * @param {BriefingData} data
 * @param {Array<Record<string, any>>} docs
 * @returns {BriefingData}
 */
export function enrichBriefingWithMedia(data, docs) {
  if (!data || !Array.isArray(data.sections) || !Array.isArray(docs) || docs.length === 0) {
    return data;
  }
  const byUrl = new Map();
  for (const d of docs) {
    const u = sanitizeHttpUrl(d?.url);
    if (u && !byUrl.has(u)) byUrl.set(u, d);
  }
  const extractBvid = (text) => {
    const m = String(text || "").match(/BV[0-9A-Za-z]{10}/);
    return m ? m[0] : "";
  };
  const findMatch = (item) => {
    const itemUrl = sanitizeHttpUrl(item.url);
    if (itemUrl && byUrl.has(itemUrl)) return byUrl.get(itemUrl);
    const t = String(item.title || "").toLowerCase().replace(/\s+/g, "");
    if (t.length >= 4) {
      return docs.find((d) => {
        const dt = String(d?.title || "").toLowerCase().replace(/\s+/g, "");
        return dt && (dt.includes(t.slice(0, 12)) || t.includes(dt.slice(0, 12)));
      }) || null;
    }
    return null;
  };
  return {
    ...data,
    sections: data.sections.map((sec) => ({
      ...sec,
      items: sec.items.map((item) => {
        const matched = findMatch(item);
        if (!matched) return item;
        const coverUrl = sanitizeHttpUrl(item.coverUrl || matched.coverUrl);
        const mediaUrl = sanitizeHttpUrl(item.mediaUrl || matched.mediaUrl);
        const isVideoFile = /\.(mp4|webm|mov)(\?|$)/i.test(mediaUrl);
        const videoUrl = sanitizeHttpUrl(item.videoUrl || (isVideoFile ? mediaUrl : ""));
        const bvid = item.bvid || matched.bvid || extractBvid(matched.url) || extractBvid(matched.contentExcerpt || matched.summary);
        const consensusLabel = item.consensusLabel || matched.consensusLabel || "";
        const consensusCount = item.consensusCount || Number(matched.consensusCount) || 0;
        return {
          ...item,
          url: item.url || sanitizeHttpUrl(matched.url),
          coverUrl,
          mediaUrl,
          videoUrl,
          bvid,
          consensusLabel,
          consensusCount,
        };
      }),
    })),
  };
}

/**
 * 仅允许 http/https 链接，防止 XSS。
 * @param {unknown} rawUrl
 * @returns {string}
 */
export function sanitizeHttpUrl(rawUrl) {
  const s = String(rawUrl || "").trim();
  if (!s) return "";
  try {
    const u = new URL(s);
    if (u.protocol === "http:" || u.protocol === "https:") {
      return u.href;
    }
  } catch {
    // ignore invalid url
  }
  return "";
}

/**
 * 转义 HTML 字符。
 * @param {unknown} value
 * @returns {string}
 */
function esc(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/**
 * 统计简报中的总条目数与来源集合。
 * @param {BriefingData} data
 */
export function getBriefingStats(data) {
  let itemCount = 0;
  const sources = new Set();
  for (const sec of data.sections || []) {
    for (const item of sec.items || []) {
      itemCount += 1;
      if (item.source) sources.add(item.source);
    }
  }
  return {
    sectionCount: (data.sections || []).length,
    itemCount,
    sourceCount: sources.size,
  };
}

/**
 * 生成可独立打开/保存的完整单页 HTML 简报。
 * @param {BriefingData} data
 * @param {{ category?: string, model?: string, matchedCount?: number }} [meta]
 * @returns {string}
 */
export function buildStandaloneBriefingHtml(data, meta = {}) {
  const stats = getBriefingStats(data);
  const title = data.title || `${meta.category || "订阅"} AI 简报`;
  const dateText = data.date || new Date().toISOString().slice(0, 10);

  const highlightsHtml =
    data.highlights && data.highlights.length > 0
      ? `<details class="highlights">
          <summary class="section-label">核心看点（${data.highlights.length} 条）</summary>
          <ul>${data.highlights.map((h) => `<li>${esc(h)}</li>`).join("")}</ul>
        </details>`
      : "";

  const sections = data.sections || [];
  const tabsHtml =
    sections.length > 0
      ? `<nav class="tabs" aria-label="主题板块切换">
          ${sections
            .map(
              (sec, idx) =>
                `<button type="button" class="tab${idx === 0 ? " active" : ""}" data-tab="${idx}">${esc(sec.name)} <span class="tab-count">${sec.items.length}</span></button>`,
            )
            .join("")}
        </nav>`
      : "";

  const sectionsHtml = sections
    .map(
      (sec, sIdx) => `<section class="board${sIdx === 0 ? " active" : ""}" data-panel="${sIdx}">
        <div class="board-head">
          <h2>${esc(sec.name)}</h2>
          <span class="board-count">共 ${sec.items.length} 条</span>
        </div>
        <div class="list">
          ${sec.items
            .map((item, idx) => {
              const titleHtml = item.url
                ? `<a href="${esc(item.url)}" target="_blank" rel="noopener noreferrer">${esc(item.title)}</a>`
                : esc(item.title);
              const tagHtml = item.tag ? `<span class="tag">${esc(item.tag)}</span>` : "";
              const consensusHtml =
                item.consensusCount && item.consensusCount >= 2 && item.consensusLabel
                  ? `<span class="tag">${esc(item.consensusLabel)}</span>`
                  : "";
              const mediaHtml = item.videoUrl
                ? `<div class="row-media"><video controls preload="metadata"${item.coverUrl ? ` poster="${esc(item.coverUrl)}"` : ""} src="${esc(item.videoUrl)}" style="width:100%;max-height:280px;border-radius:8px;background:#000"></video></div>`
                : item.coverUrl
                  ? `<div class="row-media"><img src="${esc(item.coverUrl)}" alt="" loading="lazy" style="width:100%;max-height:260px;object-fit:cover;border-radius:8px;display:block" /></div>`
                  : "";
              const bvidHtml = item.bvid
                ? `<a class="ext" href="https://www.bilibili.com/video/${esc(item.bvid)}" target="_blank" rel="noopener noreferrer">▶ B站视频 (${esc(item.bvid)})</a>`
                : "";
              const srcHtml = item.source ? `<span class="source">${esc(item.source)}</span>` : "";
              const metaHtml =
                item.source || item.url || bvidHtml
                  ? `<div class="row-meta">${srcHtml}${bvidHtml}${item.url ? `<a class="ext" href="${esc(item.url)}" target="_blank" rel="noopener noreferrer">原文 ↗</a>` : ""}</div>`
                  : "";
              return `<article class="row">
                <span class="idx">${String(idx + 1).padStart(2, "0")}</span>
                <div class="row-body">
                  <div class="row-head">
                    <h3>${titleHtml}</h3>
                    ${consensusHtml}${tagHtml}
                  </div>
                  ${item.summary ? `<p class="row-summary">${esc(item.summary)}</p>` : ""}
                  ${mediaHtml}
                  ${metaHtml}
                </div>
              </article>`;
            })
            .join("")}
        </div>
      </section>`,
    )
    .join("");

  return `<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${esc(title)}</title>
  <style>
    :root {
      color-scheme: dark;
      --bg: #12131b;
      --surface: #1a1b23;
      --border: #2c2d3a;
      --text: #e3e1ed;
      --prose: #c6c5d5;
      --muted: #8f8ea3;
      --accent: #45b989;
      --accent-soft: rgba(69, 185, 137, 0.14);
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      padding: 28px 20px 60px;
      background: var(--bg);
      color: var(--text);
      font-family: "Noto Sans SC", "Segoe UI", "Microsoft YaHei", system-ui, sans-serif;
      line-height: 1.65;
    }
    .wrap { max-width: 820px; margin: 0 auto; display: grid; gap: 16px; }
    .hero {
      padding-bottom: 14px;
      border-bottom: 1px solid var(--border);
      display: grid;
      gap: 8px;
    }
    .hero-top {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
    }
    .badge {
      display: inline-flex;
      align-items: center;
      padding: 2px 10px;
      border-radius: 999px;
      background: var(--accent-soft);
      color: var(--accent);
      font-size: 11.5px;
      font-weight: 600;
    }
    .meta { font-size: 12px; color: var(--muted); }
    h1 { margin: 0; font-size: 22px; font-weight: 700; line-height: 1.32; letter-spacing: -0.02em; }
    .overview { margin: 0; font-size: 13.5px; color: var(--muted); }
    .highlights {
      padding: 10px 14px;
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 8px;
    }
    .section-label {
      cursor: pointer;
      font-size: 12.5px;
      font-weight: 600;
      color: var(--text);
      user-select: none;
    }
    .highlights ul { margin: 8px 0 2px; padding-left: 18px; display: grid; gap: 5px; font-size: 13px; color: var(--prose); }
    .tabs {
      display: flex;
      align-items: center;
      gap: 4px;
      overflow-x: auto;
      border-bottom: 1px solid var(--border);
      padding-bottom: 2px;
      scrollbar-width: none;
    }
    .tabs::-webkit-scrollbar { display: none; }
    .tab {
      position: relative;
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 7px 12px 9px;
      border: 0;
      background: transparent;
      color: var(--muted);
      font: inherit;
      font-size: 13.5px;
      font-weight: 500;
      white-space: nowrap;
      cursor: pointer;
      border-radius: 6px;
    }
    .tab:hover { color: var(--text); background: var(--surface); }
    .tab.active { color: var(--text); font-weight: 600; }
    .tab.active::after {
      content: "";
      position: absolute;
      left: 12px;
      right: 12px;
      bottom: 0;
      height: 2px;
      border-radius: 2px;
      background: var(--accent);
    }
    .tab-count { font-size: 11px; color: var(--muted); }
    .board { display: none; gap: 10px; }
    .board.active { display: grid; }
    .board-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 0 2px;
    }
    .board-head h2 { margin: 0; font-size: 15px; font-weight: 600; color: var(--text); }
    .board-count { font-size: 12px; color: var(--muted); }
    .list { display: flex; flex-direction: column; border-top: 1px solid var(--border); }
    .row {
      display: grid;
      grid-template-columns: 28px minmax(0, 1fr);
      gap: 12px;
      padding: 14px 8px;
      border-bottom: 1px solid var(--border);
    }
    .row:hover { background: var(--surface); }
    .idx {
      padding-top: 2px;
      font-size: 12px;
      font-weight: 600;
      font-variant-numeric: tabular-nums;
      color: var(--accent);
    }
    .row-body { display: grid; gap: 6px; min-width: 0; }
    .row-head { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; }
    .row-head h3 { margin: 0; font-size: 15px; font-weight: 600; line-height: 1.45; }
    .row-head h3 a { color: inherit; text-decoration: none; }
    .row-head h3 a:hover { color: var(--accent); text-decoration: underline; }
    .row-summary { margin: 0; font-size: 13.5px; line-height: 1.65; color: var(--prose); }
    .row-meta { display: flex; align-items: center; gap: 12px; font-size: 12px; color: var(--muted); }
    .tag {
      flex-shrink: 0;
      padding: 1px 7px;
      border-radius: 999px;
      background: var(--surface);
      border: 1px solid var(--border);
      color: var(--accent);
      font-size: 11px;
    }
    .ext { color: var(--accent); text-decoration: none; font-weight: 500; }
    .ext:hover { text-decoration: underline; }
  </style>
</head>
<body>
  <main class="wrap">
    <header class="hero">
      <div class="hero-top">
        <span class="badge">暮读 AI 简报 · ${esc(meta.category || "全部订阅")}</span>
        <span class="meta">${esc(dateText)} · ${stats.sectionCount} 板块 · ${stats.itemCount} 条 · ${stats.sourceCount} 来源${meta.matchedCount ? ` · 命中 ${meta.matchedCount} 篇` : ""}${meta.model ? ` · ${esc(meta.model)}` : ""}</span>
      </div>
      <h1>${esc(title)}</h1>
      ${data.overview ? `<p class="overview">${esc(data.overview)}</p>` : ""}
    </header>
    ${highlightsHtml}
    ${tabsHtml}
    ${sectionsHtml}
  </main>
  <script>
    document.querySelectorAll('[data-tab]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const idx = btn.getAttribute('data-tab');
        document.querySelectorAll('[data-tab]').forEach((b) => b.classList.toggle('active', b === btn));
        document.querySelectorAll('[data-panel]').forEach((p) => p.classList.toggle('active', p.getAttribute('data-panel') === idx));
      });
    });
  </script>
</body>
</html>`;
}
