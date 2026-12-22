import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const desktop = isTauri() || (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window);
export const browserDb =
  !desktop &&
  typeof window !== "undefined" &&
  window.location.protocol.startsWith("http") &&
  Boolean(/** @type {any} */ (import.meta).env?.DEV);
export const dataReady = desktop || browserDb;

async function browserDbCommand(name, args = {}) {
  if (name === "get_library") {
    const res = await fetch("/__db/library");
    if (!res.ok) throw new Error(`读取订阅库失败（HTTP ${res.status}）`);
    return res.json();
  }
  if (name === "list_entries") {
    const res = await fetch("/__db/entries", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(args),
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data?.error || `读取文章列表失败（HTTP ${res.status}）`);
    return data;
  }
  if (name === "get_entry") {
    const res = await fetch(`/__db/entry?id=${encodeURIComponent(args.id)}`);
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data?.error || `读取文章详情失败（HTTP ${res.status}）`);
    return data;
  }
  if (name === "update_entry_state") {
    const res = await fetch("/__db/entry_state", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(args),
    });
    if (!res.ok) throw new Error(`更新文章状态失败（HTTP ${res.status}）`);
    return null;
  }
  if (name === "save_progress") {
    const res = await fetch("/__db/progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(args),
    });
    if (!res.ok) throw new Error(`保存进度失败（HTTP ${res.status}）`);
    return null;
  }
  return Promise.reject(new Error("请打开桌面应用使用此功能。浏览器仅支持同步浏览本地订阅库。"));
}

export function command(name, args = {}) {
  if (desktop) {
    return invoke(name, args);
  }
  if (browserDb) {
    return browserDbCommand(name, args);
  }
  return Promise.reject(
    new Error("请打开桌面应用使用此功能。浏览器仅用于预览界面。"),
  );
}

/**
 * @param {string} url
 * @param {{ method?: string, headers?: Record<string, string>, body?: unknown, signal?: AbortSignal }} [options]
 */
async function browserFetch(url, { method = "GET", headers = {}, body, signal } = {}) {
  if (!desktop && typeof window !== "undefined" && window.location.protocol.startsWith("http")) {
    const res = await fetch("/__ai_proxy", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url, method, headers, body }),
      signal,
    });
    return res;
  }
  return fetch(url, {
    method,
    headers,
    body: body ? JSON.stringify(body) : undefined,
    signal,
  });
}

export async function listLocalSubscriptions() {
  if (desktop) {
    const lib = await invoke("get_library");
    const subs = Array.isArray(lib?.subscriptions) ? lib.subscriptions : [];
    return subs.map((s) => ({
      id: s.id,
      title: s.title,
      kind: s.kind,
      folder: s.folder || "",
    }));
  }
  return [];
}

export async function fetchRecentEntries(subscriptionId = null) {
  if (desktop) {
    if (typeof subscriptionId === "number" && subscriptionId > 0) {
      const page = await invoke("list_entries", {
        query: { view: "all", subscriptionId },
      });
      return Array.isArray(page?.items) ? page.items : [];
    }
    return invoke("ai_recent_entries");
  }
  const res = await fetch("/__recent_entries");
  if (!res.ok) {
    throw new Error(`读取本地文章失败（HTTP ${res.status}）`);
  }
  return res.json();
}

export async function searchLocalArticles(query) {
  if (desktop) {
    const qLower = query.trim().toLowerCase();
    const subs = await listLocalSubscriptions();
    const matchedSubs = subs.filter(
      (s) =>
        s.title.toLowerCase().includes(qLower) ||
        String(s.kind || "").toLowerCase().includes(qLower) ||
        String(s.folder || "").toLowerCase().includes(qLower),
    );
    /** @type {Array<any>} */
    const collected = [];
    const seenIds = new Set();
    for (const sub of matchedSubs.slice(0, 4)) {
      const page = await invoke("list_entries", {
        query: { view: "all", subscriptionId: sub.id },
      });
      for (const item of page?.items || []) {
        if (!seenIds.has(item.id)) {
          seenIds.add(item.id);
          collected.push(item);
        }
      }
    }
    const page = await invoke("list_entries", {
      query: { view: "all", search: query },
    });
    for (const item of page?.items || []) {
      if (!seenIds.has(item.id)) {
        seenIds.add(item.id);
        collected.push(item);
      }
    }
    return collected.slice(0, 20);
  }
  const res = await fetch(`/__search_articles?q=${encodeURIComponent(query)}`);
  if (!res.ok) throw new Error(`搜索文章失败（HTTP ${res.status}）`);
  return res.json();
}

export async function getRagStatus() {
  if (!desktop) return null;
  return invoke("rag_status");
}

export async function syncRagIndex(force = false, batchSize = 80) {
  if (!desktop) return null;
  return invoke("rag_sync_index", { force, batchSize });
}

export async function unloadRagEngine() {
  if (!desktop) return;
  try {
    await invoke("rag_unload");
  } catch {
    // ignore
  }
}

export async function hybridSearchLocalArticles(
  query,
  { topK = 8, subscriptionId = null, folder = null } = {},
) {
  if (!desktop) {
    return null;
  }
  return invoke("rag_hybrid_search", {
    query,
    topK,
    subscriptionId,
    folder,
  });
}

export async function getSourceHealth() {
  if (!desktop) return [];
  return invoke("get_source_health");
}

export async function runLast30DaysResearch(
  topic,
  { sources = null, quick = true, days = 30 } = {},
) {
  if (!desktop) {
    throw new Error("全网深挖仅在桌面端可用");
  }
  return invoke("run_last30days_research", {
    topic,
    sources,
    quick,
    days,
  });
}

export async function readLocalArticle(id) {
  if (desktop) {
    const full = await invoke("get_entry", { id });
    return {
      id: full.id,
      sourceTitle: full.sourceTitle,
      author: full.author || "",
      title: full.title,
      url: full.url || "",
      publishedAt: full.publishedAt || "",
      summary: full.summary || "",
      content: String(full.contentHtml || full.summary || "")
        .replace(/<[^>]+>/g, " ")
        .replace(/\s+/g, " ")
        .trim()
        .slice(0, 3000),
    };
  }
  const res = await fetch(`/__article?id=${encodeURIComponent(id)}`);
  if (!res.ok) throw new Error(`读取文章失败（HTTP ${res.status}）`);
  return res.json();
}

export async function fetchAiModels(config) {
  if (desktop) {
    return invoke("ai_list_models", { config });
  }
  const base = (config.baseUrl || "").trim().replace(/\/+$/, "");
  if (!base) {
    throw new Error("请先填写 Base URL");
  }
  const kind = config.apiType || "openai";
  const key = (config.apiKey || "").trim();
  /** @type {Record<string, string>} */
  const headers = {};
  let url = `${base}/models`;
  if (kind === "gemini") {
    url = `${base}/models${key ? `?key=${encodeURIComponent(key)}` : ""}`;
  } else if (kind === "anthropic") {
    if (key) headers["x-api-key"] = key;
    headers["anthropic-version"] = "2023-06-01";
  } else if (key) {
    headers["Authorization"] = `Bearer ${key}`;
  }

  let res;
  try {
    res = await browserFetch(url, { method: "GET", headers });
  } catch (err) {
    throw new Error(`无法连接本地代理或目标接口：${errorMessage(err)}`);
  }
  if (!res.ok) {
    const text = await res.text().catch(() => "");
    throw new Error(`HTTP ${res.status}：${text.slice(0, 160) || res.statusText}`);
  }
  const json = await res.json();
  const list = Array.isArray(json?.data)
    ? json.data
    : Array.isArray(json?.models)
      ? json.models
      : Array.isArray(json)
        ? json
        : [];
  return list
    .map((item) => {
      if (typeof item === "string") return { id: item };
      const rawId = item?.id || item?.name || "";
      const id = rawId.startsWith("models/") ? rawId.slice(7) : rawId;
      return { id, displayName: item?.display_name || item?.displayName || id };
    })
    .filter((item) => item.id);
}

export async function probeAiConnection(config) {
  if (desktop) {
    let reply = "";
    let streamErr = "";
    await streamAiChat(
      config,
      [{ role: "user", content: "Reply with OK only." }],
      (event) => {
        if (!event || typeof event !== "object") return;
        if (event.type === "delta" && typeof event.text === "string") {
          reply += event.text;
        } else if (event.type === "error" && typeof event.message === "string") {
          streamErr = event.message;
        }
      },
    );
    if (streamErr) throw new Error(streamErr);
    return reply.trim();
  }

  const base = (config.baseUrl || "").trim().replace(/\/+$/, "");
  if (!base) throw new Error("请先填写 Base URL");
  const key = (config.apiKey || "").trim();
  /** @type {Record<string, string>} */
  const headers = { "Content-Type": "application/json" };
  if (key) headers["Authorization"] = `Bearer ${key}`;
  let res;
  try {
    res = await browserFetch(`${base}/chat/completions`, {
      method: "POST",
      headers,
      body: {
        model: config.model,
        messages: [{ role: "user", content: "Reply with OK only." }],
        max_tokens: 16,
      },
    });
  } catch (err) {
    throw new Error(`无法连接本地代理或目标接口：${errorMessage(err)}`);
  }
  if (!res.ok) {
    const text = await res.text().catch(() => "");
    throw new Error(`HTTP ${res.status}：${text.slice(0, 160) || res.statusText}`);
  }
  const json = await res.json().catch(() => ({}));
  return String(json?.choices?.[0]?.message?.content || "OK").trim();
}

export async function streamAiChat(config, messages, onEvent, tools = undefined, signal = undefined) {
  if (desktop) {
    const channel = new Channel();
    /** @param {any} event */
    channel.onmessage = (event) => {
      if (event && event.type === "toolCalls") {
        onEvent?.({ type: "tool_calls", toolCalls: event.toolCalls });
      } else {
        onEvent?.(event);
      }
    };
    return invoke("ai_chat_stream", { config, messages, onEvent: channel, tools: tools ?? null });
  }

  const base = (config.baseUrl || "").trim().replace(/\/+$/, "");
  if (!base) throw new Error("请先填写 Base URL");
  const key = (config.apiKey || "").trim();
  /** @type {Record<string, string>} */
  const headers = {
    "Content-Type": "application/json",
    Accept: "text/event-stream",
  };
  if (key) headers["Authorization"] = `Bearer ${key}`;

  /** @type {Record<string, unknown>} */
  const requestPayload = {
    model: config.model,
    messages,
    stream: true,
  };
  if (Array.isArray(tools) && tools.length > 0) {
    requestPayload.tools = tools;
    requestPayload.tool_choice = "auto";
  }

  let res;
  try {
    res = await browserFetch(`${base}/chat/completions`, {
      method: "POST",
      headers,
      body: requestPayload,
      signal,
    });
  } catch (err) {
    throw new Error(`无法连接本地代理或目标接口：${errorMessage(err)}`);
  }

  if (!res.ok) {
    const text = await res.text().catch(() => "");
    throw new Error(`HTTP ${res.status}：${text.slice(0, 200) || res.statusText}`);
  }

  const contentType = res.headers.get("content-type") || "";
  if (!contentType.includes("event-stream") || !res.body) {
    const json = await res.json().catch(() => ({}));
    const msg = json?.choices?.[0]?.message;
    if (typeof msg?.content === "string" && msg.content) {
      onEvent?.({ type: "delta", text: msg.content });
    }
    if (Array.isArray(msg?.tool_calls) && msg.tool_calls.length > 0) {
      onEvent?.({ type: "tool_calls", toolCalls: msg.tool_calls });
    }
    onEvent?.({ type: "done" });
    return;
  }

  /** @type {Map<number, { id: string, type: string, function: { name: string, arguments: string } }>} */
  const toolCallMap = new Map();
  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    const lines = buffer.split(/\r?\n/);
    buffer = lines.pop() ?? "";
    for (const rawLine of lines) {
      const line = rawLine.trim();
      if (!line.startsWith("data:")) continue;
      const data = line.slice(5).trim();
      if (!data || data === "[DONE]") continue;
      try {
        const parsed = JSON.parse(data);
        const choice = parsed?.choices?.[0];
        const reasoning = choice?.delta?.reasoning_content || choice?.delta?.reasoning;
        const delta = choice?.delta?.content;
        const tcDeltas = choice?.delta?.tool_calls;
        if (typeof reasoning === "string" && reasoning) {
          onEvent?.({ type: "reasoning", text: reasoning });
        }
        if (typeof delta === "string" && delta) {
          onEvent?.({ type: "delta", text: delta });
        }
        if (Array.isArray(tcDeltas)) {
          for (const part of tcDeltas) {
            const idx = typeof part.index === "number" ? part.index : 0;
            const existing = toolCallMap.get(idx) ?? {
              id: part.id || `call_${idx}_${Date.now()}`,
              type: "function",
              function: { name: "", arguments: "" },
            };
            if (part.id) existing.id = part.id;
            if (part.function?.name) existing.function.name += part.function.name;
            if (part.function?.arguments) existing.function.arguments += part.function.arguments;
            toolCallMap.set(idx, existing);
          }
        }
      } catch {}
    }
  }
  if (toolCallMap.size > 0) {
    onEvent?.({ type: "tool_calls", toolCalls: [...toolCallMap.values()] });
  }
  onEvent?.({ type: "done" });
}

export function subscribeToLibrary(callback) {
  if (!desktop) return Promise.resolve(() => {});
  return listen("library-updated", callback);
}

export function errorMessage(error) {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "message" in error) {
    return String(error.message);
  }
  return "操作暂时未完成，请重试。";
}
