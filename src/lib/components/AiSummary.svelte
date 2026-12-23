<script>
  import { onDestroy, onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    Activity,
    ArrowUp,
    BookOpen,
    Bot,
    Check,
    ChevronDown,
    ChevronRight,
    ChevronUp,
    Clock,
    Code2,
    Download,
    ExternalLink,
    FileCode,
    Gauge,
    Github,
    Globe,
    Layers,
    LoaderCircle,
    MessageSquarePlus,
    Newspaper,
    Pencil,
    RefreshCw,
    Sparkles,
    Square,
    Star,
    Trash2,
    Wrench,
    X,
    Zap,
  } from "lucide-svelte";
  import BilingualTitle from "./BilingualTitle.svelte";
  import { isBookmarked } from "../bookmarks.js";
  import { clusterAndAnnotateDocs, rerankWithMMR } from "../topic-cluster.js";
  import {
    command,
    errorMessage,
    fetchRecentEntries,
    getRagStatus,
    hybridSearchLocalArticles,
    listLocalSubscriptions,
    readLocalArticle,
    runLast30DaysResearch,
    searchLocalArticles,
    streamAiChat,
    syncRagIndex,
    unloadRagEngine,
  } from "../api.js";
  import { getActiveAiConfig, getActiveProvider, loadAiStore } from "../ai-config.js";
  import {
    buildStandaloneBriefingHtml,
    enrichBriefingWithConsensus,
    getBriefingStats,
    parseBriefingJson,
  } from "../briefing.js";
  import {
    BRIEFING_INTERVALS,
    loadAutoBriefingState,
    saveAutoBriefingState,
  } from "../auto-briefing.js";
  import {
    DAILY_BRIEFING_KEY,
    DAILY_SOURCES,
    briefingSlots,
    dailyBriefingMessages,
    dailySlotToRun,
    finishDailyBriefing,
    formatBeijingTime,
    loadDailyBriefing,
    selectDailyCandidates,
  } from "../daily-briefing.js";
  import { renderMarkdown } from "../markdown.js";
  import RequestInspector from "./RequestInspector.svelte";
  import Reader from "./Reader.svelte";

  let {
    desktop = false,
    active = false,
    topicGroups = [],
    bookmarks = [],
    aiStore = $bindable(loadAiStore()),
    onbookmarktoggle = undefined,
    onopenconfig,
    onnotify,
  } = $props();

  let currentProvider = $derived(getActiveProvider(aiStore));
  let config = $derived(getActiveAiConfig(aiStore));
  let entries = $state([]);
  let ragStatus = $state(/** @type {any} */ (null));
  let ragSyncing = $state(false);

  async function refreshRagStatus(autoSync = false) {
    if (!desktop) return;
    try {
      ragStatus = await getRagStatus();
      if (
        autoSync &&
        !ragSyncing &&
        ragStatus &&
        Number(ragStatus.totalEntries || 0) > Number(ragStatus.indexedEntries || 0)
      ) {
        ragSyncing = true;
        try {
          ragStatus = await syncRagIndex(false, 200);
        } catch {
          // ignore background sync errors
        } finally {
          ragSyncing = false;
        }
      }
    } catch {}
  }

  async function handleSyncRagIndex() {
    if (!desktop || ragSyncing) return;
    ragSyncing = true;
    try {
      // 分微批推进并实时刷新进度，避免一次性大批量长时间无反馈
      for (let round = 0; round < 20; round++) {
        const before = Number(ragStatus?.indexedEntries ?? 0);
        ragStatus = await syncRagIndex(false, 90);
        const after = Number(ragStatus?.indexedEntries ?? 0);
        const total = Number(ragStatus?.totalEntries ?? 0);
        if (!ragStatus || after >= total || after <= before) break;
      }
      if (ragStatus) {
        onnotify?.(`BGE 混合索引已更新：${ragStatus.indexedEntries}/${ragStatus.totalEntries} 篇（${ragStatus.totalChunks} 个向量分块）`);
      }
    } catch (err) {
      onnotify?.(`BGE 索引构建失败：${errorMessage(err)}`);
    } finally {
      ragSyncing = false;
    }
  }

  /**
   * @typedef {{
   *   id: string,
   *   role: "user" | "assistant",
   *   content: string,
   *   reasoning?: string,
   *   showReasoning?: boolean,
   *   mode?: "rag" | "agentic",
   *   ragInfo?: { folder: string, count: number, modeLabel?: string, status: "running" | "done" | "error", items: Array<{ id: number, index?: number, source: string, title: string }>, error?: string, expanded: boolean },
   *   toolSteps?: Array<{ name: string, status: "running" | "done" | "error", args?: string, result?: string, expanded?: boolean, detail?: string }>
   * }} ChatMsg
   *
   * @typedef {{
   *   id: string,
   *   title: string,
   *   messages: ChatMsg[],
   *   requests: Array<any>,
   *   ragContextText?: string,
   *   createdAt: number
   * }} Conversation
   */

  function createConversation(title = "新对话") {
    return {
      id: `conv-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      title,
      messages: /** @type {ChatMsg[]} */ ([]),
      requests: /** @type {Array<any>} */ ([]),
      ragContextText: "",
      createdAt: Date.now(),
    };
  }

  const CONVS_STORAGE_KEY = "mudu-ai-conversations-v1";

  function sanitizeConversationsForSave(list) {
    return list.slice(0, 50).map((c) => ({
      id: c.id,
      title: c.title || "新对话",
      createdAt: c.createdAt || Date.now(),
      ragContextText: typeof c.ragContextText === "string" ? c.ragContextText.slice(0, 24000) : "",
      requests: [],
      messages: (Array.isArray(c.messages) ? c.messages : []).map((m) => ({
        ...m,
        toolSteps: Array.isArray(m.toolSteps)
          ? m.toolSteps.map((s) => ({
              ...s,
              status: s.status === "running" ? "done" : s.status,
              result: typeof s.result === "string" && s.result.length > 6000 ? s.result.slice(0, 6000) : s.result,
            }))
          : undefined,
      })),
    }));
  }

  function loadSavedConversations() {
    try {
      if (typeof localStorage === "undefined") return null;
      const raw = localStorage.getItem(CONVS_STORAGE_KEY);
      if (!raw) return null;
      const parsed = JSON.parse(raw);
      if (parsed && Array.isArray(parsed.conversations) && parsed.conversations.length > 0) {
        return {
          conversations: parsed.conversations.map((c) => ({
            ...createConversation(c.title || "新对话"),
            ...c,
            requests: [],
            messages: Array.isArray(c.messages) ? c.messages : [],
          })),
          activeConvId: typeof parsed.activeConvId === "string" ? parsed.activeConvId : parsed.conversations[0].id,
        };
      }
    } catch {}
    return null;
  }

  const savedConvs = loadSavedConversations();
  const initialConv = savedConvs?.conversations[0] ?? createConversation("新对话");
  let conversations = $state(
    /** @type {Conversation[]} */ (savedConvs?.conversations ?? [initialConv]),
  );
  let activeConvId = $state(savedConvs?.activeConvId || initialConv.id);
  let convsHydrated = $state(Boolean(savedConvs));
  let convSaveTimer = null;

  $effect(() => {
    const snapshot = {
      conversations: sanitizeConversationsForSave(conversations),
      activeConvId,
      savedAt: Date.now(),
    };
    const serialized = JSON.stringify(snapshot);
    try {
      if (typeof localStorage !== "undefined") {
        localStorage.setItem(CONVS_STORAGE_KEY, serialized);
      }
    } catch {}
    if (desktop && convsHydrated) {
      if (convSaveTimer) clearTimeout(convSaveTimer);
      convSaveTimer = setTimeout(() => {
        command("set_app_setting", {
          key: CONVS_STORAGE_KEY,
          value: serialized,
        }).catch(() => {});
      }, 400);
    }
  });

  let activeConv = $derived(
    conversations.find((c) => c.id === activeConvId) ?? conversations[0],
  );
  let messages = $derived(activeConv.messages);
  let requests = $derived(activeConv.requests);

  function getConv(id) {
    return conversations.find((c) => c.id === id);
  }
  let inspectorOpen = $state(false);
  let promptInput = $state("");
  let activeRuns = $state(/** @type {Record<string, { runId: number, abort: AbortController }>} */ ({}));
  let streaming = $derived(Boolean(activeRuns[activeConvId]));
  let reasoningEffort = $state("default");
  let tokensPerSecond = $state(/** @type {number | null} */ (null));
  let openMenu = $state(/** @type {"model" | "reasoning" | "context" | "speed" | null} */ (null));
  let showMoreStats = $state(false);
  let speedHistory = $state(/** @type {number[]} */ ([]));
  let totalTokensUsed = $state(0);
  let totalModelMs = $state(0);
  let totalToolMs = $state(0);
  let lastTtftMs = $state(/** @type {number | null} */ (null));
  let scrollHost = $state(/** @type {HTMLElement | null} */ (null));

  const MAX_CONTEXT_TOKENS = 128000;

  function estimateTokens(text) {
    if (!text) return 0;
    return Math.max(1, Math.round(String(text).length / 2.2));
  }

  function formatTokens(n) {
    if (n >= 1000000) return `${(n / 1000000).toFixed(1)}M`;
    if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
    return String(n);
  }

  function formatDuration(ms) {
    if (!ms || ms < 1000) return `${Math.round(ms || 0)}ms`;
    const sec = Math.round(ms / 1000);
    if (sec < 60) return `${sec}秒`;
    const min = Math.floor(sec / 60);
    const remSec = sec % 60;
    if (min < 60) return `${min}分${remSec}秒`;
    const hr = Math.floor(min / 60);
    return `${hr}小时${min % 60}分${remSec}秒`;
  }

  let speedStats = $derived.by(() => {
    const list = speedHistory;
    const avg = list.length ? Math.round((list.reduce((a, b) => a + b, 0) / list.length) * 10) / 10 : 0;
    const peak = list.length ? Math.round(Math.max(...list) * 10) / 10 : 0;
    const last = tokensPerSecond ?? (list.length ? list[list.length - 1] : 0);
    return {
      turns: messages.filter((m) => m.role === "user").length,
      steps: requests.length,
      avg,
      peak,
      last,
    };
  });

  let sparkline = $derived.by(() => {
    const pts = speedHistory.slice(-14);
    if (pts.length === 0) {
      return { line: "", area: "", lastX: 0, lastY: 36, avgY: 36 };
    }
    const w = 236;
    const h = 52;
    const pad = 6;
    const min = Math.min(...pts);
    const max = Math.max(...pts);
    const span = Math.max(1, max - min);
    const coords = pts.map((v, i) => {
      const x = pts.length === 1 ? w / 2 : (i / (pts.length - 1)) * w;
      const y = h - pad - ((v - min) / span) * (h - pad * 2);
      return { x, y };
    });
    const line = coords.map((p, i) => `${i === 0 ? "M" : "L"}${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" ");
    const area = `${line} L${coords[coords.length - 1].x.toFixed(1)},${h} L${coords[0].x.toFixed(1)},${h} Z`;
    const avgVal = pts.reduce((a, b) => a + b, 0) / pts.length;
    const avgY = h - pad - ((avgVal - min) / span) * (h - pad * 2);
    const lastPt = coords[coords.length - 1];
    return { line, area, lastX: lastPt.x, lastY: lastPt.y, avgY };
  });

  let contextBreakdown = $derived.by(() => {
    if (messages.length === 0) {
      return {
        used: 0,
        percent: 0,
        remaining: MAX_CONTEXT_TOKENS,
        items: [
          { label: "消息", tokens: 0, pct: 0, color: "#2563eb" },
          { label: "系统提示", tokens: 0, pct: 0, color: "#f97316" },
          { label: "系统工具", tokens: 0, pct: 0, color: "#14b8a6" },
          { label: "RAG 检索", tokens: 0, pct: 0, color: "#8b5cf6" },
        ],
        reusedTokens: 0,
        newInputTokens: 0,
        reusedPct: 0,
      };
    }
    const lastReq = requests[requests.length - 1];
    const reqMsgs = Array.isArray(lastReq?.body?.messages) ? lastReq.body.messages : [];
    const sysContent = reqMsgs.find((m) => m.role === "system")?.content || buildSystemContext();
    const isRag = messages.some((m) => m.mode === "rag");
    const sysTokens = isRag ? estimateTokens("你是“暮读”内置的 AI 情报编辑。") : estimateTokens(sysContent);
    const ragTokens = isRag ? Math.max(0, estimateTokens(sysContent) - sysTokens) : 0;
    const toolsTokens = Array.isArray(lastReq?.body?.tools) ? estimateTokens(JSON.stringify(lastReq.body.tools)) : 0;
    const msgTokens = messages.reduce(
      (sum, m) => sum + estimateTokens(m.content) + estimateTokens(m.reasoning),
      0,
    );
    const used = sysTokens + ragTokens + toolsTokens + msgTokens;
    const remaining = Math.max(0, MAX_CONTEXT_TOKENS - used);
    const pct = (t) => Math.round((t / MAX_CONTEXT_TOKENS) * 1000) / 10;
    const prevReq = requests.length >= 2 ? requests[requests.length - 2] : null;
    const prevChars = prevReq?.body?.messages ? JSON.stringify(prevReq.body.messages).length : 0;
    const reusedTokens = prevChars > 0 ? Math.min(used, Math.round(prevChars / 2.2)) : 0;
    const newInputTokens = Math.max(0, used - reusedTokens);
    const reusedPct = used > 0 ? Math.round((reusedTokens / used) * 1000) / 10 : 0;
    return {
      used,
      percent: Math.min(100, pct(used)),
      remaining,
      items: [
        { label: "消息", tokens: msgTokens, pct: pct(msgTokens), color: "#2563eb" },
        { label: "系统提示", tokens: sysTokens, pct: pct(sysTokens), color: "#f97316" },
        { label: "系统工具", tokens: toolsTokens, pct: pct(toolsTokens), color: "#14b8a6" },
        { label: "RAG 检索", tokens: ragTokens, pct: pct(ragTokens), color: "#8b5cf6" },
      ],
      reusedTokens,
      newInputTokens,
      reusedPct,
    };
  });

  const PRESET_META = {
    "AI 与研究": {
      id: "cat-ai",
      desc: "总结 AI 与研究大类最新动态",
      icon: Sparkles,
      prompt: "请总结「AI 与研究」大类下最近的订阅文章，提炼核心技术进展、重点项目与关键结论。",
    },
    "新闻资讯": {
      id: "cat-news",
      desc: "今日新闻资讯大类要点速览",
      icon: Newspaper,
      prompt: "请总结「新闻资讯」大类下最新的重要新闻，提炼 3~5 条核心要点并标注来源。",
    },
    "博客与阅读": {
      id: "cat-blog",
      desc: "精选博客与长文阅读摘要",
      icon: BookOpen,
      prompt: "请梳理「博客与阅读」大类下最近的优质博客文章，给出每篇的核心观点与推荐阅读顺序。",
    },
    "GitHub": {
      id: "cat-github",
      desc: "总结 GitHub 日榜/周榜开源项目",
      icon: Github,
      prompt: "请总结「GitHub」大类下最近值得关注的开源项目，说明项目名称、核心亮点和适用场景。",
    },
    "开发社区": {
      id: "cat-dev",
      desc: "梳理 Hacker News 等开发社区热点",
      icon: Code2,
      prompt: "请帮我梳理「开发社区」大类下最近的热门讨论与技术动态（含 Hacker News 等英文资讯），用中文按主题分类总结要点并标注来源。",
    },
  };

  let CONVERSATION_PRESETS = $derived.by(() => {
    const folders =
      Array.isArray(topicGroups) && topicGroups.length > 0
        ? topicGroups.filter((f) => f && f !== "LINUX DO")
        : ["AI 与研究", "新闻资讯", "博客与阅读", "GitHub", "开发社区"];
    const allPreset = {
      id: "cat-all",
      folder: "",
      title: "全部订阅",
      desc: "汇总各大类最新订阅要点速览",
      icon: Layers,
      prompt: "请综合梳理当前所有订阅大类下的最新文章，按主题分板块提炼核心要点与值得关注的内容，并标注对应来源。",
    };
    const folderPresets = folders.map((folder) => {
      const meta = PRESET_META[folder];
      if (meta) {
        return {
          id: meta.id,
          folder,
          title: folder,
          desc: meta.desc,
          icon: meta.icon,
          prompt: meta.prompt,
        };
      }
      return {
        id: `cat-${folder}`,
        folder,
        title: folder,
        desc: `总结「${folder}」大类最新动态`,
        icon: BookOpen,
        prompt: `请总结「${folder}」大类下最近的订阅文章，提炼核心观点与重点动态，并标注对应来源。`,
      };
    });
    return [allPreset, ...folderPresets];
  });

  let activePresetId = $state(/** @type {string | null} */ (null));

  function parsePublishedMs(val) {
    if (typeof val === "number" && Number.isFinite(val)) return val;
    if (typeof val === "string" && val.trim()) {
      const n = Number(val);
      if (Number.isFinite(n)) return n;
      const t = Date.parse(val);
      if (Number.isFinite(t)) return t;
    }
    return 0;
  }

  async function retrieveForPreset(preset) {
    const subs = await listLocalSubscriptions();
    const targetFolder = (preset.folder || "").trim().toLowerCase();
    let matchedSubs = targetFolder
      ? subs.filter((s) => (s.folder || "").trim().toLowerCase() === targetFolder)
      : subs.filter((s) => (s.folder || "").trim().toUpperCase() !== "LINUX DO");
    if (matchedSubs.length === 0 && targetFolder === "github") {
      matchedSubs = subs.filter(
        (s) =>
          String(s.kind || "").toLowerCase().includes("github") ||
          s.title.toLowerCase().includes("github"),
      );
    }
    if (matchedSubs.length === 0) {
      return [];
    }
    const chunks = await Promise.all(
      matchedSubs.map((s) => fetchRecentEntries(s.id).catch(() => [])),
    );
    // 每个订阅内部按发布时间倒序排列
    for (const chunk of chunks) {
      chunk.sort(
        (a, b) =>
          parsePublishedMs(b.publishedAt) - parsePublishedMs(a.publishedAt) ||
          Number(b.id || 0) - Number(a.id || 0),
      );
    }

    // 按订阅源轮询均衡抽样（Round-Robin），避免高频/长文订阅占满配额导致 Hacker News 等来源被挤出
    /** @type {any[]} */
    const interleaved = [];
    const seenKeys = new Set();
    const maxLen = chunks.reduce((m, c) => Math.max(m, c.length), 0);
    for (let round = 0; round < maxLen; round++) {
      for (const chunk of chunks) {
        const item = chunk[round];
        if (!item) continue;
        const titleKey = String(item.title || "").trim().toLowerCase();
        const urlKey = String(item.url || "").trim().toLowerCase();
        const key = titleKey || urlKey;
        if (!key || seenKeys.has(key)) continue;
        seenKeys.add(key);
        interleaved.push(item);
      }
    }
    if (interleaved.length > 0) {
      entries = interleaved;
    }
    return interleaved;
  }

  const initialDigestState = loadAutoBriefingState();
  let digestState = $state(initialDigestState);
  let dailyState = $state(loadDailyBriefing(null));
  let dailyReady = $state(false);
  let digestClock = $state(Date.now());
  let dailyWrites = Promise.resolve();
  let useDailyBriefing = $derived(desktop && dailyState.selected);
  let scheduleEnabled = $derived(useDailyBriefing ? dailyState.enabled : digestState.enabled);
  let digestViewOpen = $state(false);
  let last30daysViewOpen = $state(false);
  let l30dTopic = $state("");
  let l30dDays = $state(7);
  let l30dQuick = $state(true);
  let l30dRunning = $state(false);
  let l30dError = $state("");
  let l30dReport = $state(/** @type {any} */ (null));
  let selectedReportId = $state(initialDigestState.reports[0]?.id || "");
  let digestRunning = $state(false);
  let digestProgressChars = $state(0);
  let digestRawView = $state(false);
  let activeSectionIndex = $state(0);


  $effect(() => {
    saveAutoBriefingState(digestState);
  });

  let activeFolderReports = $derived(useDailyBriefing ? dailyState.reports : digestState.reports);

  let currentReport = $derived(
    activeFolderReports.find((r) => r.id === selectedReportId) ?? activeFolderReports[0] ?? null,
  );



  let digestSections = $derived(currentReport?.briefing?.sections ?? []);
  let activeDigestSection = $derived(
    digestSections[activeSectionIndex] ?? digestSections[0] ?? null,
  );

  function formatDigestTime(ts) {
    if (!ts) return "尚未生成";
    const d = new Date(ts);
    const pad = (n) => String(n).padStart(2, "0");
    return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }

  function formatNextDigestTime(lastRunAt, intervalMinutes) {
    if (!digestState.enabled) return "已暂停";
    if (!lastRunAt) return "即将自动生成";
    const next = lastRunAt + intervalMinutes * 60 * 1000;
    if (next <= Date.now()) return "即将自动生成";
    return formatDigestTime(next);
  }

  function buildBriefingSystemPrompt(selectedDocs, totalMatched, titleLabel) {
    const contextText =
      selectedDocs.length === 0
        ? "本地订阅库中暂未检索到匹配的文章，请如实告知用户。"
        : selectedDocs.map((item) => item.chunk).join("\n\n");
    const todayStr = new Date().toISOString().slice(0, 10);
    return `你是“暮读”内置的 AI 情报编辑。以下是系统从本地库检索到的 ${selectedDocs.length} 篇最新「${titleLabel}」相关文章（共匹配 ${totalMatched} 篇）：\n\n${contextText}\n\n请只输出一个合法的 JSON 对象（不要输出任何解释文字或 Markdown 标题，可直接用 \`\`\`json 包裹或纯 JSON），用于渲染为可视化 HTML 简报。字段规范如下：\n{\n  "title": "${titleLabel} · 最近看点简报",\n  "date": "${todayStr}",\n  "overview": "用 2~3 句话概括本批内容的核心脉络",\n  "highlights": ["核心看点1", "核心看点2", "核心看点3"],\n  "sections": [\n    {\n      "name": "板块名称（如 要闻、模型与技术、开发生态、开源项目、行业动态，按内容实际归类，无内容不要硬凑）",\n      "items": [\n        {\n          "title": "主语 + 核心动作或项目名（英文标题请直接翻译或给出简洁中文标题）",\n          "summary": "1~2 句客观事实、关键指标或亮点",\n          "source": "来源名称",\n          "url": "原文链接（来自检索上下文的链接字段，没有则留空字符串）",\n          "tag": "2~4字标签（如 开源/发布/深度/热门）"\n        }\n      ]\n    }\n  ]\n}\n\n要求：禁止输出“检索范围说明”“由于摘要被截断”等元信息废话，禁止使用表情符号，所有内容必须严格基于上述检索结果。`;
  }

  function packDocsForBriefing(docs) {
    const encoder = new TextEncoder();
    const MAX_RAG_BYTES = 92 * 1024;
    const MAX_RAG_DOCS = 80;
    const MAX_EXCERPT_CHARS = 700;
    const clustered = rerankWithMMR(clusterAndAnnotateDocs(docs), {
      lambda: 0.72,
      limit: MAX_RAG_DOCS,
    });
    const selectedDocs = [];
    let totalBytes = 0;
    for (const d of clustered) {
      if (selectedDocs.length >= MAX_RAG_DOCS) break;
      const rawBody = String(d.contentExcerpt || d.summary || d.content || "").trim();
      const body = rawBody.length > MAX_EXCERPT_CHARS ? `${rawBody.slice(0, MAX_EXCERPT_CHARS)}…` : rawBody;
      const urlPart = d.url ? ` | 链接：${d.url}` : "";
      const consensusPart = d.consensusCount >= 2 ? ` | 共识：${d.consensusLabel}（${d.consensusSources.join("、")}）` : "";
      const chunk = `[${selectedDocs.length + 1}] 来源：${d.sourceTitle || "订阅"}${consensusPart} | 标题：${d.title} | 时间：${d.publishedAt || "未知"}${urlPart}\n内容：${body || "（外链资讯，暂无正文）"}`;
      const chunkBytes = encoder.encode(chunk).length + 2;
      if (totalBytes + chunkBytes > MAX_RAG_BYTES && selectedDocs.length > 0) break;
      selectedDocs.push({ doc: d, chunk });
      totalBytes += chunkBytes;
    }
    return selectedDocs;
  }

  async function generateDigestReport(trigger = "manual") {
    if (digestRunning) return;
    if (!config.baseUrl?.trim() || !config.model?.trim()) {
      if (trigger === "manual") {
        onnotify?.("请先在设置中配置 AI 模型与接口地址");
        onopenconfig?.();
      }
      return;
    }

    digestRunning = true;
    digestProgressChars = 0;
    digestState.lastError = "";

    try {
      const folder = "";
      const folderLabel = "全部订阅";
      const docs = await retrieveForPreset({ folder, title: folderLabel });
      if (docs.length === 0) {
        digestState.lastError = "本地订阅库暂无可用文章，请先刷新订阅";
        if (trigger === "manual") onnotify?.(digestState.lastError);
        return;
      }

      const selectedDocs = packDocsForBriefing(docs);
      const sysPrompt = buildBriefingSystemPrompt(selectedDocs, docs.length, folderLabel);
      const digestMessages = [
        { role: "system", content: sysPrompt },
        {
          role: "user",
          content: `请基于「${folderLabel}」最近更新的内容，梳理一份「最近看点」简报，突出最重要的进展、热点讨论与值得关注的条目。`,
        },
      ];

      let rawContent = "";
      await streamAiChat(config, digestMessages, (event) => {
        if (!event || typeof event !== "object") return;
        if (event.type === "delta" && typeof event.text === "string") {
          rawContent += event.text;
          digestProgressChars = rawContent.length;
        } else if (event.type === "error" && typeof event.message === "string") {
          throw new Error(event.message);
        }
      });

      const rawParsed = parseBriefingJson(rawContent);
      if (!rawParsed) {
        throw new Error("模型返回内容未能解析为简报结构");
      }
      const parsed = enrichBriefingWithConsensus(
        rawParsed,
        selectedDocs.map((s) => s.doc),
      );

      const now = Date.now();
      const report = {
        id: `digest-${now}`,
        createdAt: now,
        folder,
        folderLabel,
        model: config.model || "",
        matchedCount: docs.length,
        rawContent,
        briefing: parsed,
        trigger: /** @type {"auto" | "manual"} */ (trigger),
      };

      digestState = {
        ...digestState,
        folder: "",
        lastRunAt: now,
        lastError: "",
        reports: [report, ...digestState.reports].slice(0, 15),
      };
      selectedReportId = report.id;
      activeSectionIndex = 0;
      digestRawView = false;
      onnotify?.(trigger === "auto" ? "已自动生成最新「最近看点」简报" : "已生成最新「最近看点」简报");
    } catch (err) {
      const msg = errorMessage(err);
      digestState.lastError = msg;
      if (trigger === "manual") {
        onnotify?.(`生成最近看点失败：${msg}`);
      }
    } finally {
      digestRunning = false;
    }
  }

  function saveDailyBriefing(next) {
    dailyState = next;
    const value = JSON.stringify(next);
    dailyWrites = dailyWrites.catch(() => {}).then(() =>
      command("set_app_setting", { key: DAILY_BRIEFING_KEY, value }),
    );
    return dailyWrites;
  }

  function updateDailyPreferences(patch) {
    saveDailyBriefing({ ...dailyState, ...patch }).catch((err) => {
      onnotify?.(`简报设置保存失败：${errorMessage(err)}`);
    });
  }

  function dailyModelReady() {
    if (!config.baseUrl?.trim() || !config.model?.trim()) return false;
    if (config.apiKey?.trim()) return true;
    try {
      return ["localhost", "127.0.0.1", "[::1]"].includes(new URL(config.baseUrl).hostname);
    } catch {
      return false;
    }
  }

  async function generateDailyBriefing(trigger = "manual", slot = 0) {
    if (!dailyReady || digestRunning) return;
    if (!dailyModelReady()) {
      if (trigger === "manual") {
        onnotify?.("请先配置可用的 AI 模型");
        onopenconfig?.();
      }
      return;
    }

    digestRunning = true;
    digestProgressChars = 0;
    const modelConfig = { ...config };
    const now = Date.now();
    try {
      if (slot) {
        await saveDailyBriefing({
          ...dailyState,
          attemptSlot: slot,
          attempts: (dailyState.attemptSlot === slot ? dailyState.attempts : 0) + 1,
          lastAttemptAt: now,
        });
      }
      const sources = await command("fetch_briefing_sources");
      const warnings = sources.filter((s) => s.error).map((s) => `${DAILY_SOURCES[s.id]}：${s.error}`);
      if (sources.every((s) => s.error && s.entries.length === 0)) {
        throw new Error(warnings.join(" · "));
      }
      const candidates = selectDailyCandidates(sources, dailyState.seen, now);
      let raw = "";
      let result = null;
      if (candidates.length > 0) {
        let streamError = "";
        await streamAiChat(modelConfig, dailyBriefingMessages(candidates), (event) => {
          if (event?.type === "error") streamError = event.message || "模型回复中断";
          if (event?.type === "delta") {
            raw += event.text;
            digestProgressChars = raw.length;
          }
        });
        if (streamError) throw new Error(streamError);
        result = finishDailyBriefing(raw, candidates, now, warnings);
      }
      const published = Boolean(result?.publishedKeys.length);
      const status = [
        published ? "已生成中文简报" : "本轮没有值得收录的新内容",
        ...warnings,
      ].join(" · ");
      const next = {
        ...dailyState,
        lastSlot: Math.max(dailyState.lastSlot, slot),
        lastCheckedAt: now,
        status,
      };
      let reportId = "";
      if (published && result) {
        reportId = `four-source-${now}`;
        next.seen = [...new Set([...result.publishedKeys, ...next.seen])].slice(0, 1200);
        next.reports = [{
          id: reportId,
          createdAt: now,
          folder: "",
          folderLabel: "早晚简报",
          model: modelConfig.model,
          matchedCount: candidates.length,
          rawContent: raw,
          briefing: result.briefing,
          trigger,
        }, ...next.reports].slice(0, 15);
      }
      await saveDailyBriefing(next);
      if (reportId && useDailyBriefing) {
        selectedReportId = reportId;
        activeSectionIndex = 0;
        digestRawView = false;
      }
      if (published || trigger === "manual") onnotify?.(published ? "已生成最新中文简报" : status);
    } catch (err) {
      const status = `早晚简报失败：${errorMessage(err)}`;
      await saveDailyBriefing({ ...dailyState, status, lastCheckedAt: now }).catch(() => {});
      if (trigger === "manual") onnotify?.(status);
    } finally {
      digestRunning = false;
    }
  }

  function deleteDigestReport(id) {
    if (useDailyBriefing) {
      const reports = dailyState.reports.filter((r) => r.id !== id);
      updateDailyPreferences({ reports });
      if (selectedReportId === id) selectedReportId = reports[0]?.id || "";
      activeSectionIndex = 0;
      return;
    }
    const remaining = digestState.reports.filter((r) => r.id !== id);
    digestState = { ...digestState, reports: remaining };
    if (selectedReportId === id) {
      selectedReportId = remaining[0]?.id || "";
    }
  }

  let idleUnloadTimer;
  $effect(() => {
    if (!desktop) return;
    if (active) {
      if (idleUnloadTimer) {
        clearTimeout(idleUnloadTimer);
        idleUnloadTimer = undefined;
      }
      refreshRagStatus(false);
    } else {
      if (idleUnloadTimer) clearTimeout(idleUnloadTimer);
      idleUnloadTimer = setTimeout(() => {
        if (!active && !ragSyncing && !streaming) {
          unloadRagEngine();
        }
      }, 45000);
    }
    return () => {
      if (idleUnloadTimer) {
        clearTimeout(idleUnloadTimer);
        idleUnloadTimer = undefined;
      }
    };
  });

  onMount(() => {
    refreshRagStatus(false);
    if (desktop) {
      command("get_app_settings")
        .then((kv) => {
          dailyState = loadDailyBriefing(kv?.[DAILY_BRIEFING_KEY]);
          dailyReady = true;
          const raw = kv?.[CONVS_STORAGE_KEY];
          if (!raw) return;
          const parsed = JSON.parse(raw);
          if (parsed && Array.isArray(parsed.conversations) && parsed.conversations.length > 0) {
            const hasLocalMsgs = conversations.some((c) => c.messages.length > 0);
            const hasDbMsgs = parsed.conversations.some((c) => Array.isArray(c.messages) && c.messages.length > 0);
            if (!hasLocalMsgs && hasDbMsgs) {
              conversations = parsed.conversations.map((c) => ({
                ...createConversation(c.title || "新对话"),
                ...c,
                requests: [],
                messages: Array.isArray(c.messages) ? c.messages : [],
              }));
              activeConvId = parsed.activeConvId || conversations[0].id;
            }
          }
        })
        .catch(() => {})
        .finally(() => {
          convsHydrated = true;
        });
    } else {
      convsHydrated = true;
    }
    let unlistenDom = null;
    if (desktop) {
      listen("ai-dom-activity", (ev) => {
        const p = /** @type {any} */ (ev?.payload || {});
        const phase = String(p.phase || "");
        if (phase === "frame") {
          return;
        }
        const url = String(p.url || "");
        const title = String(p.title || "");
        const detail = String(p.detail || "");
        browserLiveState = {
          phase,
          url: url || browserLiveState.url,
          title: title || browserLiveState.title,
          detail,
          active: phase === "navigating" || phase === "extracting" || phase === "interacting",
        };
        if (url && (phase === "navigating" || phase === "done")) {
          browserPreviewUrl = url;
        }
        if (title) {
          browserPreviewTitle = title;
        }
        if (phase === "navigating" || phase === "interacting") {
          if (!browserPreviewOpen) {
            browserPreviewOpen = true;
            setTimeout(() => {
              if (browserPreviewOpen && !inspectorOpen && active) syncBrowserPreviewRect(null);
            }, 180);
          } else if (!inspectorOpen && active) {
            requestAnimationFrame(() => syncBrowserPreviewRect(null));
          }
        } else if ((phase === "extracting" || phase === "done") && browserPreviewOpen && !inspectorOpen && active) {
          requestAnimationFrame(() => syncBrowserPreviewRect(null));
        }
      }).then((fn) => {
        unlistenDom = fn;
      }).catch(() => {});
    }
    const onResize = () => {
      if (browserPreviewOpen) syncBrowserPreviewRect();
    };
    window.addEventListener("resize", onResize);
    const checkDue = () => {
      digestClock = Date.now();
      if (digestRunning) return;
      if (useDailyBriefing) {
        if (!dailyReady || !dailyState.enabled || !dailyModelReady()) return;
        const slot = dailySlotToRun(dailyState, digestClock);
        if (slot) void generateDailyBriefing("auto", slot);
        return;
      }
      if (!digestState.enabled) return;
      if (!config.baseUrl?.trim() || !config.model?.trim()) return;
      const intervalMs = Math.max(5, Number(digestState.intervalMinutes) || 360) * 60 * 1000;
      const due = !digestState.lastRunAt || Date.now() - digestState.lastRunAt >= intervalMs;
      if (due) {
        generateDigestReport("auto");
      }
    };
    const initialTimer = setTimeout(checkDue, 10000);
    const intervalTimer = setInterval(checkDue, 60 * 1000);
    return () => {
      clearTimeout(initialTimer);
      clearInterval(intervalTimer);
      window.removeEventListener("resize", onResize);
      if (typeof unlistenDom === "function") unlistenDom();
    };
  });

  onDestroy(() => {
    if (desktop && browserPreviewOpen) {
      command("set_ai_dom_worker_preview", {
        visible: false,
        x: 0,
        y: 0,
        width: 120,
        height: 120,
        url: null,
      }).catch(() => {});
    }
  });

  function buildPresetRagSystemPrompt(selectedDocs, totalMatched, preset) {
    const contextText =
      selectedDocs.length === 0
        ? "本地订阅库中暂未检索到匹配的文章，请如实告知用户。"
        : selectedDocs.map((item) => item.chunk).join("\n\n");
    return `你是“暮读”内置的 AI 订阅分析助手。系统已通过「BGE 向量 + BM25 + RRF 混合检索 + 最新订阅均衡召回」从本地库检索到 ${selectedDocs.length} 篇「${preset.title}」相关文章（共匹配 ${totalMatched} 篇）：\n\n${contextText}\n\n请直接输出结构清晰的中文 Markdown 总结（严禁输出 JSON 代码块或多余开场白）：\n1. 先用「## 概览」用 2~3 句话点明本批内容的核心脉络与最值得关注的信号；\n2. 再按实际主题分 2~4 个「## 主题板块」，每个板块下用编号列表列出核心条目（格式：\`1. **主语与核心结论**：1~2 句客观事实、亮点或争议 [编号]\`）；\n3. **行内引用要求**：每条事实或观点后面必须紧跟对应的检索编号角标（例如 \`[1]\`、\`[3]\`），必须严格对应上方检索列表的 \`[编号]\`，不可编造编号或文章；\n4. 禁用表情符号，英文标题请给出简洁中文表述。`;
  }

  async function retrieveForChatPreset(preset) {
    const [hybridRes, recentDocs] = await Promise.all([
      desktop
        ? hybridSearchLocalArticles(preset.prompt, {
            topK: 24,
            folder: preset.folder || "",
          }).catch(() => null)
        : Promise.resolve(null),
      retrieveForPreset(preset).catch(() => []),
    ]);

    const hybridItems = Array.isArray(hybridRes?.items) ? hybridRes.items : [];
    const merged = [];
    const seenKeys = new Set();

    const pushDoc = (doc) => {
      if (!doc) return;
      const idKey = doc.id ? `id:${doc.id}` : "";
      const titleKey = String(doc.title || "").trim().toLowerCase();
      const key = idKey || titleKey;
      if (!key || seenKeys.has(key)) return;
      seenKeys.add(key);
      if (titleKey) seenKeys.add(titleKey);
      merged.push(doc);
    };

    for (const h of hybridItems) {
      pushDoc({
        id: h.entryId ?? h.id,
        title: h.title,
        sourceTitle: h.sourceTitle || "",
        url: h.url || "",
        publishedAt: h.publishedAt || "",
        contentExcerpt: h.parentContent || h.snippet || h.summary || "",
      });
    }
    for (const d of recentDocs) {
      pushDoc(d);
    }

    return {
      docs: merged,
      hybridHitCount: hybridItems.length,
    };
  }

  async function runPreset(preset) {
    digestViewOpen = false;
    last30daysViewOpen = false;
    if (streaming) stopGeneration();
    activePresetId = preset.id;
    const newConv = createConversation(preset.title);
    const convId = newConv.id;
    if (activeConv.messages.length === 0) {
      conversations = [newConv, ...conversations.filter((c) => c.id !== activeConv.id)];
    } else {
      conversations = [newConv, ...conversations];
    }
    activeConvId = convId;
    tokensPerSecond = null;

    const userMsg = {
      id: `u-${Date.now()}`,
      role: /** @type {"user"} */ ("user"),
      content: preset.prompt,
    };
    const assistantMsg = {
      id: `a-${Date.now() + 1}`,
      role: /** @type {"assistant"} */ ("assistant"),
      content: "",
      reasoning: "",
      showReasoning: false,
      mode: /** @type {"rag"} */ ("rag"),
      ragInfo: {
        folder: preset.folder || preset.title,
        count: 0,
        status: /** @type {"running"} */ ("running"),
        items: [],
        expanded: false,
      },
    };

    const proxiedConv = getConv(convId);
    if (!proxiedConv) return;
    proxiedConv.messages = [userMsg, assistantMsg];
    const assistantIndex = 1;
    const runId = ++activeRunId;
    const presetAbort = new AbortController();
    activeRuns = { ...activeRuns, [convId]: { runId, abort: presetAbort } };
    const isRunActive = () => activeRuns[convId]?.runId === runId;
    autoFollow = true;
    const streamStarted = performance.now();
    let generatedChars = 0;
    scrollToBottom(true);

    try {
      const { docs, hybridHitCount } = await retrieveForChatPreset(preset);
      if (!isRunActive()) return;

      const selectedDocs = packDocsForBriefing(docs);
      const contextText =
        selectedDocs.length === 0
          ? "本地订阅库中暂未检索到匹配的文章，请如实告知用户。"
          : selectedDocs.map((item) => item.chunk).join("\n\n");

      const c = getConv(convId);
      if (c) {
        c.ragContextText = contextText;
      }
      const rag = c?.messages[assistantIndex]?.ragInfo;
      if (rag) {
        rag.status = "done";
        rag.count = docs.length;
        rag.modeLabel = hybridHitCount > 0 ? "BGE 向量 + BM25 + RRF 混合检索" : "本地订阅均衡检索";
        rag.items = selectedDocs.map(({ doc: d }, idx) => ({
          id: d.id,
          index: idx + 1,
          source: d.sourceTitle || "",
          title: d.title,
          url: d.url || "",
        }));
      }

      const ragMessages = [
        {
          role: "system",
          content: buildPresetRagSystemPrompt(selectedDocs, docs.length, preset),
        },
        { role: "user", content: preset.prompt },
      ];

      const base = (config.baseUrl || "").trim().replace(/\/+$/, "");
      const reqRecord = {
        id: `req-${Date.now()}-${(c?.requests.length ?? 0) + 1}`,
        at: Date.now(),
        step: (c?.requests.length ?? 0) + 1,
        status: "streaming",
        method: "POST",
        url: `${base}/chat/completions`,
        statusCode: null,
        durationMs: undefined,
        headers: {
          "Content-Type": "application/json",
          Accept: "text/event-stream",
          ...(config.apiKey?.trim() ? { Authorization: "••••••" } : {}),
        },
        body: {
          model: config.model,
          messages: ragMessages,
          stream: true,
        },
        response: null,
        error: "",
      };
      if (!c) return;
      c.requests = [...c.requests, reqRecord];
      const reqIndex = c.requests.length - 1;

      let stepTtftRecorded = false;
      await streamAiChat(
        config,
        ragMessages,
        (event) => {
          if (runId !== activeRunId || !event || typeof event !== "object") return;
          const live = getConv(convId);
          const current = live?.messages[assistantIndex];
          if (!live || !current) return;
          if (!stepTtftRecorded && (event.type === "reasoning" || event.type === "delta")) {
            stepTtftRecorded = true;
            lastTtftMs = Math.round(performance.now() - streamStarted);
          }
          if (event.type === "reasoning" && typeof event.text === "string") {
            current.reasoning = (current.reasoning || "") + event.text;
            generatedChars += event.text.length;
            const sec = (performance.now() - streamStarted) / 1000;
            if (sec > 0.15) tokensPerSecond = Math.round((generatedChars / 2.2 / sec) * 10) / 10;
            scrollToBottom();
          } else if (event.type === "delta" && typeof event.text === "string") {
            current.content += event.text;
            generatedChars += event.text.length;
            const sec = (performance.now() - streamStarted) / 1000;
            if (sec > 0.15) tokensPerSecond = Math.round((generatedChars / 2.2 / sec) * 10) / 10;
            scrollToBottom();
          } else if (event.type === "error" && typeof event.message === "string") {
            current.content += (current.content ? "\n\n" : "") + `⚠️ ${event.message}`;
            live.requests[reqIndex].error = event.message;
          }
        },
        undefined,
        presetAbort.signal,
      );

      if (!isRunActive()) return;
      const live = getConv(convId);
      const current = live?.messages[assistantIndex];
      const elapsedMs = Math.round(performance.now() - streamStarted);
      totalModelMs += elapsedMs;
      totalTokensUsed += estimateTokens(contextText) + estimateTokens(current?.content) + estimateTokens(current?.reasoning);
      if (tokensPerSecond !== null) {
        speedHistory = [...speedHistory.slice(-29), tokensPerSecond];
      }
      if (live) {
        live.requests[reqIndex].status = live.requests[reqIndex].error ? "error" : "success";
        live.requests[reqIndex].statusCode = live.requests[reqIndex].error ? 500 : 200;
        live.requests[reqIndex].durationMs = elapsedMs;
        live.requests[reqIndex].response = {
          content: current?.content || "",
          ...(current?.reasoning ? { reasoning: current.reasoning } : {}),
        };
      }
    } catch (err) {
      if (!isRunActive()) return;
      const msg = errorMessage(err);
      const live = getConv(convId);
      const current = live?.messages[assistantIndex];
      if (current) {
        if (current.ragInfo?.status === "running") {
          current.ragInfo.status = "error";
          current.ragInfo.error = msg;
        }
        current.content = current.content ? `${current.content}\n\n⚠️ ${msg}` : `⚠️ ${msg}`;
      }
      const lastReq = live?.requests[live.requests.length - 1];
      if (lastReq && lastReq.status === "streaming") {
        lastReq.status = "error";
        lastReq.durationMs = Math.round(performance.now() - streamStarted);
        lastReq.error = msg;
      }
    } finally {
      if (isRunActive()) {
        const { [convId]: _removed, ...rest } = activeRuns;
        activeRuns = rest;
        if (activeConvId === convId) scrollToBottom();
      }
    }
  }

  const REASONING_OPTIONS = [
    { id: "default", label: "思考: 默认" },
    { id: "none", label: "思考: 关闭" },
    { id: "low", label: "思考: 低" },
    { id: "medium", label: "思考: 中" },
    { id: "high", label: "思考: 高" },
  ];

  let reasoningLabel = $derived(
    REASONING_OPTIONS.find((o) => o.id === reasoningEffort)?.label || "思考: 默认",
  );
  let contextPercent = $derived(contextBreakdown.percent);

  function selectModelFromMenu(pid, modelId) {
    aiStore.activeProviderId = pid;
    const target = aiStore.providers.find((p) => p.id === pid);
    if (target) {
      target.activeModel = modelId;
    }
    openMenu = null;
  }

  function handleWindowClick(event) {
    if (!openMenu) return;
    const target = event.target;
    if (target instanceof Element && !target.closest(".composer-dropdown")) {
      openMenu = null;
    }
  }

  const presets = [
    {
      id: "daily",
      label: "今日核心要点",
      prompt: "请帮我把近期订阅文章按主题分类，提炼出 3~5 条最值得关注的核心要点，并标注对应来源。",
    },
    {
      id: "tech",
      label: "技术与趋势洞察",
      prompt: "请从这些文章中筛选出与 AI、开发工具、架构设计或行业趋势相关的内容，总结关键洞察与可落地的启发。",
    },
    {
      id: "skim",
      label: "1 分钟速览清单",
      prompt: "请用最精炼的语言，为每篇重要文章写一句话摘要，并按推荐阅读优先级排序。",
    },
  ];

  const presets_unused = null;
  void presets_unused;

  let activeRunId = 0;

  function stopGeneration(targetConvId = activeConvId) {
    const run = activeRuns[targetConvId];
    if (!run) return;
    run.abort.abort();
    const { [targetConvId]: _removed, ...rest } = activeRuns;
    activeRuns = rest;
    const conv = getConv(targetConvId);
    if (!conv) return;
    const lastMsg = conv.messages[conv.messages.length - 1];
    if (lastMsg && lastMsg.role === "assistant" && !lastMsg.content.trim()) {
      lastMsg.content = "（已停止生成）";
    }
    const lastReq = conv.requests[conv.requests.length - 1];
    if (lastReq && lastReq.status === "streaming") {
      lastReq.status = "error";
      lastReq.error = "已手动停止";
    }
  }

  const AGENT_TOOLS = [
    {
      type: "function",
      function: {
        name: "list_subscriptions",
        description: "列出用户已配置的所有订阅源（包含 id、title 名称、kind 类型如 github/rss、folder 分类）。询问某个特定来源（如 GitHub）时应先调用此工具。",
        parameters: {
          type: "object",
          properties: {},
        },
      },
    },
    {
      type: "function",
      function: {
        name: "list_recent_articles",
        description: "列出本地订阅库中近期文章的标题、来源、ID 和发布时间。若指定 subscriptionId，则只返回该订阅源的文章。",
        parameters: {
          type: "object",
          properties: {
            subscriptionId: {
              type: "integer",
              description: "可选，订阅源 ID（从 list_subscriptions 获取）。传入后仅查询该订阅源。",
            },
            limit: {
              type: "integer",
              description: "返回的文章数量，默认 20，最多 50。",
            },
          },
        },
      },
    },
    {
      type: "function",
      function: {
        name: "search_articles",
        description: "使用本地 BGE-small-zh-v1.5 语义向量 + SQLite FTS5 BM25 关键词进行 RRF 混合检索，并返回 Parent-Child 完整上下文段落。同时支持自然语言语义提问与精确专有名词搜索。",
        parameters: {
          type: "object",
          properties: {
            query: {
              type: "string",
              description: "自然语言问题或搜索关键词，例如 '大模型推理优化进展'、'Rust 异步'、'GitHub' 等。",
            },
            altQueries: {
              type: "array",
              items: { type: "string" },
              description: "可选，最多 2 个补充检索词（如英文翻译或核心专有名词），用于提升中英混合订阅库的召回率。",
            },
            subscriptionId: {
              type: "integer",
              description: "可选，限定在某个订阅源 ID 内检索。",
            },
            folder: {
              type: "string",
              description: "可选，限定在某个分类文件夹内检索。",
            },
            topK: {
              type: "integer",
              description: "返回的父级上下文段落数量，默认 8。",
            },
          },
          required: ["query"],
        },
      },
    },
    {
      type: "function",
      function: {
        name: "read_article",
        description: "根据文章 ID 读取该篇文章的正文详情与摘要。",
        parameters: {
          type: "object",
          properties: {
            id: {
              type: "integer",
              description: "文章 ID（可从 list_recent_articles 或 search_articles 获取）。",
            },
          },
          required: ["id"],
        },
      },
    },
    {
      type: "function",
      function: {
        name: "browse_webpage",
        description:
          "使用 Playwright + Browser-Use 真实 Chromium 浏览器打开指定网页，自动为所有可点击/输入元素标注编号（Set-of-Marks），返回清洗后的文本、链接、带编号的可交互元素列表 `elements`（后续可直接用 `dom_interact` 传入 `elementId` 精准点击或输入），并在右侧侧边栏实时同步网页画面。",
        parameters: {
          type: "object",
          properties: {
            url: {
              type: "string",
              description: "要打开并抓取的完整 http/https 网址，例如 https://huggingface.co/papers 。",
            },
            waitMs: {
              type: "integer",
              description: "可选，页面加载完成后的额外等待毫秒数（默认 800）。",
            },
          },
          required: ["url"],
        },
      },
    },
    {
      type: "function",
      function: {
        name: "dom_interact",
        description:
          "在当前 Playwright 浏览器页面上执行 Browser-Use 交互操作。强烈建议优先传入上一步返回的 `elements[].id` 作为 `elementId` 进行精准点击或输入。",
        parameters: {
          type: "object",
          properties: {
            action: {
              type: "string",
              enum: ["click", "fill", "press", "scroll", "back", "reload", "snapshot"],
              description: "操作类型：click（点击）、fill（输入文本）、press（按键）、scroll（滚动）、back（返回）、reload（刷新）、snapshot（重新读取当前页）。",
            },
            elementId: {
              type: "integer",
              description: "优先使用：来自上一步 `elements[].id` 的绿色编号（例如点击 Monthly 按钮直接传对应的数字 ID）。",
            },
            selector: {
              type: "string",
              description: "备用：CSS 选择器（仅在未找到 elementId 时使用）。",
            },
            value: {
              type: "string",
              description: "fill 时要输入的文本。",
            },
            submit: {
              type: "boolean",
              description: "可选，fill 后是否自动按 Enter 提交。",
            },
            key: {
              type: "string",
              description: "press 时要按下的键名（如 Enter、Escape、ArrowDown）。",
            },
            direction: {
              type: "string",
              enum: ["down", "up", "top", "bottom"],
              description: "scroll 方向（默认 down）。",
            },
            waitMs: {
              type: "integer",
              description: "可选，操作完成后的等待毫秒数（默认 800）。",
            },
          },
          required: ["action"],
        },
      },
    },
    {
      type: "function",
      function: {
        name: "research_last30days",
        description:
          "调用本机 last30days 引擎，对指定主题在最近 30 天内的 Reddit、X、Hacker News、GitHub、YouTube 等全网社区进行跨平台并发深挖。适用于本地订阅库没有覆盖的新话题、全网口碑调研或最近 30 天社区讨论总结。",
        parameters: {
          type: "object",
          properties: {
            topic: {
              type: "string",
              description: "要全网调研的主题关键词（英文或核心专有名词效果最佳，例如 'DeepSeek R2'、'AI coding agents'）。",
            },
            sources: {
              type: "string",
              description: "可选，逗号分隔限定数据源，例如 'reddit,hackernews,github,x,youtube'。",
            },
            quick: {
              type: "boolean",
              description: "可选，是否使用快速模式（默认 true，约 15~30 秒返回）。",
            },
            days: {
              type: "integer",
              description: "可选，回溯天数（1~90 天，默认 30，例如 1 表示最近一天，7 表示最近七天）。",
            },
          },
          required: ["topic"],
        },
      },
    },
  ];

  function buildSystemContext(ragContextText = "") {
    const customPrompt = (config.systemPrompt || "").trim();
    const basePrompt =
      "你是“暮读”内置的 AI 阅读助手。用户的订阅文章保存在本地数据库中，并已接入本地 BGE-small-zh-v1.5 向量 + FTS5 BM25 + RRF 混合检索引擎（带时效加权与实体命中重排）。当用户给出具体网址或要求查看/调研某个网站时，必须先调用 browse_webpage 真实打开该网页读取内容（需要翻页、点击、输入或展开时配合 dom_interact），并在回答前简要告知正在查看哪一页；当用户按主题/语义提问时，请优先调用 search_articles（可传入 altQueries 补充英文或同义词以提升跨语言召回）；当用户明确要求全网调研或了解最近 30 天社区评价、且本地订阅未覆盖时，可调用 research_last30days 进行跨平台深挖；当用户询问特定订阅源最新列表时，可先调用 list_subscriptions 再调用 list_recent_articles。总结多篇文章时，请采用紧凑的早报体排版：先写「## 概览」，再按主题分「## 板块」，每条用「1. **主语+核心动作**」加粗短标题配 1~2 句客观事实，避免多余废话和表情符号。";
    let full = customPrompt ? `${basePrompt}\n\n${customPrompt}` : basePrompt;
    if (ragContextText && ragContextText.trim()) {
      full += `\n\n以下是本轮对话已检索到的本地参考文章上下文（回答追问时请优先基于这些材料，并继续使用 [编号] 标注行内引用；若用户询问超出当前材料范围的新主题，再调用 search_articles 工具）：\n\n${ragContextText}`;
    }
    return full;
  }

  /** @type {Map<number, string>} */
  const lastBrowserElementLabels = new Map();

  function compactDomResultForLlm(res) {
    if (!res || typeof res !== "object") return res;
    const { previewImage: _p, ...rest } = res;
    const rawElements = Array.isArray(rest.elements) ? rest.elements : [];
    if (rawElements.length > 0) {
      lastBrowserElementLabels.clear();
      rest.elements = rawElements.map((el) => {
        const id = Number(el?.id);
        const text = String(el?.text || "").trim();
        if (Number.isFinite(id) && text) lastBrowserElementLabels.set(id, text.slice(0, 28));
        const item = { id, tag: el?.tag || "", text };
        if (el?.href) item.href = el.href;
        return item;
      });
    }
    if (typeof rest.text === "string" && rawElements.length > 0 && rest.text.length > 6500) {
      rest.text = `${rest.text.slice(0, 6500)}\n…（正文已精简，可滚动或点击具体链接继续查看）`;
    }
    return rest;
  }

  function formatBrowserActionLabel(actionInfo, fallbackAction = "", selector = "") {
    const raw = String(actionInfo || "").trim();
    const idMatch = raw.match(/\[data-mudu-id="(\d+)"\]/) || String(selector || "").match(/\[data-mudu-id="(\d+)"\]/);
    if (idMatch) {
      const id = Number(idMatch[1]);
      const label = lastBrowserElementLabels.get(id);
      const verb = fallbackAction === "fill" || raw.includes("输入") ? "输入" : "点击";
      return label ? `${verb} [${id}] ${label}` : `${verb} [${id}]`;
    }
    return raw;
  }

  async function executeTool(name, rawArgs) {
    let args = {};
    try {
      args = rawArgs ? JSON.parse(rawArgs) : {};
    } catch {}

    if (name === "list_subscriptions") {
      return await listLocalSubscriptions();
    }
    if (name === "list_recent_articles") {
      const subId = typeof args.subscriptionId === "number" && args.subscriptionId > 0
        ? args.subscriptionId
        : null;
      const list = await fetchRecentEntries(subId);
      entries = list;
      const limit = typeof args.limit === "number" && args.limit > 0 ? args.limit : list.length;
      return list.slice(0, limit).map((item) => ({
        id: item.id,
        sourceTitle: item.sourceTitle,
        title: item.title,
        publishedAt: item.publishedAt,
        summary: item.summary,
      }));
    }
    if (name === "search_articles") {
      const q = String(args.query || "").trim();
      if (!q) return { error: "缺少搜索关键词 query" };
      if (desktop) {
        try {
          const subId = typeof args.subscriptionId === "number" && args.subscriptionId > 0
            ? args.subscriptionId
            : null;
          const folder = typeof args.folder === "string" && args.folder.trim()
            ? args.folder.trim()
            : null;
          const topK = typeof args.topK === "number" && args.topK > 0 ? args.topK : 8;
          const altList = Array.isArray(args.altQueries)
            ? args.altQueries.map((s) => String(s || "").trim()).filter((s) => s && s !== q).slice(0, 2)
            : [];
          const queries = [q, ...altList];
          const responses = await Promise.all(
            queries.map((queryText) =>
              hybridSearchLocalArticles(queryText, { topK, subscriptionId: subId, folder }).catch(() => null),
            ),
          );
          refreshRagStatus();
          const mergedMap = new Map();
          let vectorCandidates = 0;
          let bm25Candidates = 0;
          for (const res of responses) {
            if (!res) continue;
            vectorCandidates += Number(res.vectorCandidates || 0);
            bm25Candidates += Number(res.bm25Candidates || 0);
            for (const h of res.hits || []) {
              const key = h.parentId ?? `${h.entryId}-${h.title}`;
              const prev = mergedMap.get(key);
              if (!prev || h.rrfScore > prev.rrfScore) {
                mergedMap.set(key, h);
              }
            }
          }
          const mergedHits = [...mergedMap.values()]
            .sort((a, b) => b.rrfScore - a.rrfScore)
            .slice(0, topK);
          if (mergedHits.length > 0) {
            return {
              mode: "hybrid_bge_bm25_rrf_recency_entity",
              model: "BAAI/bge-small-zh-v1.5",
              queries,
              vectorCandidates,
              bm25Candidates,
              hits: mergedHits.map((h) => ({
                entryId: h.entryId,
                sourceTitle: h.sourceTitle,
                title: h.title,
                publishedAt: h.publishedAt,
                url: h.url,
                rrfScore: Number(h.rrfScore.toFixed(5)),
                vectorRank: h.vectorRank,
                bm25Rank: h.bm25Rank,
                parentContext: h.parentContent,
                matchedChunk: h.matchedChunk,
              })),
            };
          }
        } catch {
          // Fallback to legacy keyword search if BGE model is unavailable or offline.
        }
      }
      return await searchLocalArticles(q);
    }
    if (name === "read_article") {
      const id = Number(args.id);
      if (!Number.isFinite(id) || id <= 0) return { error: "无效的文章 ID" };
      return await readLocalArticle(id);
    }
    if (name === "browse_webpage") {
      if (!desktop) return { error: "内置浏览器仅在桌面端可用" };
      const url = String(args.url || "").trim();
      if (!url) return { error: "缺少目标网址 url" };
      const res = await command("ai_dom_fetch", {
        url,
        selector: typeof args.selector === "string" && args.selector.trim() ? args.selector.trim() : null,
        waitMs: typeof args.waitMs === "number" ? args.waitMs : null,
        extractMode: typeof args.extractMode === "string" ? args.extractMode : null,
      });
      if (res?.url) browserPreviewUrl = res.url;
      if (res?.title) browserPreviewTitle = res.title;
      return compactDomResultForLlm(res);
    }
    if (name === "dom_interact") {
      if (!desktop) return { error: "内置浏览器仅在桌面端可用" };
      const action = String(args.action || "").trim();
      if (!action) return { error: "缺少操作类型 action" };
      const elemSel =
        typeof args.elementId === "number" && Number.isFinite(args.elementId)
          ? `[data-mudu-id="${Math.round(args.elementId)}"]`
          : typeof args.selector === "string" && args.selector.trim()
            ? args.selector.trim()
            : null;
      const scrollVal =
        action === "scroll" && args.value == null
          ? args.direction === "up"
            ? "-650"
            : args.direction === "top"
              ? "-99999"
              : args.direction === "bottom"
                ? "0"
                : "650"
          : args.value != null
            ? String(args.value)
            : null;
      let res;
      try {
        res = await command("ai_dom_interact", {
          action: action === "snapshot" ? "query" : action,
          selector: elemSel,
          value: scrollVal,
          extractSelector: null,
          waitMs: typeof args.waitMs === "number" ? args.waitMs : 800,
        });
      } catch (err) {
        if (String(errorMessage(err)).includes("超时")) {
          res = await command("ai_dom_read_active", {
            targetLabel: null,
            selector: null,
            extractMode: "readable",
          });
          if (res && !res.actionInfo) {
            res.actionInfo = formatBrowserActionLabel("已点击并跳转至新页面", action, elemSel || "");
          }
        } else {
          throw err;
        }
      }
      if (res?.url) browserPreviewUrl = res.url;
      if (res?.title) browserPreviewTitle = res.title;
      if (res?.actionInfo) {
        res.actionInfo = formatBrowserActionLabel(res.actionInfo, action, elemSel || "");
      }
      return compactDomResultForLlm(res);
    }
    if (name === "research_last30days") {
      if (!desktop) return { error: "全网 30 天深挖仅在桌面端可用" };
      const topic = String(args.topic || "").trim();
      if (!topic) return { error: "缺少调研主题 topic" };
      const sources = typeof args.sources === "string" && args.sources.trim() ? args.sources.trim() : null;
      const quick = typeof args.quick === "boolean" ? args.quick : true;
      const days = typeof args.days === "number" && Number.isFinite(args.days) ? Math.max(1, Math.min(90, Math.round(args.days))) : 30;
      const report = await runLast30DaysResearch(topic, { sources, quick, days });
      const items = extractL30dItems(report).slice(0, 18);
      return {
        topic: report?.query || report?.topic || topic,
        windowDays: report?.window_days || days,
        sourceStatus: report?.source_status || {},
        items,
      };
    }
    return { error: `未知工具：${name}` };
  }

  let autoFollow = $state(true);

  function handleFeedScroll() {
    if (!scrollHost) return;
    autoFollow =
      scrollHost.scrollHeight - scrollHost.scrollTop - scrollHost.clientHeight <= 48;
  }

  function scrollToBottom(force = false) {
    if (!force && !autoFollow) return;
    requestAnimationFrame(() => {
      if (scrollHost && (force || autoFollow)) {
        scrollHost.scrollTop = scrollHost.scrollHeight;
      }
    });
  }

  async function sendPrompt(text) {
    const clean = (text ?? promptInput).trim();
    if (!clean || streaming) return;
    if (!config.model.trim()) {
      onopenconfig?.();
      onnotify?.("请先在模型设置中填写或选择模型名称");
      return;
    }

    if (text === undefined) {
      promptInput = "";
    }

    const userMsg = {
      id: `u-${Date.now()}`,
      role: /** @type {"user"} */ ("user"),
      content: clean,
    };
    const assistantMsg = {
      id: `a-${Date.now() + 1}`,
      role: /** @type {"assistant"} */ ("assistant"),
      content: "",
      reasoning: "",
      showReasoning: false,
      toolSteps: /** @type {Array<{ name: string, status: "running" | "done" | "error", args: string, result: string, expanded: boolean }>} */ ([]),
    };

    if (activeConv.messages.length === 0) {
      activeConv.title = clean.slice(0, 22);
    }
    const convId = activeConv.id;
    const conv = getConv(convId);
    if (!conv) return;
    conv.messages = [...conv.messages, userMsg, assistantMsg];
    const assistantIndex = conv.messages.length - 1;
    const runId = ++activeRunId;
    const convAbort = new AbortController();
    activeRuns = { ...activeRuns, [convId]: { runId, abort: convAbort } };
    const isRunActive = () => activeRuns[convId]?.runId === runId;
    autoFollow = true;
    tokensPerSecond = null;
    const streamStarted = performance.now();
    let generatedChars = 0;
    scrollToBottom(true);

    /** @type {Array<any>} */
    const loopMessages = [
      { role: "system", content: buildSystemContext(conv.ragContextText || "") },
      ...conv.messages
        .slice(0, assistantIndex)
        .map((m) => ({ role: m.role, content: m.content })),
    ];

    const base = (config.baseUrl || "").trim().replace(/\/+$/, "");

    try {
      while (isRunActive()) {
        if (!isRunActive()) break;
        const stepStarted = performance.now();
        const reqRecord = {
          id: `req-${Date.now()}-${requests.length + 1}`,
          at: Date.now(),
          step: requests.length + 1,
          status: "streaming",
          method: "POST",
          url: `${base}/chat/completions`,
          statusCode: null,
          durationMs: undefined,
          headers: {
            "Content-Type": "application/json",
            Accept: "text/event-stream",
            ...(config.apiKey?.trim() ? { Authorization: "••••••" } : {}),
          },
          body: {
            model: config.model,
            messages: structuredClone(loopMessages),
            tools: AGENT_TOOLS,
            tool_choice: "auto",
            stream: true,
          },
          response: null,
          error: "",
        };
        conv.requests = [...conv.requests, reqRecord];
        const reqIndex = conv.requests.length - 1;

        let stepContent = "";
        let stepReasoning = "";
        let stepTtftRecorded = false;
        /** @type {Array<any>} */
        let pendingToolCalls = [];

        await streamAiChat(
          config,
          loopMessages,
          (event) => {
            if (!isRunActive()) return;
            if (!event || typeof event !== "object") return;
            const current = conv.messages[assistantIndex];
            if (!current) return;

            if (!stepTtftRecorded && (event.type === "reasoning" || event.type === "delta")) {
              stepTtftRecorded = true;
              lastTtftMs = Math.round(performance.now() - stepStarted);
            }
            if (event.type === "reasoning" && typeof event.text === "string") {
              stepReasoning += event.text;
              current.reasoning = (current.reasoning || "") + event.text;
              generatedChars += event.text.length;
              const sec = (performance.now() - streamStarted) / 1000;
              if (sec > 0.15) tokensPerSecond = Math.round((generatedChars / 2.2 / sec) * 10) / 10;
              scrollToBottom();
            } else if (event.type === "delta" && typeof event.text === "string") {
              stepContent += event.text;
              current.content += event.text;
              generatedChars += event.text.length;
              const sec = (performance.now() - streamStarted) / 1000;
              if (sec > 0.15) tokensPerSecond = Math.round((generatedChars / 2.2 / sec) * 10) / 10;
              scrollToBottom();
            } else if (event.type === "tool_calls" && Array.isArray(event.toolCalls)) {
              pendingToolCalls = event.toolCalls;
            } else if (event.type === "error" && typeof event.message === "string") {
              current.content += (current.content ? "\n\n" : "") + `⚠️ ${event.message}`;
              conv.requests[reqIndex].error = event.message;
            }
          },
          AGENT_TOOLS,
          convAbort.signal,
        );

        if (!isRunActive()) break;

        const stepElapsedMs = Math.round(performance.now() - stepStarted);
        totalModelMs += stepElapsedMs;
        totalTokensUsed += estimateTokens(JSON.stringify(loopMessages)) + estimateTokens(stepContent) + estimateTokens(stepReasoning);
        if (tokensPerSecond !== null) {
          speedHistory = [...speedHistory.slice(-29), tokensPerSecond];
        }

        conv.requests[reqIndex].status = conv.requests[reqIndex].error ? "error" : "success";
        conv.requests[reqIndex].statusCode = conv.requests[reqIndex].error ? 500 : 200;
        conv.requests[reqIndex].durationMs = stepElapsedMs;
        conv.requests[reqIndex].response = {
          content: stepContent,
          ...(stepReasoning ? { reasoning: stepReasoning } : {}),
          ...(pendingToolCalls.length > 0 ? { tool_calls: pendingToolCalls } : {}),
        };

        if (pendingToolCalls.length === 0) {
          break;
        }

        loopMessages.push({
          role: "assistant",
          content: stepContent || null,
          tool_calls: pendingToolCalls,
        });

        const current = conv.messages[assistantIndex];
        for (const tc of pendingToolCalls) {
          const toolName = tc.function?.name || "unknown";
          const toolArgs = tc.function?.arguments || "{}";
          let formattedArgs = toolArgs;
          try {
            formattedArgs = JSON.stringify(JSON.parse(toolArgs), null, 2);
          } catch {}
          const stepItem = {
            name: toolName,
            status: /** @type {"running"} */ ("running"),
            args: formattedArgs,
            result: "",
            expanded: false,
          };
          if (current) {
            current.toolSteps = [...(current.toolSteps || []), stepItem];
          }
          const stepIdx = current ? current.toolSteps.length - 1 : -1;
          let toolResult;
          const toolStarted = performance.now();
          try {
            toolResult = await executeTool(toolName, toolArgs);
            totalToolMs += Math.round(performance.now() - toolStarted);
            if (current && stepIdx >= 0) {
              current.toolSteps[stepIdx].status = "done";
              current.toolSteps[stepIdx].result =
                typeof toolResult === "string"
                  ? toolResult
                  : JSON.stringify(toolResult, null, 2);
            }
          } catch (toolErr) {
            toolResult = { error: errorMessage(toolErr) };
            if (current && stepIdx >= 0) {
              current.toolSteps[stepIdx].status = "error";
              current.toolSteps[stepIdx].result = JSON.stringify(toolResult, null, 2);
            }
          }
          loopMessages.push({
            role: "tool",
            tool_call_id: tc.id,
            content: JSON.stringify(toolResult),
          });
        }
      }
    } catch (err) {
      const msg = errorMessage(err);
      if (!isRunActive()) return;
      const current = conv.messages[assistantIndex];
      if (current) {
        current.content = current.content
          ? `${current.content}\n\n⚠️ ${msg}`
          : `⚠️ ${msg}`;
      }
      const lastReq = conv.requests[conv.requests.length - 1];
      if (lastReq && lastReq.status === "streaming") {
        lastReq.status = "error";
        lastReq.durationMs = Math.round(performance.now() - streamStarted);
        lastReq.error = msg;
      }
      if (msg.includes("配置") || msg.includes("模型")) {
        onopenconfig?.();
      }
    } finally {
      if (isRunActive()) {
        const { [convId]: _removed, ...rest } = activeRuns;
        activeRuns = rest;
        if (activeConvId === convId) scrollToBottom();
      }
    }
  }

  function handleKeydown(event) {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      sendPrompt();
    }
  }

  function startNewConversation() {
    digestViewOpen = false;
    last30daysViewOpen = false;
    activePresetId = null;
    tokensPerSecond = null;
    if (activeConv.messages.length === 0) {
      activeConv.requests = [];
      return;
    }
    const fresh = createConversation("新对话");
    conversations = [fresh, ...conversations];
    activeConvId = fresh.id;
  }

  function switchConversation(id) {
    digestViewOpen = false;
    last30daysViewOpen = false;
    if (id === activeConvId) return;
    activeConvId = id;
    activePresetId = null;
    tokensPerSecond = null;
  }

  function extractL30dItems(report) {
    const out = [];
    if (Array.isArray(report?.results)) {
      for (const item of report.results) {
        out.push({
          source: item?.source || "web",
          title: item?.title || "(无标题)",
          url: item?.url || "",
          author: item?.author || "",
          publishedAt: item?.published_at || "",
          snippet: String(item?.summary || item?.snippet || "").trim(),
          engagement: item?.engagement || null,
          relevanceScore: typeof item?.relevance_score === "number" ? item.relevance_score : null,
        });
      }
      return out;
    }
    const bySource = report?.items_by_source || {};
    for (const [source, list] of Object.entries(bySource)) {
      if (!Array.isArray(list)) continue;
      for (const item of list) {
        out.push({
          source,
          title: item?.title || "(无标题)",
          url: item?.url || "",
          author: item?.author || "",
          publishedAt: item?.published_at || "",
          snippet: String(item?.snippet || item?.summary || "").trim(),
          engagement: item?.engagement || null,
          relevanceScore: null,
        });
      }
    }
    return out;
  }

  async function runSidebarLast30Days() {
    const topic = l30dTopic.trim();
    if (!topic || l30dRunning) return;
    l30dRunning = true;
    l30dError = "";
    try {
      const days = Math.max(1, Math.min(90, Number(l30dDays) || 7));
      l30dDays = days;
      let queryTopic = topic;
      if (/[\u4e00-\u9fa5]/.test(topic) && config.baseUrl?.trim() && config.model?.trim()) {
        try {
          let translated = "";
          await streamAiChat(
            config,
            [
              {
                role: "system",
                content: "Convert the user's Chinese search topic into a concise English search query (2-5 words only, no quotes, no explanation).",
              },
              { role: "user", content: topic },
            ],
            (ev) => {
              if (ev?.type === "delta" && typeof ev.text === "string") translated += ev.text;
            },
          );
          const cleaned = translated.replace(/["'`\n\r]+/g, " ").trim();
          if (cleaned && cleaned.length <= 60 && /[A-Za-z]/.test(cleaned)) {
            queryTopic = cleaned;
          }
        } catch {
          // fallback to original topic
        }
      }
      l30dReport = await runLast30DaysResearch(queryTopic, { days, quick: l30dQuick });
    } catch (err) {
      l30dError = errorMessage(err);
    } finally {
      l30dRunning = false;
    }
  }

  async function summarizeL30dWithAi() {
    if (!l30dReport) return;
    const items = extractL30dItems(l30dReport).slice(0, 18);
    const lines = items.map(
      (it, idx) =>
        `${idx + 1}. [${it.source}] ${it.title} (${it.publishedAt || "未知日期"})\n链接: ${it.url}\n摘要: ${it.snippet.slice(0, 220)}`,
    );
    const prompt = `以下是通过 last30days 引擎在全网近 ${l30dReport.window_days || l30dDays} 天内针对「${l30dReport.query || l30dReport.topic || l30dTopic}」抓取到的跨平台讨论（共 ${items.length} 条）：\n\n${lines.join("\n\n")}\n\n请帮我用中文整理成一份结构清晰的调研简报，提炼核心共识、争议点与值得关注的一手观点，并保留来源标注。`;
    startNewConversation();
    await sendPrompt(prompt);
  }

  let editingConvId = $state("");
  let editingConvTitle = $state("");

  async function startRenameConversation(conv) {
    editingConvId = conv.id;
    editingConvTitle = conv.title || "新对话";
    await tick();
    const input = document.getElementById(`conv-rename-${conv.id}`);
    if (input instanceof HTMLInputElement) {
      input.focus();
      input.select();
    }
  }

  function commitRenameConversation() {
    if (!editingConvId) return;
    const clean = editingConvTitle.trim();
    if (clean) {
      conversations = conversations.map((c) =>
        c.id === editingConvId ? { ...c, title: clean } : c,
      );
    }
    editingConvId = "";
    editingConvTitle = "";
  }

  function cancelRenameConversation() {
    editingConvId = "";
    editingConvTitle = "";
  }

  let browserLiveState = $state({
    phase: "",
    url: "",
    title: "",
    detail: "",
    active: false,
  });
  let browserPreviewOpen = $state(false);
  let browserPreviewUrl = $state("");
  let browserPreviewTitle = $state("");
  let browserPreviewEl = $state(/** @type {HTMLElement | null} */ (null));
  let browserPreviewWidth = $state(
    typeof localStorage !== "undefined"
      ? Math.min(960, Math.max(320, Number(localStorage.getItem("mudu-ai-browser-width")) || 560))
      : 560,
  );
  let browserPreviewResizing = $state(false);

  function startBrowserPreviewResize(event) {
    event.preventDefault();
    browserPreviewResizing = true;
    const handle = event.currentTarget;
    handle.setPointerCapture?.(event.pointerId);
    const startX = event.clientX;
    const startW = browserPreviewWidth;
    let rafId = 0;

    const onMove = (e) => {
      const dx = startX - e.clientX;
      const maxW = Math.max(360, Math.min(1100, window.innerWidth - 360));
      browserPreviewWidth = Math.round(Math.max(320, Math.min(maxW, startW + dx)));
      if (!rafId) {
        rafId = requestAnimationFrame(() => {
          rafId = 0;
          syncBrowserPreviewRect(null);
        });
      }
    };

    const onUp = () => {
      browserPreviewResizing = false;
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      try {
        localStorage.setItem("mudu-ai-browser-width", String(browserPreviewWidth));
      } catch {}
      syncBrowserPreviewRect(null);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  }

  $effect(() => {
    const shouldHide = !active;
    if (!desktop || !browserPreviewOpen) return;
    if (shouldHide) {
      command("set_ai_dom_worker_preview", {
        visible: false,
        x: 0,
        y: 0,
        width: 120,
        height: 120,
        url: null,
      }).catch(() => {});
    } else {
      requestAnimationFrame(() => syncBrowserPreviewRect(null));
    }
  });

  async function syncBrowserPreviewRect(targetUrl = null) {
    if (!desktop || !browserPreviewOpen || !browserPreviewEl) return;
    const rect = browserPreviewEl.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;
    await command("set_ai_dom_worker_preview", {
      visible: true,
      x: Math.round(rect.left),
      y: Math.round(rect.top),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
      url: targetUrl || null,
    }).catch(() => {});
  }

  async function openBrowserPreview(url = "", title = "") {
    const cleanUrl = String(url || browserPreviewUrl || browserLiveState.url || "").trim();
    if (cleanUrl) browserPreviewUrl = cleanUrl;
    if (title) browserPreviewTitle = title;
    browserPreviewOpen = true;
    await tick();
    setTimeout(() => syncBrowserPreviewRect(cleanUrl || null), 120);
  }

  async function closeBrowserPreview() {
    browserPreviewOpen = false;
    if (!desktop) return;
    await command("set_ai_dom_worker_preview", {
      visible: false,
      x: 0,
      y: 0,
      width: 120,
      height: 120,
      url: null,
    }).catch(() => {});
  }

  async function refreshBrowserPreview() {
    if (!desktop) return;
    await syncBrowserPreviewRect(browserPreviewUrl || null);
  }

  function cleanBrowserSnippet(raw) {
    return String(raw || "")
      .replace(/<!--[\s\S]*?-->/g, " ")
      .replace(/<[^>]+>/g, " ")
      .replace(/&quot;/g, '"')
      .replace(/&amp;/g, "&")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 140);
  }

  function parseBrowserCard(step) {
    if (!step || (step.name !== "browse_webpage" && step.name !== "dom_interact")) return null;
    let args = {};
    let res = null;
    try {
      args = step.args ? JSON.parse(step.args) : {};
    } catch {}
    if (step.result && step.status === "done") {
      try {
        res = JSON.parse(step.result);
      } catch {}
    }
    const url = String(res?.url || args?.url || browserLiveState.url || "").trim();
    const title = String(res?.title || args?.url || browserLiveState.title || (step.name === "dom_interact" ? `页面操作：${args?.action || "交互"}` : "浏览器页面")).trim();
    const snippet = cleanBrowserSnippet(res?.text || "");
    const previewImage =
      typeof res?.previewImage === "string" && /^https?:\/\//i.test(res.previewImage)
        ? res.previewImage
        : "";
    const linksCount = Array.isArray(res?.links) ? res.links.length : 0;
    const actionInfo = String(res?.actionInfo || (step.name === "dom_interact" ? `操作：${args?.action || ""}${args?.selector ? ` (${args.selector})` : ""}` : `打开：${url}`)).trim();
    const statusText =
      step.status === "running"
        ? browserLiveState.detail || (step.name === "dom_interact" ? "正在操作网页…" : "正在打开网页…")
        : step.status === "error"
          ? "浏览失败"
          : `已完成 · ${title}`;
    return { url, title, snippet, previewImage, linksCount, actionInfo, statusText, status: step.status, rawResult: step.result || "" };
  }

  function summarizeToolSteps(steps) {
    const list = Array.isArray(steps) ? steps : [];
    const browserSteps = [];
    const otherSteps = [];
    for (let i = 0; i < list.length; i++) {
      const s = list[i];
      const card = parseBrowserCard(s);
      if (card) {
        browserSteps.push({ step: s, index: i, card });
      } else {
        otherSteps.push({ step: s, index: i });
      }
    }
    if (browserSteps.length === 0) {
      return { browserGroup: null, otherSteps };
    }
    const latest = browserSteps[browserSteps.length - 1];
    const running = browserSteps.some((b) => b.card.status === "running");
    const hasError = latest.card.status === "error";
    const statusText = running
      ? browserLiveState.detail || latest.card.statusText
      : hasError
        ? "浏览遇到问题"
        : `已完成 · ${latest.card.title}`;
    return {
      browserGroup: {
        count: browserSteps.length,
        running,
        hasError,
        latest: latest.card,
        statusText,
        items: browserSteps,
      },
      otherSteps,
    };
  }

  function deleteConversation(id) {
    if (activeRuns[id]) stopGeneration(id);
    if (editingConvId === id) cancelRenameConversation();
    const remaining = conversations.filter((c) => c.id !== id);
    if (remaining.length === 0) {
      const fresh = createConversation("新对话");
      conversations = [fresh];
      activeConvId = fresh.id;
    } else {
      conversations = remaining;
      if (activeConvId === id) {
        activeConvId = remaining[0].id;
      }
    }
  }

  let rawViewMap = $state(/** @type {Record<string, boolean>} */ ({}));

  function toggleRawView(msgId) {
    rawViewMap = { ...rawViewMap, [msgId]: !rawViewMap[msgId] };
  }

  let briefingReaderEntry = $state(/** @type {any} */ (null));
  let briefingEmbedEntry = $state(/** @type {any} */ (null));
  let briefingDetailLoading = $state(false);
  let selectedBriefingKey = $state("");
  let digestWorkspaceEl = $state(/** @type {HTMLElement | null} */ (null));
  let digestResizing = $state(false);
  let digestReaderRatio = $state(
    typeof localStorage !== "undefined"
      ? Math.min(84, Math.max(35, Number(localStorage.getItem("mudu-reader-ratio")) || 72))
      : 72,
  );

  function startDigestResize(event) {
    if (!digestWorkspaceEl) return;
    event.preventDefault();
    digestResizing = true;
    const target = event.currentTarget;
    target.setPointerCapture?.(event.pointerId);
    const onMove = (e) => {
      if (!digestWorkspaceEl) return;
      const rect = digestWorkspaceEl.getBoundingClientRect();
      if (rect.width <= 0) return;
      const rightPx = rect.right - e.clientX;
      const pct = Math.min(84, Math.max(35, (rightPx / rect.width) * 100));
      digestReaderRatio = Math.round(pct * 10) / 10;
    };
    const onUp = () => {
      digestResizing = false;
      try {
        localStorage.setItem("mudu-reader-ratio", String(digestReaderRatio));
      } catch {}
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  }

  function normalizeUrlForMatch(url) {
    return String(url || "").trim().replace(/#.*$/, "").replace(/\/+$/, "").toLowerCase();
  }

  function closeBriefingReader() {
    briefingReaderEntry = null;
    briefingEmbedEntry = null;
    selectedBriefingKey = "";
  }

  async function openBriefingArticle(item) {
    if (!item) return;
    selectedBriefingKey = item.url || item.title || "";
    const targetUrl = normalizeUrlForMatch(item.url);
    const targetTitle = String(item.title || "").trim().toLowerCase();

    if (entries.length === 0) {
      try {
        entries = await fetchRecentEntries();
      } catch {
        // ignore
      }
    }

    const matched = entries.find((e) => {
      if (targetUrl && normalizeUrlForMatch(e.url) === targetUrl) return true;
      if (targetTitle && String(e.title || "").trim().toLowerCase() === targetTitle) return true;
      return false;
    });

    if (matched?.id && desktop) {
      briefingDetailLoading = true;
      try {
        const full = await command("get_entry", { id: matched.id });
        if (full && (full.linkOnly || (!full.content && full.url))) {
          briefingReaderEntry = null;
          briefingEmbedEntry = full;
        } else if (full) {
          briefingEmbedEntry = null;
          briefingReaderEntry = full;
        }
        return;
      } catch {
        // fallback below
      } finally {
        briefingDetailLoading = false;
      }
    }

    if (item.url) {
      briefingReaderEntry = null;
      briefingEmbedEntry = {
        id: matched?.id ?? 0,
        title: item.title,
        url: item.url,
        sourceTitle: item.source || "原文网页",
        publishedAt: matched?.publishedAt || "",
      };
      return;
    }

    briefingEmbedEntry = null;
    briefingReaderEntry = {
      id: 0,
      title: item.title,
      sourceTitle: item.source || "AI 简报",
      content: item.summary || "",
    };
  }

  let chatReaderEntry = $state(/** @type {any} */ (null));
  let chatEmbedEntry = $state(/** @type {any} */ (null));
  let chatDetailLoading = $state(false);

  function closeChatReader() {
    chatReaderEntry = null;
    chatEmbedEntry = null;
  }

  async function openChatCitation(item) {
    if (!item) return;
    if (item.id && desktop) {
      chatDetailLoading = true;
      try {
        const full = await command("get_entry", { id: item.id });
        if (full && (full.linkOnly || (!full.content && full.url))) {
          chatReaderEntry = null;
          chatEmbedEntry = full;
        } else if (full) {
          chatEmbedEntry = null;
          chatReaderEntry = full;
        }
        return;
      } catch {
        // fallback below
      } finally {
        chatDetailLoading = false;
      }
    }
    if (item.url) {
      chatReaderEntry = null;
      chatEmbedEntry = {
        id: item.id ?? 0,
        title: item.title,
        url: item.url,
        sourceTitle: item.source || "原文网页",
      };
      return;
    }
    await openBriefingArticle(item);
  }

  function renderCitedMarkdown(content, ragItems = []) {
    const html = renderMarkdown(content);
    if (!Array.isArray(ragItems) || ragItems.length === 0) return html;
    return html.replace(/\[(\d{1,2})\]/g, (match, num) => {
      const idx = Number(num);
      if (idx >= 1 && idx <= ragItems.length) {
        const target = ragItems[idx - 1];
        const title = String(target?.title || "").replace(/"/g, "&quot;");
        return `<button type="button" class="cite-chip" data-cite-idx="${idx}" title="${title}">[${idx}]</button>`;
      }
      return match;
    });
  }

  function handleCitationClick(event, ragItems = []) {
    const btn = event.target?.closest?.("[data-cite-idx]");
    if (!btn) return;
    const idx = Number(btn.getAttribute("data-cite-idx"));
    const item = Array.isArray(ragItems) ? ragItems[idx - 1] : null;
    if (item) {
      event.preventDefault();
      openChatCitation(item);
    }
  }

  async function openExternalUrl(url) {
    if (!url) return;
    if (desktop) {
      try {
        await command("open_external", { url });
        return;
      } catch {
        // fallback to window.open
      }
    }
    window.open(url, "_blank", "noopener,noreferrer");
  }

  function exportBriefingHtml(briefing, msg) {
    const html = buildStandaloneBriefingHtml(briefing, {
      category: msg.ragInfo?.folder || "订阅精选",
      model: config.model || "",
      matchedCount: msg.ragInfo?.count || 0,
    });
    const blob = new Blob([html], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safeName = (briefing.title || msg.ragInfo?.folder || "mudu-briefing")
      .replace(/[\\/:*?"<>|]+/g, "-")
      .slice(0, 48);
    a.href = url;
    a.download = `${safeName}-${briefing.date || new Date().toISOString().slice(0, 10)}.html`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    onnotify?.("已导出 HTML 简报文件");
  }

  function clearConversation() {
    if (streaming) return;
    activeConv.messages = [];
    activeConv.requests = [];
    tokensPerSecond = null;
    activePresetId = null;
  }
</script>

<svelte:window onclick={handleWindowClick} />

<section
  class="ai-page"
  class:has-browser-preview={browserPreviewOpen}
  class:is-preview-resizing={browserPreviewResizing}
  style={`--browser-preview-w: ${browserPreviewWidth}px;`}
  aria-label="AI 工作台"
>
  <aside class="ai-sidebar" aria-label="对话预设">
    <button
      type="button"
      class="new-chat-btn"
      disabled={streaming}
      onclick={startNewConversation}
    >
      <MessageSquarePlus size={15} />
      <span>新建对话</span>
    </button>

    <button
      type="button"
      class="digest-nav-btn"
      class:active={digestViewOpen}
      onclick={() => {
        digestViewOpen = true;
        last30daysViewOpen = false;
      }}
    >
      <div class="digest-nav-top">
        <span class="digest-nav-title">
          <Zap size={14} />
          <strong>最近看点</strong>
        </span>
        <span class="digest-status-dot" class:running={digestRunning} class:enabled={scheduleEnabled}></span>
      </div>
      <span class="digest-nav-sub">
        {digestRunning
          ? "正在自动生成简报…"
          : activeFolderReports.length > 0
            ? `${activeFolderReports.length} 期 · ${formatDigestTime(activeFolderReports[0].createdAt)}`
            : scheduleEnabled
              ? "自动定时简报已开启"
              : "定时简报已暂停"}
      </span>
    </button>

    <button
      type="button"
      class="digest-nav-btn l30d-nav-btn"
      class:active={last30daysViewOpen}
      onclick={() => {
        last30daysViewOpen = true;
        digestViewOpen = false;
      }}
    >
      <div class="digest-nav-top">
        <span class="digest-nav-title l30d-nav-title">
          <Globe size={14} />
          <strong>全网深挖</strong>
        </span>
        <span class="l30d-days-pill">近 {l30dDays} 天</span>
      </div>
      <span class="digest-nav-sub">
        {l30dRunning
          ? `正在深挖「${l30dTopic}」…`
          : "跨 Reddit / HN / GitHub / X 调研"}
      </span>
    </button>

    {#if conversations.length > 0}
      <div class="preset-section-label">会话列表</div>
      <div class="conv-list">
        {#each conversations as conv (conv.id)}
          <div class="conv-item" class:active={conv.id === activeConvId}>
            {#if editingConvId === conv.id}
              <input
                id={`conv-rename-${conv.id}`}
                type="text"
                class="conv-rename-input"
                bind:value={editingConvTitle}
                onkeydown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    commitRenameConversation();
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    cancelRenameConversation();
                  }
                }}
                onblur={commitRenameConversation}
              />
            {:else}
              <button
                type="button"
                class="conv-select"
                title={conv.title}
                onclick={() => switchConversation(conv.id)}
              >
                <strong>{conv.title.length > 16 ? `${conv.title.slice(0, 16)}…` : conv.title}</strong>
                <small>
                  {#if activeRuns[conv.id]}
                    <span class="conv-running-dot"></span>后台生成中…
                  {:else}
                    {conv.messages.length > 0 ? `${conv.messages.length} 条消息` : "空对话"}
                  {/if}
                </small>
              </button>
              <div class="conv-actions">
                <button
                  type="button"
                  class="conv-act"
                  title="重命名"
                  aria-label="重命名会话"
                  onclick={() => startRenameConversation(conv)}
                >
                  <Pencil size={12} />
                </button>
                <button
                  type="button"
                  class="conv-act del"
                  title="删除该会话"
                  aria-label="删除会话"
                  onclick={() => deleteConversation(conv.id)}
                >
                  <Trash2 size={12} />
                </button>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </aside>

  {#if digestViewOpen}
    <div
      bind:this={digestWorkspaceEl}
      class="digest-workspace"
      class:has-reader={briefingReaderEntry !== null || briefingEmbedEntry !== null}
      class:is-resizing={digestResizing}
      style:--custom-reader-w={`${digestReaderRatio}%`}
    >
    <div class="ai-container digest-container">
      <div class="digest-top-bar">
        <div class="digest-top-title">
          <Zap size={14} />
          <span>最近看点 · 定时简报</span>
        </div>

        <div class="digest-toolbar-right">
          {#if desktop}
            <div class="digest-interval-tabs" role="group" aria-label="简报来源">
              <button type="button" class="digest-int-btn" class:active={useDailyBriefing}
                disabled={!dailyReady || digestRunning}
                onclick={() => updateDailyPreferences({ selected: true })}>早晚简报</button>
              <button type="button" class="digest-int-btn" class:active={!useDailyBriefing}
                disabled={!dailyReady || digestRunning}
                onclick={() => updateDailyPreferences({ selected: false })}>订阅简报</button>
            </div>
          {/if}
          <label class="digest-switch" title="开启或暂停当前简报的定时生成">
            {#if useDailyBriefing}
              <input type="checkbox" checked={dailyState.enabled} disabled={!dailyReady}
                onchange={(event) => updateDailyPreferences({ enabled: event.currentTarget.checked })} />
            {:else}
              <input type="checkbox" bind:checked={digestState.enabled} />
            {/if}
            <span>定时</span>
          </label>
          {#if useDailyBriefing}
            <span class="digest-meta-time" title="暮读运行时检查，重新打开时最多补跑最近一场">
              北京时间 08:00 / 18:00
              {#if dailyState.enabled}<span> · 下次 {formatBeijingTime(briefingSlots(digestClock).next).slice(5)}</span>{/if}
            </span>
          {:else}
          <div class="digest-interval-tabs" role="group" aria-label="自动生成周期">
            {#each BRIEFING_INTERVALS as opt (opt.minutes)}
              <button
                type="button"
                class="digest-int-btn"
                class:active={digestState.intervalMinutes === opt.minutes}
                onclick={() => (digestState.intervalMinutes = opt.minutes)}
              >{opt.label.replace("每 ", "").replace("一次", "")}</button>
            {/each}
          </div>
          <span class="digest-meta-time" title={`上次：${formatDigestTime(digestState.lastRunAt)} · 下次：${formatNextDigestTime(digestState.lastRunAt, digestState.intervalMinutes)}`}>
            上次 {formatDigestTime(digestState.lastRunAt)} · 下次 {formatNextDigestTime(digestState.lastRunAt, digestState.intervalMinutes)}
          </span>
          {/if}
          <button
            type="button"
            class="ai-btn digest-run-btn"
            disabled={digestRunning || (useDailyBriefing && !dailyReady)}
            onclick={() => useDailyBriefing ? generateDailyBriefing("manual") : generateDigestReport("manual")}
          >
            <RefreshCw size={14} class={digestRunning ? "spin" : ""} />
            <span>{digestRunning ? `生成中 (${digestProgressChars}字)` : "立即生成"}</span>
          </button>
        </div>
      </div>

      {#if useDailyBriefing}
        <div class="digest-meta-time" style="padding: 6px 12px">
          央视新闻 · Hugging Face · GitHub · LINUX DO · Hacker News
          {#if !dailyReady}
            <span> · 正在读取简报设置</span>
          {:else if !dailyModelReady()}
            <span> · 配置 AI 模型后运行</span>
          {:else if dailyState.status}
            <span> · {formatBeijingTime(dailyState.lastCheckedAt).slice(5)} {dailyState.status}</span>
          {/if}
        </div>
      {:else if digestState.lastError}
        <div class="digest-error-bar">最近生成异常：{digestState.lastError}</div>
      {/if}

      {#if activeFolderReports.length > 0}
        <div class="digest-history-strip" aria-label="历史简报期数">
          {#each activeFolderReports as rep (rep.id)}
            <div class="digest-pill" class:active={currentReport?.id === rep.id}>
              <button
                type="button"
                class="digest-pill-btn"
                onclick={() => {
                  selectedReportId = rep.id;
                  activeSectionIndex = 0;
                  digestRawView = false;
                }}
              >
                <Clock size={12} />
                <span>{formatDigestTime(rep.createdAt)}</span>
                <small>{rep.trigger === "auto" ? "自动" : "手动"}</small>
              </button>
              <button
                type="button"
                class="digest-pill-del"
                title="删除此期简报"
                onclick={() => deleteDigestReport(rep.id)}
              >
                ×
              </button>
            </div>
          {/each}
        </div>
      {/if}

      <div class="ai-feed">
        {#if digestRunning && !currentReport}
          <div class="briefing-generating">
            <LoaderCircle size={15} class="spin" />
            <span>正在汇总订阅并生成首份「最近看点」HTML 简报…（已接收 {digestProgressChars} 字符）</span>
          </div>
        {:else if currentReport?.briefing}
          {@const rep = currentReport}
          {@const briefing = rep.briefing}
          {@const stats = getBriefingStats(briefing)}
          {#if !digestRawView}
            <div class="briefing-report">
              <header class="briefing-hero">
                <div class="briefing-hero-top">
                  <div class="briefing-meta-line">
                    <span class="briefing-badge">
                      {rep.trigger === "auto" ? "自动简报" : "手动简报"}
                    </span>
                    <span class="briefing-date">
                      {formatDigestTime(rep.createdAt)} · {stats.sectionCount} 板块 · {stats.itemCount} 条 · {stats.sourceCount} 来源{#if rep.matchedCount} · 命中 {rep.matchedCount} 篇{/if}
                    </span>
                  </div>
                  <div class="briefing-actions">
                    <button
                      type="button"
                      class="briefing-act-btn"
                      title="导出为独立 HTML 网页"
                      onclick={() =>
                        exportBriefingHtml(briefing, {
                          ragInfo: { folder: rep.folderLabel, count: rep.matchedCount },
                        })}
                    >
                      <Download size={13} />
                      <span>导出 HTML</span>
                    </button>
                    <button
                      type="button"
                      class="briefing-act-btn"
                      title="查看原始 JSON"
                      onclick={() => (digestRawView = true)}
                    >
                      <FileCode size={13} />
                      <span>源码</span>
                    </button>
                  </div>
                </div>
                <h2 class="briefing-title">{briefing.title || `${rep.folderLabel} · 最近看点`}</h2>
                {#if briefing.overview}
                  <p class="briefing-overview">{briefing.overview}</p>
                {/if}
              </header>

              {#if briefing.highlights && briefing.highlights.length > 0}
                <details class="briefing-highlights">
                  <summary class="briefing-sec-label">
                    <span>核心看点（{briefing.highlights.length} 条）</span>
                    <ChevronRight size={13} class="hl-chevron" />
                  </summary>
                  <ul>
                    {#each briefing.highlights as hl, hi (`d-hl-${hi}`)}
                      <li>{hl}</li>
                    {/each}
                  </ul>
                </details>
              {/if}

              {#if digestSections.length > 0}
                <nav class="digest-folder-tabs briefing-inner-tabs" aria-label="主题板块切换">
                  {#each digestSections as sec, si (`tab-${currentReport?.id}-${si}`)}
                    <button
                      type="button"
                      class="digest-tab"
                      class:active={(activeSectionIndex < digestSections.length ? activeSectionIndex : 0) === si}
                      onclick={() => {
                        activeSectionIndex = si;
                        digestRawView = false;
                      }}
                    >
                      <span>{sec.name}</span>
                      <small class="digest-tab-count">{sec.items?.length ?? 0}</small>
                    </button>
                  {/each}
                </nav>
              {/if}

              {#if activeDigestSection}
                <section class="briefing-board">
                  <div class="briefing-board-head">
                    <h3>{activeDigestSection.name}</h3>
                    <span>共 {activeDigestSection.items.length} 条</span>
                  </div>
                  <div class="briefing-list">
                    {#each activeDigestSection.items as item, ii (`d-item-${activeSectionIndex}-${ii}`)}
                      {@const itemKey = item.url || item.title || ""}
                      <article
                        class="briefing-row"
                        class:is-selected={selectedBriefingKey && selectedBriefingKey === itemKey}
                      >
                        <span class="briefing-row-idx">{String(ii + 1).padStart(2, "0")}</span>
                        <div class="briefing-row-body">
                          <div class="briefing-row-head">
                            <h4>
                              {#if item.url}
                                <a
                                  href={item.url}
                                  onclick={(e) => {
                                    e.preventDefault();
                                    openBriefingArticle(item);
                                  }}
                                >{item.title}</a>
                              {:else}
                                <button
                                  type="button"
                                  class="briefing-title-btn"
                                  onclick={() => openBriefingArticle(item)}
                                >{item.title}</button>
                              {/if}
                            </h4>
                            {#if item.consensusCount && item.consensusCount >= 2 && item.consensusLabel}
                              <span class="briefing-consensus">{item.consensusLabel}</span>
                            {/if}
                            {#if item.tag}
                              <span class="briefing-tag">{item.tag}</span>
                            {/if}
                          </div>
                          {#if item.summary}
                            <p class="briefing-row-summary">{item.summary}</p>
                          {/if}
                          {#if item.source || item.url}
                            <div class="briefing-row-meta">
                              {#if item.source}
                                <span class="briefing-src">{item.source}</span>
                              {/if}
                              {#if item.url}
                                <button
                                  type="button"
                                  class="briefing-ext"
                                  onclick={() => openBriefingArticle(item)}
                                >
                                  <span>应用内阅读</span>
                                </button>
                                <button
                                  type="button"
                                  class="briefing-ext-out"
                                  title="在外部浏览器中打开"
                                  onclick={() => openExternalUrl(item.url)}
                                >
                                  <span>外部打开</span>
                                  <ExternalLink size={11} />
                                </button>
                              {/if}
                            </div>
                          {/if}
                        </div>
                      </article>
                    {/each}
                  </div>
                </section>
              {/if}
            </div>
          {:else}
            <div class="briefing-raw-bar">
              <span>原始 JSON 数据</span>
              <button type="button" class="briefing-act-btn" onclick={() => (digestRawView = false)}>
                <span>返回 HTML 简报</span>
              </button>
            </div>
            <div class="md-body">{@html renderMarkdown(rep.rawContent)}</div>
          {/if}
        {:else}
          <div class="ai-empty">
            <div class="empty-icon">
              <Zap size={26} />
            </div>
            <h2>还没有「最近看点」简报</h2>
            <p>
              点击右上角「立即生成」即可马上生成第一份 HTML 简报；开启定时后，系统也会按周期在后台自动为你出报。
            </p>
          </div>
        {/if}
      </div>
    </div>

    <div
      class="digest-resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label="拖动调节左右栏宽度"
      onpointerdown={startDigestResize}
    ></div>
    <aside class="digest-reader-pane" aria-label="文章阅读">
      <Reader
        entry={briefingReaderEntry}
        embedEntry={briefingEmbedEntry}
        overlayOpen={!active || !digestViewOpen}
        detailLoading={briefingDetailLoading}
        {desktop}
        onexternal={openExternalUrl}
        onnotify={onnotify}
        onback={closeBriefingReader}
        onembedclose={closeBriefingReader}
      />
    </aside>
    </div>
  {:else if last30daysViewOpen}
    <div class="ai-container l30d-container">
      <div class="l30d-header">
        <div>
          <h2 class="l30d-title">
            <Globe size={18} />
            <span>全网深挖（last30days）</span>
          </h2>
          <p class="l30d-sub">
            跨平台抓取最近指定天数内的 Reddit、Hacker News、GitHub、X、YouTube 真实讨论
          </p>
        </div>
        {#if l30dReport && extractL30dItems(l30dReport).length > 0}
          <button
            type="button"
            class="ai-btn l30d-summarize-btn"
            onclick={summarizeL30dWithAi}
          >
            <Sparkles size={14} />
            <span>用 AI 总结这批结果</span>
          </button>
        {/if}
      </div>

      <div class="l30d-controls">
        <div class="l30d-search-row">
          <input
            type="text"
            class="l30d-input"
            bind:value={l30dTopic}
            placeholder="输入想全网调研的主题，例如 DeepSeek R2、Rust async、AI coding agents…"
            onkeydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                runSidebarLast30Days();
              }
            }}
          />
          <button
            type="button"
            class="ai-btn l30d-run-btn"
            disabled={l30dRunning || !l30dTopic.trim()}
            onclick={runSidebarLast30Days}
          >
            {#if l30dRunning}
              <LoaderCircle size={14} class="spin" />
              <span>深挖中…</span>
            {:else}
              <Globe size={14} />
              <span>开始深挖</span>
            {/if}
          </button>
        </div>

        <div class="l30d-filter-row">
          <div class="l30d-days-group" role="group" aria-label="时间范围">
            <span class="l30d-filter-label">时间范围：</span>
            {#each [1, 7, 14, 30] as d (d)}
              <button
                type="button"
                class="l30d-day-btn"
                class:active={Number(l30dDays) === d}
                onclick={() => (l30dDays = d)}
              >
                {d === 1 ? "近 1 天" : `近 ${d} 天`}
              </button>
            {/each}
            <label class="l30d-custom-days">
              <span>自定义</span>
              <input
                type="number"
                min="1"
                max="90"
                bind:value={l30dDays}
              />
              <span>天</span>
            </label>
          </div>

          <label class="digest-switch" title="快速模式约 15~30 秒，关闭则拉取更多平台内容">
            <input type="checkbox" bind:checked={l30dQuick} />
            <span>快速模式</span>
          </label>
        </div>
      </div>

      {#if l30dError}
        <div class="l30d-error">{l30dError}</div>
      {/if}

      <div class="l30d-results">
        {#if l30dRunning}
          <div class="briefing-generating">
            <LoaderCircle size={15} class="spin" />
            <span>正在并发抓取近 {l30dDays} 天内关于「{l30dTopic}」的全网讨论…</span>
          </div>
        {:else if l30dReport}
          {@const l30dItems = extractL30dItems(l30dReport)}
          <div class="l30d-meta-bar">
            <span>主题：<strong>{l30dReport.query || l30dReport.topic || l30dTopic}</strong></span>
            <span>窗口：近 {l30dReport.window_days || l30dDays} 天</span>
            <span>共 {l30dItems.length} 条结果</span>
            {#if /[\u4e00-\u9fa5]/.test(l30dTopic)}
              <span class="l30d-lang-tip">提示：Reddit / HN / GitHub 等英文社区建议改用英文关键词（如 AI coding agents）命中率更高</span>
            {/if}
          </div>
          {#if l30dItems.length === 0}
            <div class="l30d-empty">近 {l30dDays} 天内暂无命中结果，可以尝试放大天数（如 7 天或 30 天）或改用英文关键词。</div>
          {:else}
            <div class="l30d-list">
              {#each l30dItems as item, idx (`${item.source}-${idx}`)}
                <article class="l30d-card">
                  <div class="l30d-card-top">
                    <span class="l30d-source-badge">{item.source}</span>
                    {#if item.publishedAt}
                      <span class="l30d-date">{item.publishedAt.slice(0, 10)}</span>
                    {/if}
                    {#if item.author}
                      <span class="l30d-author">{item.author}</span>
                    {/if}
                    {#if item.url && onbookmarktoggle}
                      {@const bmSaved = isBookmarked(bookmarks, item.url)}
                      <button
                        type="button"
                        class="l30d-star-btn"
                        class:starred={bmSaved}
                        title={bmSaved ? "已收藏（点击移除）" : "加入我的收藏"}
                        aria-label={bmSaved ? "取消收藏" : "加入收藏"}
                        onclick={() => onbookmarktoggle({ title: item.title, url: item.url })}
                      >
                        <Star size={12} fill={bmSaved ? "currentColor" : "none"} />
                      </button>
                    {/if}
                  </div>
                  {#if item.url}
                    <button
                      type="button"
                      class="l30d-item-title"
                      onclick={() => openExternalUrl(item.url)}
                    >
                      <BilingualTitle text={item.title} {desktop} />
                      <ExternalLink size={12} />
                    </button>
                  {:else}
                    <div class="l30d-item-title static">
                      <BilingualTitle text={item.title} {desktop} />
                    </div>
                  {/if}
                  {#if item.snippet}
                    <p class="l30d-snippet">{item.snippet}</p>
                  {/if}
                </article>
              {/each}
            </div>
          {/if}
        {:else}
          <div class="l30d-empty">
            输入主题并选择「近 1 天 / 近 7 天 / 近 30 天」后点击「开始深挖」，即可拉取全网最新社区讨论。
          </div>
        {/if}
      </div>
    </div>
  {:else}
  <div
    bind:this={digestWorkspaceEl}
    class="digest-workspace"
    class:has-reader={chatReaderEntry !== null || chatEmbedEntry !== null}
    class:is-resizing={digestResizing}
    style:--custom-reader-w={`${digestReaderRatio}%`}
  >
  <div class="ai-container">
    <header class="ai-header">
      <div class="ai-title-block">
        <h1>AI 订阅总结</h1>
        <p class="ai-subtitle">
          已连接本地订阅库 · 支持 BGE 向量 + BM25 + RRF 混合检索
        </p>
      </div>

      <div class="ai-header-actions">
        <button
          class="ai-btn"
          class:active={inspectorOpen}
          onclick={() => (inspectorOpen = !inspectorOpen)}
          title="查看提交给大模型的请求参数与上下文"
        >
          <Activity size={14} />
          <span>请求查看{requests.length > 0 ? ` (${requests.length})` : ""}</span>
        </button>
        {#if messages.length > 0}
          <button
            class="ai-btn"
            disabled={streaming}
            onclick={clearConversation}
            title="清空当前对话"
          >
            <Trash2 size={14} />
            <span>清空</span>
          </button>
        {/if}
      </div>
    </header>

    <div class="ai-feed" bind:this={scrollHost} onscroll={handleFeedScroll}>
      {#if messages.length === 0}
        <div class="ai-empty">
          <div class="empty-icon">
            <Bot size={26} />
          </div>
          <h2>开始你的 AI 阅读对话</h2>
          <p>
            在下方输入问题，即可针对近期订阅内容进行总结、提炼要点或自由追问。
          </p>
        </div>
      {:else}
        {#each messages as msg (msg.id)}
          <article class="chat-bubble" class:is-user={msg.role === "user"}>
            <div class="bubble-meta">
              {msg.role === "user"
                ? "你"
                : `${msg.mode === "rag" ? "固定 RAG" : "Agentic RAG"} · ${config.model || "未命名模型"}`}
            </div>

            {#if msg.ragInfo}
              <div class="rag-inline-wrap">
                <button
                  type="button"
                  class="rag-inline-row"
                  onclick={() => (msg.ragInfo.expanded = !msg.ragInfo.expanded)}
                >
                  {#if msg.ragInfo.status === "running"}
                    <LoaderCircle size={12} class="spin" />
                    <span>正在检索「{msg.ragInfo.folder}」本地订阅库…</span>
                  {:else if msg.ragInfo.status === "error"}
                    <span>检索「{msg.ragInfo.folder}」失败：{msg.ragInfo.error || "未知错误"}</span>
                  {:else}
                    <span>
                      {msg.ragInfo.modeLabel || "本地检索"}「{msg.ragInfo.folder}」 · 命中 {msg.ragInfo.count} 篇{msg.ragInfo.count > msg.ragInfo.items.length ? `（参考前 ${msg.ragInfo.items.length} 篇）` : "参考文章"}
                    </span>
                  {/if}
                  <ChevronRight size={13} class={msg.ragInfo.expanded ? "rag-rot" : ""} />
                </button>
                {#if msg.ragInfo.expanded && msg.ragInfo.items.length > 0}
                  <ul class="rag-inline-list">
                    {#each msg.ragInfo.items as item, idx (`${item.id}-${idx}`)}
                      <li>
                        <button
                          type="button"
                          class="rag-item-btn"
                          onclick={() => openChatCitation(item)}
                        >
                          <span class="rag-idx">[{item.index ?? idx + 1}]</span>
                          <span class="rag-src">{item.source}</span>
                          <span class="rag-title">{item.title}</span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </div>
            {/if}

            {#if msg.toolSteps && msg.toolSteps.length > 0}
              {@const grouped = summarizeToolSteps(msg.toolSteps)}
              <div class="tool-steps">
                {#if grouped.browserGroup}
                  {@const bg = grouped.browserGroup}
                  <div class="muse-browser-card" class:is-running={bg.running} class:is-error={bg.hasError}>
                    <div class="muse-bc-head">
                      <span class="muse-bc-icon" class:running={bg.running}>
                        {#if bg.running}
                          <LoaderCircle size={15} class="spin" />
                        {:else}
                          <Globe size={15} />
                        {/if}
                      </span>
                      <div class="muse-bc-meta">
                        <strong>浏览器 <small class="muse-bc-count">共 {bg.count} 步</small></strong>
                        <span>{bg.statusText}</span>
                      </div>
                    </div>
                    <div class="muse-bc-preview">
                      {#if bg.latest.url}
                        <div class="muse-bc-url">{bg.latest.url}</div>
                      {/if}
                      {#if bg.latest.actionInfo}
                        <div class="muse-bc-action">{bg.latest.actionInfo}</div>
                      {/if}
                      {#if bg.latest.snippet}
                        <p class="muse-bc-snippet">{bg.latest.snippet}{bg.latest.snippet.length >= 140 ? "…" : ""}</p>
                      {:else if bg.running}
                        <p class="muse-bc-snippet">AI 正在小窗浏览器中实时查看该页面…</p>
                      {:else if bg.hasError}
                        <p class="muse-bc-snippet err">{bg.latest.rawResult || "页面打开或读取失败"}</p>
                      {/if}
                      {#if bg.count > 1}
                        <details class="muse-bc-steps">
                          <summary>查看 {bg.count} 步操作记录</summary>
                          <ol>
                            {#each bg.items as item (`bstep-${item.index}`)}
                              <li>{item.card.actionInfo || item.card.title}</li>
                            {/each}
                          </ol>
                        </details>
                      {/if}
                    </div>
                    <button
                      type="button"
                      class="muse-bc-btn"
                      onclick={() =>
                        browserPreviewOpen && browserPreviewUrl === bg.latest.url
                          ? closeBrowserPreview()
                          : openBrowserPreview(bg.latest.url, bg.latest.title)}
                    >
                      <span>{browserPreviewOpen && browserPreviewUrl === bg.latest.url ? "收起右侧浏览器" : "在右侧打开浏览器"}</span>
                    </button>
                  </div>
                {/if}
                {#each grouped.otherSteps as entry (`${entry.step.name}-${entry.index}`)}
                  {@const t = entry.step}
                  {@const i = entry.index}
                  <div
                    class="tool-card"
                    class:is-expanded={t.expanded}
                    class:is-running={t.status === "running"}
                    class:is-error={t.status === "error"}
                  >
                    <button
                      type="button"
                      class="tool-card-header"
                      onclick={() => (t.expanded = !t.expanded)}
                    >
                      <span class="tool-card-name">
                        {#if t.status === "running"}
                          <LoaderCircle size={13} class="spin" />
                        {/if}
                        <span>{t.name}</span>
                      </span>
                      <span class="tool-card-meta">
                        <span class="tool-card-step">第 {i + 1} 步</span>
                        <span
                          class="tool-card-status"
                          class:done={t.status === "done"}
                          class:err={t.status === "error"}
                        >
                          {t.status === "running"
                            ? "调用中…"
                            : t.status === "error"
                              ? "失败"
                              : "已返回"}
                        </span>
                        <span class="tool-card-toggle">
                          {t.expanded ? "收起 ▴" : "展开 ▾"}
                        </span>
                      </span>
                    </button>
                    {#if t.expanded}
                      <div class="tool-card-body">
                        <div class="tool-section">
                          <div class="tool-section-label">调用参数</div>
                          <pre class="tool-code">{t.args || "{}"}</pre>
                        </div>
                        <div class="tool-section">
                          <div class="tool-section-label">返回结果</div>
                          {#if t.status === "running"}
                            <div class="tool-pending">正在等待工具返回…</div>
                          {:else}
                            <pre class="tool-code tool-code-result">{t.result || "(无返回内容)"}</pre>
                          {/if}
                        </div>
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}

            {#if msg.reasoning}
              <button
                class="reasoning-toggle"
                onclick={() => (msg.showReasoning = !msg.showReasoning)}
              >
                <span>思考过程</span>
                {#if msg.showReasoning}
                  <ChevronUp size={14} />
                {:else}
                  <ChevronDown size={14} />
                {/if}
              </button>
              {#if msg.showReasoning}
                <pre class="reasoning-box">{msg.reasoning}</pre>
              {/if}
            {/if}

            <div class="bubble-content">
              {#if msg.content}
                {#if msg.role === "assistant"}
                  {@const briefing = msg.mode === "rag" ? parseBriefingJson(msg.content) : null}
                  {#if briefing && !rawViewMap[msg.id]}
                    {@const stats = getBriefingStats(briefing)}
                    <div class="briefing-report">
                      <div class="briefing-hero">
                        <div class="briefing-hero-top">
                          <span class="briefing-badge">HTML 简报 · {msg.ragInfo?.folder || "订阅精选"}</span>
                          <div class="briefing-actions">
                            {#if briefing.date}
                              <span class="briefing-date">{briefing.date}</span>
                            {/if}
                            <button
                              type="button"
                              class="briefing-act-btn"
                              title="导出为独立 HTML 网页"
                              onclick={() => exportBriefingHtml(briefing, msg)}
                            >
                              <Download size={13} />
                              <span>导出 HTML</span>
                            </button>
                            <button
                              type="button"
                              class="briefing-act-btn"
                              title="查看原始 JSON"
                              onclick={() => toggleRawView(msg.id)}
                            >
                              <FileCode size={13} />
                              <span>源码</span>
                            </button>
                          </div>
                        </div>
                        <h2 class="briefing-title">{briefing.title || `${msg.ragInfo?.folder || "订阅"} 简报`}</h2>
                        {#if briefing.overview}
                          <p class="briefing-overview">{briefing.overview}</p>
                        {/if}
                        <div class="briefing-kpis">
                          <span class="briefing-kpi"><strong>{stats.sectionCount}</strong> 个板块</span>
                          <span class="briefing-kpi"><strong>{stats.itemCount}</strong> 条精选</span>
                          <span class="briefing-kpi"><strong>{stats.sourceCount}</strong> 个来源</span>
                        </div>
                      </div>

                      {#if briefing.highlights && briefing.highlights.length > 0}
                        <div class="briefing-highlights">
                          <div class="briefing-sec-label">核心看点</div>
                          <ul>
                            {#each briefing.highlights as hl, hi (`hl-${hi}`)}
                              <li>{hl}</li>
                            {/each}
                          </ul>
                        </div>
                      {/if}

                      <div class="briefing-sections">
                        {#each briefing.sections as sec, si (`sec-${si}`)}
                          <section class="briefing-board">
                            <div class="briefing-board-head">
                              <h3>{sec.name}</h3>
                              <span>{sec.items.length} 条</span>
                            </div>
                            <div class="briefing-grid">
                              {#each sec.items as item, ii (`item-${si}-${ii}`)}
                                <article class="briefing-card">
                                  <div class="briefing-card-top">
                                    <span class="briefing-idx">{String(ii + 1).padStart(2, "0")}</span>
                                    <h4>
                                      {#if item.url}
                                        <a
                                          href={item.url}
                                          onclick={(e) => {
                                            e.preventDefault();
                                            openExternalUrl(item.url);
                                          }}
                                        >{item.title}</a>
                                      {:else}
                                        {item.title}
                                      {/if}
                                    </h4>
                                  </div>
                                  {#if item.summary}
                                    <p class="briefing-card-summary">{item.summary}</p>
                                  {/if}
                                  <div class="briefing-card-foot">
                                    {#if item.source}
                                      <span class="briefing-src">{item.source}</span>
                                    {/if}
                                    {#if item.tag}
                                      <span class="briefing-tag">{item.tag}</span>
                                    {/if}
                                    {#if item.url}
                                      <button
                                        type="button"
                                        class="briefing-ext"
                                        onclick={() => openExternalUrl(item.url)}
                                      >
                                        <span>原文</span>
                                        <ExternalLink size={11} />
                                      </button>
                                    {/if}
                                  </div>
                                </article>
                              {/each}
                            </div>
                          </section>
                        {/each}
                      </div>
                    </div>
                  {:else if streaming && msg.mode === "rag" && msg.id === messages[messages.length - 1]?.id && !rawViewMap[msg.id]}
                    <div class="briefing-generating">
                      <LoaderCircle size={15} class="spin" />
                      <span>正在生成 HTML 简报结构…（已接收 {msg.content.length} 字符）</span>
                    </div>
                  {:else}
                    {#if briefing && rawViewMap[msg.id]}
                      <div class="briefing-raw-bar">
                        <span>原始 JSON 数据</span>
                        <button type="button" class="briefing-act-btn" onclick={() => toggleRawView(msg.id)}>
                          <span>返回 HTML 简报</span>
                        </button>
                      </div>
                    {/if}
                    {@const convCitations =
                      msg.ragInfo?.items?.length
                        ? msg.ragInfo.items
                        : (messages.find((m) => m.ragInfo?.items?.length)?.ragInfo?.items ?? [])}
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <div
                      class="md-body"
                      onclick={(e) => handleCitationClick(e, convCitations)}
                    >{@html renderCitedMarkdown(msg.content, convCitations)}</div>
                  {/if}
                {:else}
                  {msg.content}
                {/if}
              {:else if streaming && msg.role === "assistant"}
                <span class="typing-hint">
                  <LoaderCircle size={14} class="spin" /> 正在思考并流式生成…
                </span>
              {/if}
            </div>
          </article>
        {/each}
      {/if}
    </div>

    <form
      class="composer"
      onsubmit={(e) => {
        e.preventDefault();
        if (!streaming && promptInput.trim()) sendPrompt();
      }}
      aria-label="发送任务"
    >
      <textarea
        rows="3"
        bind:value={promptInput}
        onkeydown={handleKeydown}
        placeholder="输入任务或问题..."
        disabled={streaming}
      ></textarea>
      <div class="composer-toolbar">
        <div class="composer-meta">
          <div class="composer-dropdown">
            <button
              type="button"
              class="composer-trigger"
              class:open={openMenu === "model"}
              disabled={streaming}
              aria-expanded={openMenu === "model"}
              aria-label="聊天框模型选择"
              onclick={() => (openMenu = openMenu === "model" ? null : "model")}
            >
              <span class="trigger-text">
                {currentProvider.name ? `${currentProvider.name}/${currentProvider.activeModel}` : currentProvider.activeModel || "未选择模型"}
              </span>
              <ChevronDown size={12} />
            </button>

            {#if openMenu === "model"}
              <div class="composer-popover" role="listbox" aria-label="模型列表">
                {#each aiStore.providers as prov (prov.id)}
                  <div class="popover-group-label">{prov.name || "未命名"}</div>
                  {#each [...new Set([...prov.models, ...(prov.id === aiStore.activeProviderId ? [currentProvider.activeModel] : [])])].filter(Boolean) as modelId (modelId)}
                    {@const isSelected = prov.id === aiStore.activeProviderId && currentProvider.activeModel === modelId}
                    <button
                      type="button"
                      role="option"
                      aria-selected={isSelected}
                      class="popover-item"
                      class:selected={isSelected}
                      onclick={() => selectModelFromMenu(prov.id, modelId)}
                    >
                      <span class="popover-item-text">{modelId}</span>
                      {#if isSelected}
                        <Check size={13} />
                      {/if}
                    </button>
                  {/each}
                {/each}
              </div>
            {/if}
          </div>

          <div class="composer-dropdown">
            <button
              type="button"
              class="composer-trigger muted"
              class:open={openMenu === "reasoning"}
              disabled={streaming}
              aria-expanded={openMenu === "reasoning"}
              aria-label="思考强度"
              onclick={() => (openMenu = openMenu === "reasoning" ? null : "reasoning")}
            >
              <span>{reasoningLabel}</span>
              <ChevronDown size={12} />
            </button>

            {#if openMenu === "reasoning"}
              <div class="composer-popover narrow" role="listbox" aria-label="思考强度选项">
                {#each REASONING_OPTIONS as opt (opt.id)}
                  {@const isSelected = reasoningEffort === opt.id}
                  <button
                    type="button"
                    role="option"
                    aria-selected={isSelected}
                    class="popover-item"
                    class:selected={isSelected}
                    onclick={() => {
                      reasoningEffort = opt.id;
                      openMenu = null;
                    }}
                  >
                    <span>{opt.label}</span>
                    {#if isSelected}
                      <Check size={13} />
                    {/if}
                  </button>
                {/each}
              </div>
            {/if}
          </div>

          <div class="composer-dropdown">
            <button
              type="button"
              class="composer-context-pill clickable"
              class:open={openMenu === "context"}
              onclick={() => (openMenu = openMenu === "context" ? null : "context")}
              title="查看上下文窗口详情"
            >
              <svg class="ctx-ring" width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
                <circle cx="8" cy="8" r="6" class="ctx-track" />
                <circle
                  cx="8"
                  cy="8"
                  r="6"
                  class="ctx-fill"
                  stroke-dasharray="37.7"
                  stroke-dashoffset={37.7 * (1 - contextPercent / 100)}
                />
              </svg>
              <span>{contextPercent}%</span>
            </button>

            {#if openMenu === "context"}
              <div class="composer-popover stats-popover" role="dialog" aria-label="上下文窗口">
                <div class="stats-title">上下文窗口</div>
                <div class="stats-row strong">
                  <span>已使用 {contextBreakdown.percent}%</span>
                  <span class="mono">{formatTokens(contextBreakdown.used)} / {formatTokens(MAX_CONTEXT_TOKENS)}</span>
                </div>
                <div class="seg-bar" aria-hidden="true">
                  {#each contextBreakdown.items as item (item.label)}
                    {#if item.pct > 0}
                      <span style={`width: ${Math.max(1.5, item.pct)}%; background: ${item.color};`}></span>
                    {/if}
                  {/each}
                </div>
                <div class="stats-list">
                  {#each contextBreakdown.items as item (item.label)}
                    <div class="stats-row">
                      <span class="dot-label"><i class="dot" style={`background:${item.color}`}></i>{item.label}</span>
                      <span class="mono muted">{formatTokens(item.tokens)} <strong>{item.pct}%</strong></span>
                    </div>
                  {/each}
                  <div class="stats-row">
                    <span class="dot-label"><i class="dot" style="background:var(--border)"></i>剩余空间</span>
                    <span class="mono muted">{formatTokens(contextBreakdown.remaining)} <strong>{Math.max(0, Math.round((100 - contextBreakdown.percent) * 10) / 10)}%</strong></span>
                  </div>
                </div>
                <div class="stats-divider"></div>
                <div class="seg-bar thin" aria-hidden="true">
                  {#if contextBreakdown.reusedPct > 0}
                    <span style={`width: ${contextBreakdown.reusedPct}%; background: #1d4ed8;`}></span>
                  {/if}
                  {#if contextBreakdown.used > 0}
                    <span style={`width: ${100 - contextBreakdown.reusedPct}%; background: #c2410c;`}></span>
                  {/if}
                </div>
                <div class="stats-row">
                  <span class="dot-label"><i class="dot" style="background:#1d4ed8"></i>缓存复用上下文</span>
                  <span class="mono muted">{formatTokens(contextBreakdown.reusedTokens)} <strong>{contextBreakdown.reusedPct}%</strong></span>
                </div>
                <div class="stats-row">
                  <span class="dot-label"><i class="dot" style="background:#c2410c"></i>本步新增输入</span>
                  <span class="mono muted">{formatTokens(contextBreakdown.newInputTokens)} <strong>{contextBreakdown.used > 0 ? Math.round((100 - contextBreakdown.reusedPct) * 10) / 10 : 0}%</strong></span>
                </div>
              </div>
            {/if}
          </div>

          <div class="composer-dropdown">
            <button
              type="button"
              class="composer-speed clickable"
              class:active={streaming && tokensPerSecond !== null}
              class:open={openMenu === "speed"}
              onclick={() => (openMenu = openMenu === "speed" ? null : "speed")}
              title="查看会话速率统计"
            >
              <Gauge size={12} />
              <span>{tokensPerSecond !== null ? `${tokensPerSecond} tok/s` : "-- tok/s"}</span>
            </button>

            {#if openMenu === "speed"}
              <div class="composer-popover stats-popover" role="dialog" aria-label="会话统计">
                <div class="stats-title">会话统计</div>
                <div class="stats-list">
                  <div class="stats-row">
                    <span class="muted">轮次 / 步数</span>
                    <span class="mono">{speedStats.turns} / {speedStats.steps}</span>
                  </div>
                  <div class="stats-row">
                    <span class="muted">累计 Token</span>
                    <span class="mono">{formatTokens(totalTokensUsed)}</span>
                  </div>
                  <div class="stats-row">
                    <span class="muted">平均速度</span>
                    <span class="mono">{speedStats.avg} tok/s</span>
                  </div>
                  <div class="stats-row">
                    <span class="muted">峰值速度</span>
                    <span class="mono">{speedStats.peak} tok/s</span>
                  </div>
                  <div class="stats-row">
                    <span class="muted">最近速度</span>
                    <span class="mono">{speedStats.last} tok/s</span>
                  </div>
                </div>

                <div class="spark-card">
                  <div class="spark-head">
                    <span>近期吞吐趋势</span>
                    <span class="mono">近 {Math.min(14, speedHistory.length)} 次 均值 {speedStats.avg} tok/s</span>
                  </div>
                  {#if speedHistory.length > 0}
                    <svg class="spark-svg" width="236" height="52" viewBox="0 0 236 52" aria-hidden="true">
                      <line x1="0" y1={sparkline.avgY} x2="236" y2={sparkline.avgY} class="spark-avg" />
                      <path d={sparkline.area} class="spark-area" />
                      <path d={sparkline.line} class="spark-line" />
                      <circle cx={sparkline.lastX} cy={sparkline.lastY} r="3.2" class="spark-dot" />
                    </svg>
                  {:else}
                    <div class="spark-empty">暂无吞吐采样数据</div>
                  {/if}
                </div>

                <button
                  type="button"
                  class="more-stats-btn"
                  onclick={() => (showMoreStats = !showMoreStats)}
                >
                  <span>更多统计</span>
                  <ChevronRight size={13} class={showMoreStats ? "rot-90" : ""} />
                </button>

                {#if showMoreStats}
                  <div class="stats-divider"></div>
                  <div class="stats-list">
                    <div class="stats-row">
                      <span class="muted">模型用时</span>
                      <span class="mono">{formatDuration(totalModelMs)}</span>
                    </div>
                    <div class="stats-row">
                      <span class="muted">工具用时</span>
                      <span class="mono">{formatDuration(totalToolMs)}</span>
                    </div>
                    <div class="stats-row">
                      <span class="muted">首 Token 延迟</span>
                      <span class="mono">{lastTtftMs !== null ? formatDuration(lastTtftMs) : "--"}</span>
                    </div>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </div>

        {#if streaming}
          <button
            type="button"
            class="composer-send stop"
            onclick={stopGeneration}
            title="停止生成"
          >
            <Square size={12} fill="currentColor" />
            <span>停止</span>
          </button>
        {:else}
          <button
            type="submit"
            class="composer-send"
            disabled={!promptInput.trim()}
            title="发送"
          >
            <span>发送</span>
            <ArrowUp size={14} />
          </button>
        {/if}
      </div>
    </form>
  </div>

  <div
    class="digest-resizer"
    role="separator"
    aria-orientation="vertical"
    aria-label="拖动调节左右栏宽度"
    onpointerdown={startDigestResize}
  ></div>
  <aside class="digest-reader-pane" aria-label="引用文章阅读">
    <Reader
      entry={chatReaderEntry}
      embedEntry={chatEmbedEntry}
      overlayOpen={!active || digestViewOpen || last30daysViewOpen}
      detailLoading={chatDetailLoading}
      {desktop}
      onexternal={openExternalUrl}
      onnotify={onnotify}
      onback={closeChatReader}
      onembedclose={closeChatReader}
    />
  </aside>
  </div>
  {/if}

  {#if browserPreviewOpen}
    <div
      class="muse-preview-resizer"
      class:dragging={browserPreviewResizing}
      role="separator"
      aria-orientation="vertical"
      aria-label="拖动调节聊天与右侧浏览器宽度"
      onpointerdown={startBrowserPreviewResize}
    ></div>
    <div class="muse-preview-overlay" role="dialog" aria-label="AI 浏览器实时预览">
      <div class="muse-preview-drawer">
        <div class="muse-preview-bar">
          <span class="muse-preview-badge">
            <Globe size={13} />
            <span>{browserLiveState.active ? "正在浏览" : "实时预览"}</span>
          </span>
          <span class="muse-preview-url" title={browserPreviewUrl}>{browserPreviewUrl || "等待 AI 打开网页…"}</span>
          <div class="muse-preview-actions">
            <button type="button" class="muse-preview-icon" title="刷新当前页" onclick={refreshBrowserPreview}>
              <RefreshCw size={13} />
            </button>
            {#if browserPreviewUrl}
              <button type="button" class="muse-preview-icon" title="外部浏览器打开" onclick={() => openExternalUrl(browserPreviewUrl)}>
                <ExternalLink size={13} />
              </button>
            {/if}
            <button type="button" class="muse-preview-icon" title="关闭预览" onclick={closeBrowserPreview}>
              <X size={14} />
            </button>
          </div>
        </div>
        <div class="muse-preview-host" bind:this={browserPreviewEl}>
          {#if !desktop}
            <div class="muse-preview-empty">桌面端可在此实时操作与查看真实网页</div>
          {:else if !browserPreviewUrl}
            <div class="muse-preview-empty">等待 AI 打开目标页面…</div>
          {/if}
        </div>
      </div>
    </div>
  {/if}
</section>

{#if inspectorOpen}
  <RequestInspector
    {requests}
    rightInset={browserPreviewOpen ? browserPreviewWidth + 16 : 0}
    title={messages[0]?.content?.slice(0, 28) || "AI 订阅总结"}
    onclose={() => (inspectorOpen = false)}
  />
{/if}

<style>
  .ai-page {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: var(--sidebar-w, 210px) minmax(0, 1fr);
    background: var(--background);
    overflow: hidden;
  }
  .ai-page.has-browser-preview {
    grid-template-columns: var(--sidebar-w, 210px) minmax(280px, 1fr) 8px var(--browser-preview-w, 560px);
  }
  .ai-page.is-preview-resizing {
    cursor: col-resize;
    user-select: none;
  }
  .muse-preview-resizer {
    width: 8px;
    height: 100%;
    cursor: col-resize;
    position: relative;
    z-index: 6;
    background: transparent;
    transition: background-color 140ms ease;
  }
  .muse-preview-resizer::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 3px;
    width: 2px;
    background: var(--border);
    transition: background-color 140ms ease, width 140ms ease, left 140ms ease;
  }
  .muse-preview-resizer:hover::after,
  .muse-preview-resizer.dragging::after {
    left: 2px;
    width: 4px;
    background: var(--hub-accent, #10b981);
  }
  .ai-sidebar {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px 12px;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    overflow-y: auto;
    scrollbar-width: none;
    -ms-overflow-style: none;
  }
  .ai-sidebar::-webkit-scrollbar {
    display: none;
  }
  .new-chat-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-md);
    background: var(--primary);
    color: var(--primary-foreground);
    font-size: 13px;
    font-weight: 600;
    transition: opacity var(--motion-duration-fast) var(--motion-ease), transform var(--motion-duration-fast) var(--motion-ease);
  }
  .new-chat-btn:active:not(:disabled) {
    transform: scale(0.97);
  }
  .preset-section-label {
    padding: 6px 6px 0;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted-foreground);
  }
  .conv-list {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
    min-width: 0;
  }
  .conv-item {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    border-radius: var(--radius-md);
    padding-right: 4px;
    transition: background-color var(--motion-duration-fast) var(--motion-ease);
  }
  .conv-item:hover {
    background: var(--accent);
  }
  .conv-item.active {
    background: var(--hub-tint);
    color: var(--hub-accent);
  }
  .conv-select {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 6px 7px 10px;
    text-align: left;
  }
  .conv-select strong {
    display: block;
    width: 100%;
    font-size: 12px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .conv-select small {
    font-size: 10px;
    color: var(--muted-foreground);
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .conv-running-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #10b981;
    display: inline-block;
    animation: convPulse 1.2s ease-in-out infinite;
  }
  @keyframes convPulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.35; }
  }
  .conv-actions {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 2px;
    opacity: 0.75;
    transition: opacity var(--motion-duration-fast) var(--motion-ease);
  }
  .conv-item:hover .conv-actions,
  .conv-item.active .conv-actions {
    opacity: 1;
  }
  .conv-act {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: var(--radius-sm);
    color: var(--muted-foreground);
    transition: color var(--motion-duration-fast) var(--motion-ease), background-color var(--motion-duration-fast) var(--motion-ease);
  }
  .conv-act:hover {
    background: var(--background);
    color: var(--foreground);
  }
  .conv-act.del:hover {
    color: var(--destructive);
  }
  .conv-rename-input {
    flex: 1;
    min-width: 0;
    margin: 4px 4px 4px 8px;
    padding: 4px 7px;
    font-size: 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--hub-accent);
    background: var(--background);
    color: var(--foreground);
    outline: none;
  }
  .muse-browser-card {
    width: min(100%, 420px);
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border-radius: 14px;
    border: 1px solid var(--border);
    background: var(--card);
  }
  .muse-browser-card.is-running {
    border-color: rgba(69, 185, 137, 0.55);
  }
  .muse-browser-card.is-error {
    border-color: rgba(239, 68, 68, 0.45);
  }
  .muse-bc-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .muse-bc-icon {
    width: 30px;
    height: 30px;
    border-radius: 9px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: rgba(69, 185, 137, 0.16);
    color: #45b989;
    flex-shrink: 0;
  }
  .muse-bc-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1px;
  }
  .muse-bc-meta strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--foreground);
  }
  .muse-bc-meta span {
    font-size: 12px;
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muse-bc-preview {
    padding: 10px 11px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--background);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .muse-bc-url {
    font-size: 11px;
    color: var(--hub-accent);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muse-bc-action {
    font-size: 11.5px;
    color: var(--foreground);
    font-weight: 500;
  }
  .muse-bc-snippet {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--muted-foreground);
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .muse-bc-snippet.err {
    color: #f87171;
  }
  .muse-bc-btn {
    width: 100%;
    padding: 8px 12px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--background);
    color: var(--foreground);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--motion-duration-fast) var(--motion-ease), border-color var(--motion-duration-fast) var(--motion-ease);
  }
  .muse-bc-btn:hover {
    background: var(--accent);
    border-color: var(--hub-accent);
  }
  .muse-bc-count {
    font-size: 11px;
    font-weight: 500;
    color: var(--muted-foreground);
    margin-left: 4px;
  }
  .muse-bc-steps {
    margin-top: 2px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .muse-bc-steps summary {
    cursor: pointer;
    user-select: none;
  }
  .muse-bc-steps ol {
    margin: 4px 0 0;
    padding-left: 16px;
    display: grid;
    gap: 2px;
  }
  .muse-bc-steps li {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muse-preview-overlay {
    height: 100%;
    min-height: 0;
    min-width: 0;
    display: flex;
    overflow: hidden;
  }
  .muse-preview-drawer {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--card);
    border-left: 1px solid var(--border);
    overflow: hidden;
  }
  .muse-preview-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 42px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }
  .muse-preview-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(69, 185, 137, 0.16);
    color: #45b989;
    font-size: 11px;
    font-weight: 600;
    flex-shrink: 0;
  }
  .muse-preview-url {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muse-preview-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .muse-preview-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .muse-preview-icon:hover {
    background: var(--accent);
    color: var(--foreground);
  }
  .muse-preview-host {
    flex: 1;
    min-height: 0;
    position: relative;
    background: #171717;
  }
  .muse-preview-empty {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    color: var(--muted-foreground);
    padding: 24px;
    text-align: center;
  }
  .ai-container {
    width: 100%;
    max-width: 1180px;
    margin: 0 auto;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 20px 28px 18px;
    gap: 14px;
  }
  .digest-workspace {
    --resizer-w: 0px;
    --reader-w: 0px;
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--resizer-w) var(--reader-w);
    overflow: hidden;
    transition: grid-template-columns var(--motion-duration-enter) var(--motion-ease);
  }
  .digest-workspace.is-resizing {
    transition: none;
    user-select: none;
  }
  .digest-workspace.has-reader {
    --resizer-w: 6px;
    --reader-w: var(--custom-reader-w, 72%);
  }
  .digest-resizer {
    position: relative;
    width: 100%;
    height: 100%;
    cursor: col-resize;
    pointer-events: none;
    opacity: 0;
    z-index: 25;
  }
  .digest-workspace.has-reader > .digest-resizer {
    pointer-events: auto;
    opacity: 1;
  }
  .digest-resizer::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 2px;
    width: 2px;
    background: transparent;
    transition: background-color 0.15s;
  }
  .digest-resizer:hover::after,
  .digest-workspace.is-resizing .digest-resizer::after {
    background: var(--hub-accent);
  }
  .digest-reader-pane {
    min-width: 0;
    min-height: 0;
    height: 100%;
    display: flex;
    border-left: 1px solid transparent;
    background: var(--background);
    overflow: hidden;
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    transition:
      opacity var(--motion-duration-enter) var(--motion-ease),
      border-color var(--motion-duration-fast) var(--motion-ease),
      visibility 0s linear var(--motion-duration-enter);
  }
  .digest-workspace.has-reader > .digest-reader-pane {
    border-left-color: var(--border);
    opacity: 1;
    visibility: visible;
    pointer-events: auto;
    transition:
      opacity var(--motion-duration-enter) var(--motion-ease),
      border-color var(--motion-duration-fast) var(--motion-ease),
      visibility 0s;
  }
  @media (max-width: 1040px) {
    .digest-workspace.has-reader {
      --reader-w: var(--custom-reader-w, 58%);
    }
  }
  .digest-reader-pane > :global(.reader) {
    flex: 1;
    min-width: 0;
    min-height: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--background);
  }
  .digest-reader-pane :global(.mobile-back) {
    display: inline-flex;
  }
  .ai-container.digest-container {
    height: 100%;
    min-height: 0;
    min-width: 0;
    max-width: none;
    margin: 0;
    padding: 14px 28px 20px;
  }
  .ai-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.2px;
  }
  .ai-subtitle {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--muted-foreground);
  }
  .ai-header-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ai-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--card);
    color: var(--foreground);
    font-size: 12px;
    transition: background-color 0.16s ease, border-color 0.16s ease, transform 0.15s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .ai-btn:hover:not(:disabled) {
    background: var(--accent);
  }
  .ai-btn:active:not(:disabled) {
    transform: scale(0.96);
  }
  .ai-btn.active {
    background: var(--hub-tint);
    color: var(--hub-accent);
    border-color: var(--hub-accent);
  }

  .ai-feed {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 4px 4px 12px 0;
    scrollbar-width: none;
    -ms-overflow-style: none;
  }
  .ai-feed::-webkit-scrollbar {
    display: none;
  }
  .ai-empty {
    margin: auto;
    max-width: 440px;
    text-align: center;
    padding: 36px 20px;
    color: var(--muted-foreground);
  }
  .empty-icon {
    width: 52px;
    height: 52px;
    margin: 0 auto 14px;
    border-radius: 14px;
    display: grid;
    place-items: center;
    background: var(--hub-tint);
    color: var(--hub-accent);
  }
  .ai-empty h2 {
    margin: 0 0 8px;
    font-size: 16px;
    color: var(--foreground);
  }
  .ai-empty p {
    margin: 0;
    font-size: 13px;
    line-height: 1.7;
  }

  .chat-bubble {
    padding: 14px 18px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    animation: bubbleIn 0.22s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .chat-bubble.is-user {
    align-self: flex-end;
    max-width: 82%;
    background: var(--hub-tint);
    border-color: transparent;
  }
  @keyframes bubbleIn {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  .bubble-meta {
    font-size: 11px;
    color: var(--muted-foreground);
    margin-bottom: 6px;
  }
  .bubble-content {
    font-size: 14px;
    line-height: 1.8;
    color: var(--foreground);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .md-body {
    white-space: normal;
  }
  .md-body :global(h1),
  .md-body :global(h2),
  .md-body :global(h3),
  .md-body :global(h4) {
    margin: 14px 0 8px;
    font-weight: 600;
    line-height: 1.45;
    color: var(--foreground);
  }
  .md-body :global(h1) { font-size: 18px; }
  .md-body :global(h2) { font-size: 16px; }
  .md-body :global(h3) { font-size: 14px; }
  .md-body :global(h4) { font-size: 13px; }
  .md-body :global(p) {
    margin: 0 0 10px;
  }
  .md-body :global(p:last-child) {
    margin-bottom: 0;
  }
  .md-body :global(ul),
  .md-body :global(ol) {
    margin: 6px 0 12px;
    padding-left: 20px;
  }
  .md-body :global(li) {
    margin-bottom: 4px;
  }
  .md-body :global(hr) {
    border: 0;
    border-top: 1px solid var(--border);
    margin: 14px 0;
  }
  .md-body :global(blockquote) {
    margin: 10px 0;
    padding: 4px 12px;
    border-left: 2px solid var(--border);
    color: var(--muted-foreground);
  }
  .md-body :global(code) {
    font-family: Consolas, monospace;
    font-size: 12px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--muted);
  }
  .md-body :global(pre) {
    margin: 10px 0;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--muted);
    overflow-x: auto;
  }
  .md-body :global(pre code) {
    padding: 0;
    background: transparent;
  }
  .md-body :global(a) {
    color: var(--hub-accent);
    text-underline-offset: 3px;
  }
  .typing-hint {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--muted-foreground);
    font-size: 13px;
  }
  .reasoning-toggle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 8px;
    padding: 2px 8px;
    border-radius: var(--radius-sm);
    background: var(--muted);
    color: var(--muted-foreground);
    font-size: 11px;
  }
  .rag-inline-wrap {
    margin-bottom: 8px;
  }
  .rag-inline-row {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 0;
    font-size: 12px;
    color: var(--muted-foreground);
    transition: color var(--motion-duration-fast) var(--motion-ease);
  }
  .rag-inline-row:hover {
    color: var(--foreground);
  }
  .rag-inline-row :global(.rag-rot) {
    transform: rotate(90deg);
  }
  .rag-inline-list {
    margin: 6px 0 4px;
    padding: 8px 12px 8px 18px;
    border-left: 2px solid var(--border);
    display: grid;
    gap: 4px;
    max-height: 200px;
    overflow-y: auto;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .rag-inline-list li {
    display: flex;
    align-items: center;
  }
  .rag-item-btn {
    width: 100%;
    display: flex;
    gap: 8px;
    align-items: baseline;
    text-align: left;
    padding: 2px 4px;
    border-radius: 5px;
    cursor: pointer;
    transition: background-color 0.12s ease;
  }
  .rag-item-btn:hover {
    background: var(--surface-low);
  }
  .rag-item-btn:hover .rag-title {
    color: var(--translation-color, #45b989);
    text-decoration: underline;
  }
  .rag-idx {
    flex-shrink: 0;
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--translation-color, #45b989);
  }
  :global(.cite-chip) {
    display: inline-flex;
    align-items: center;
    padding: 0 4px;
    margin: 0 2px;
    border: 0;
    border-radius: 4px;
    background: rgba(69, 185, 137, 0.14);
    color: var(--translation-color, #45b989);
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    vertical-align: baseline;
    line-height: 1.45;
  }
  :global(.cite-chip:hover) {
    background: rgba(69, 185, 137, 0.25);
    text-decoration: underline;
  }
  .rag-src {
    flex-shrink: 0;
    font-size: 11px;
    opacity: 0.78;
  }
  .rag-title {
    color: var(--foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tool-steps {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 10px;
  }
  .tool-card {
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface-low);
    overflow: hidden;
  }
  .tool-card.is-error {
    border-color: hsl(0 84% 60% / 0.45);
  }
  .tool-card-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 14px;
    border: none;
    background: transparent;
    color: var(--foreground);
    cursor: pointer;
    text-align: left;
    font-size: 13px;
  }
  .tool-card-header:hover {
    background: var(--muted);
  }
  .tool-card-name {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: Consolas, "Cascadia Code", monospace;
    font-weight: 600;
    font-size: 12.5px;
    color: var(--foreground);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tool-card-meta {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .tool-card-status.done {
    color: var(--muted-foreground);
  }
  .tool-card-status.err {
    color: var(--destructive);
  }
  .tool-card-toggle {
    color: var(--muted-foreground);
    font-size: 12px;
  }
  .tool-card-body {
    border-top: 1px solid var(--border);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .tool-section-label {
    font-size: 12px;
    color: var(--muted-foreground);
    margin-bottom: 6px;
  }
  .tool-code {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--background);
    border: 1px solid var(--border);
    color: var(--foreground);
    font-family: Consolas, "Cascadia Code", monospace;
    font-size: 12px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 220px;
    overflow-y: auto;
  }
  .tool-code-result {
    max-height: 280px;
  }
  .tool-pending {
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--background);
    border: 1px solid var(--border);
    color: var(--muted-foreground);
    font-size: 12px;
  }
  .reasoning-box {
    margin: 0 0 10px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--muted);
    color: var(--muted-foreground);
    font-size: 12px;
    line-height: 1.6;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 220px;
    overflow-y: auto;
  }

  /* 1:1 复刻 G:\agent Composer 输入框与自定义下拉菜单 */
  .composer {
    background: var(--surface-low);
    border: 1px solid var(--border);
    border-radius: 18px;
    overflow: visible;
    box-shadow: var(--shadow-soft);
    flex-shrink: 0;
    transition: border-color var(--motion-duration-fast) var(--motion-ease), box-shadow var(--motion-duration-fast) var(--motion-ease);
  }
  .composer:focus-within {
    border-color: var(--border);
    box-shadow: var(--shadow-soft);
  }
  .composer textarea {
    display: block;
    width: 100%;
    min-height: 76px;
    max-height: 190px;
    padding: 16px 18px 8px;
    border: none;
    border-radius: 18px 18px 0 0;
    resize: none;
    background: transparent;
    color: var(--foreground);
    font-family: inherit;
    font-size: 13px;
    line-height: 1.8;
    outline: none;
  }
  .composer textarea::placeholder {
    color: var(--muted-foreground);
  }
  .composer-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 12px 10px 12px;
  }
  .composer-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
    flex-wrap: wrap;
  }
  .composer-dropdown {
    position: relative;
  }
  .composer-trigger {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    max-width: 220px;
    padding: 0 9px;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--foreground);
    font-size: 12px;
    transition: background-color var(--motion-duration-fast) var(--motion-ease), color var(--motion-duration-fast) var(--motion-ease);
  }
  .composer-trigger.muted {
    color: var(--muted-foreground);
  }
  .composer-trigger:hover:not(:disabled),
  .composer-trigger.open {
    background: var(--secondary);
    color: var(--foreground);
  }
  .trigger-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .composer-popover {
    position: absolute;
    left: 0;
    bottom: calc(100% + 8px);
    z-index: 35;
    min-width: 230px;
    max-width: 300px;
    max-height: 260px;
    overflow-y: auto;
    padding: 6px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--card);
    box-shadow: var(--shadow-soft);
    animation: popoverUp var(--motion-duration-enter) var(--motion-ease);
  }
  .composer-popover.narrow {
    min-width: 140px;
  }
  @keyframes popoverUp {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  .popover-group-label {
    padding: 6px 8px 4px;
    font-size: 10px;
    font-weight: 600;
    color: var(--muted-foreground);
    letter-spacing: 0.3px;
  }
  .popover-item {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 7px;
    font-size: 12px;
    color: var(--foreground);
    text-align: left;
    transition: background-color var(--motion-duration-fast) var(--motion-ease);
  }
  .popover-item:hover {
    background: var(--accent);
  }
  .popover-item.selected {
    background: var(--hub-tint);
    color: var(--hub-accent);
    font-weight: 600;
  }
  .popover-item-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .composer-context-pill {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 8px;
    border-radius: 9999px;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--muted-foreground);
  }
  .ctx-ring {
    width: 14px;
    height: 14px;
    transform: rotate(-90deg);
  }
  .ctx-track {
    fill: none;
    stroke: var(--border);
    stroke-width: 2.2;
  }
  .ctx-fill {
    fill: none;
    stroke: var(--foreground);
    stroke-width: 2.2;
    stroke-linecap: round;
    transition: stroke-dashoffset var(--motion-duration-enter) var(--motion-ease);
  }
  .composer-speed {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--muted-foreground);
    padding: 2px 7px;
    border-radius: 9999px;
    transition: color var(--motion-duration-fast) var(--motion-ease), background-color var(--motion-duration-fast) var(--motion-ease);
  }
  .composer-speed.active {
    color: var(--success);
    background: var(--success-subtle);
  }
  .composer-context-pill.clickable:hover,
  .composer-context-pill.clickable.open,
  .composer-speed.clickable:hover,
  .composer-speed.clickable.open {
    background: var(--secondary);
    color: var(--foreground);
  }
  .stats-popover {
    width: 280px;
    max-width: calc(100vw - 32px);
    max-height: 440px;
    padding: 12px 14px;
    display: grid;
    gap: 8px;
  }
  .stats-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted-foreground);
  }
  .stats-list {
    display: grid;
    gap: 5px;
  }
  .stats-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }
  .stats-row.strong {
    font-weight: 600;
  }
  .stats-row .muted {
    color: var(--muted-foreground);
  }
  .stats-row .mono {
    font-family: Consolas, monospace;
    font-variant-numeric: tabular-nums;
  }
  .dot-label {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--muted-foreground);
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 2px;
    display: inline-block;
  }
  .seg-bar {
    height: 6px;
    border-radius: 9999px;
    background: var(--muted);
    overflow: hidden;
    display: flex;
    gap: 1px;
  }
  .seg-bar.thin {
    height: 5px;
  }
  .seg-bar span {
    display: block;
    height: 100%;
  }
  .stats-divider {
    height: 1px;
    background: var(--border);
    margin: 2px 0;
  }
  .spark-card {
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-low);
    display: grid;
    gap: 6px;
  }
  .spark-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 10px;
    color: var(--muted-foreground);
  }
  .spark-svg {
    width: 100%;
    height: 52px;
    display: block;
  }
  .spark-avg {
    stroke: var(--border);
    stroke-width: 1;
    stroke-dasharray: 3 3;
  }
  .spark-area {
    fill: rgba(59, 130, 246, 0.14);
  }
  .spark-line {
    fill: none;
    stroke: #2563eb;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .spark-dot {
    fill: #2563eb;
    stroke: var(--card);
    stroke-width: 1.5;
  }
  .spark-empty {
    padding: 12px 0;
    text-align: center;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .more-stats-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--foreground);
    padding: 2px 0;
    justify-self: start;
  }
  .more-stats-btn :global(.rot-90) {
    transform: rotate(90deg);
  }
  .composer-send {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 14px;
    border-radius: 9999px;
    background: var(--primary);
    color: var(--primary-foreground);
    font-size: 12px;
    font-weight: 600;
    flex-shrink: 0;
    transition: opacity var(--motion-duration-fast) var(--motion-ease), transform var(--motion-duration-fast) var(--motion-ease);
  }
  .composer-send:active:not(:disabled) {
    transform: scale(0.96);
  }

  .briefing-report {
    width: 100%;
    max-width: 760px;
    margin: 0 auto;
    display: grid;
    gap: 14px;
  }
  .digest-workspace.has-reader .briefing-report,
  .digest-workspace.has-reader .digest-top-bar,
  .digest-workspace.has-reader .digest-history-strip,
  .digest-workspace.has-reader .digest-error-bar,
  .digest-workspace.has-reader .briefing-raw-bar,
  .digest-workspace.has-reader .briefing-generating {
    max-width: none;
    margin-left: 0;
    margin-right: 0;
  }
  .digest-workspace:not(.has-reader) .digest-top-bar,
  .digest-workspace:not(.has-reader) .digest-history-strip,
  .digest-workspace:not(.has-reader) .digest-error-bar,
  .digest-workspace:not(.has-reader) .briefing-raw-bar,
  .digest-workspace:not(.has-reader) .briefing-generating {
    width: 100%;
    max-width: 960px;
    margin-left: auto;
    margin-right: auto;
  }
  .briefing-hero {
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--border);
    display: grid;
    gap: 8px;
  }
  .briefing-hero-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .briefing-meta-line {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .briefing-badge {
    display: inline-flex;
    align-items: center;
    padding: 2px 10px;
    border-radius: 999px;
    background: rgba(69, 185, 137, 0.14);
    color: var(--translation-color, #45b989);
    font-size: 11px;
    font-weight: 600;
  }
  .briefing-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .briefing-date {
    font-size: 11px;
    color: var(--muted-foreground);
    margin-right: 4px;
  }
  .briefing-act-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 9px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--card);
    color: var(--foreground);
    font-size: 11px;
  }
  .briefing-act-btn:hover {
    border-color: var(--translation-color, #45b989);
    color: var(--translation-color, #45b989);
  }
  .briefing-title {
    margin: 0;
    font-size: 19px;
    font-weight: 700;
    line-height: 1.35;
    letter-spacing: -0.015em;
    color: var(--foreground);
  }
  .briefing-overview {
    margin: 0;
    font-size: 13.5px;
    line-height: 1.65;
    color: var(--muted-foreground);
  }
  .briefing-highlights {
    padding: 9px 14px;
    border-radius: 8px;
    background: var(--surface-low);
    border: 1px solid var(--border);
  }
  .briefing-sec-label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    list-style: none;
    cursor: pointer;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--foreground);
    user-select: none;
  }
  .briefing-sec-label::-webkit-details-marker {
    display: none;
  }
  .briefing-highlights :global(.hl-chevron) {
    color: var(--muted-foreground);
    transition: transform 0.16s ease;
  }
  .briefing-highlights[open] :global(.hl-chevron) {
    transform: rotate(90deg);
  }
  .briefing-highlights ul {
    margin: 8px 0 2px;
    padding-left: 18px;
    display: grid;
    gap: 5px;
    font-size: 13px;
    line-height: 1.6;
    color: var(--prose);
  }
  .briefing-list {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--border);
  }
  .briefing-row {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr);
    gap: 12px;
    padding: 14px 8px;
    border-bottom: 1px solid var(--border);
    transition: background-color 0.14s ease;
  }
  .briefing-row:hover {
    background: var(--surface-low);
  }
  .briefing-row.is-selected {
    background: var(--surface-low);
    box-shadow: inset 3px 0 0 var(--translation-color, #45b989);
  }
  .briefing-title-btn {
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .briefing-title-btn:hover {
    color: var(--translation-color, #45b989);
  }
  .briefing-ext-out {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--muted-foreground);
    font-size: 11px;
  }
  .briefing-ext-out:hover {
    color: var(--foreground);
    text-decoration: underline;
  }
  .briefing-row-idx {
    padding-top: 3px;
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--translation-color, #45b989);
  }
  .briefing-row-body {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  .briefing-row-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }
  .briefing-row-head h4 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    line-height: 1.45;
    color: var(--foreground);
  }
  .briefing-row-head h4 a {
    color: inherit;
    text-decoration: none;
  }
  .briefing-row-head h4 a:hover {
    color: var(--translation-color, #45b989);
    text-decoration: underline;
  }
  .briefing-row-summary {
    margin: 0;
    font-size: 13.5px;
    line-height: 1.65;
    color: var(--prose);
  }
  .briefing-consensus {
    flex-shrink: 0;
    font-size: 11px;
    padding: 1px 7px;
    border-radius: 999px;
    background: rgba(69, 185, 137, 0.16);
    color: var(--translation-color, #45b989);
    border: 1px solid rgba(69, 185, 137, 0.35);
    font-weight: 500;
  }
  .briefing-row-meta {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 11.5px;
    color: var(--muted-foreground);
  }
  .briefing-row-meta .briefing-ext {
    margin-left: 0;
  }
  .briefing-sections {
    display: grid;
    gap: 14px;
  }
  .briefing-board {
    display: grid;
    gap: 8px;
  }
  .briefing-board-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 2px;
  }
  .briefing-board-head h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--foreground);
  }
  .briefing-board-head span {
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .briefing-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 10px;
  }
  .briefing-card {
    padding: 12px 14px;
    border-radius: 11px;
    background: var(--surface-low);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 8px;
    transition: border-color 0.16s ease;
  }
  .briefing-card:hover {
    border-color: rgba(69, 185, 137, 0.5);
  }
  .briefing-card-top {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .briefing-idx {
    flex-shrink: 0;
    padding: 1px 6px;
    border-radius: 5px;
    background: rgba(69, 185, 137, 0.14);
    color: var(--translation-color, #45b989);
    font-size: 10.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    margin-top: 2px;
  }
  .briefing-card-top h4 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.45;
    color: var(--foreground);
  }
  .briefing-card-top h4 a {
    color: inherit;
    text-decoration: none;
  }
  .briefing-card-top h4 a:hover {
    color: var(--translation-color, #45b989);
    text-decoration: underline;
  }
  .briefing-card-summary {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.55;
    color: var(--muted-foreground);
    flex: 1;
  }
  .briefing-card-foot {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding-top: 6px;
    border-top: 1px solid rgba(255, 255, 255, 0.05);
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .briefing-src {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .briefing-tag {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--card);
    border: 1px solid var(--border);
    color: var(--translation-color, #45b989);
    font-size: 10.5px;
  }
  .briefing-ext {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--translation-color, #45b989);
    font-size: 11px;
    font-weight: 500;
  }
  .briefing-ext:hover {
    text-decoration: underline;
  }
  .briefing-generating {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-radius: 10px;
    background: var(--surface-low);
    border: 1px solid var(--border);
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
  .briefing-raw-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
    font-size: 12px;
    color: var(--muted-foreground);
  }

  .digest-nav-btn {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 11px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: rgba(69, 185, 137, 0.08);
    text-align: left;
    color: var(--foreground);
    transition: background-color 0.16s ease, border-color 0.16s ease;
  }
  .digest-nav-btn:hover {
    border-color: rgba(69, 185, 137, 0.5);
    background: rgba(69, 185, 137, 0.13);
  }
  .digest-nav-btn.active {
    border-color: var(--translation-color, #45b989);
    background: rgba(69, 185, 137, 0.16);
  }
  .digest-nav-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .digest-nav-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--translation-color, #45b989);
  }
  .digest-status-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: var(--muted-foreground);
    opacity: 0.45;
  }
  .digest-status-dot.enabled {
    background: var(--translation-color, #45b989);
    opacity: 1;
  }
  .digest-status-dot.running {
    background: #f59e0b;
    opacity: 1;
    box-shadow: 0 0 0 3px rgba(245, 158, 11, 0.25);
  }
  .digest-nav-sub {
    font-size: 11px;
    color: var(--muted-foreground);
    padding-left: 20px;
  }
  .digest-top-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }
  .digest-top-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    font-weight: 600;
    color: var(--translation-color, #45b989);
    white-space: nowrap;
  }
  .briefing-inner-tabs {
    border-bottom: 1px solid var(--border);
    padding-bottom: 2px;
  }
  .digest-folder-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1 1 auto;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .digest-folder-tabs::-webkit-scrollbar {
    display: none;
  }
  .digest-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px 8px;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--muted-foreground);
    white-space: nowrap;
    border-radius: 6px;
    transition: color 0.15s ease, background-color 0.15s ease;
  }
  .digest-tab-count {
    font-size: 11px;
    font-weight: 500;
    color: var(--muted-foreground);
  }
  .digest-tab.active .digest-tab-count {
    color: var(--foreground);
  }
  .digest-tab:hover {
    color: var(--foreground);
    background: var(--accent);
  }
  .digest-tab.active {
    color: var(--foreground);
    font-weight: 600;
  }
  .digest-tab.active::after {
    content: "";
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 0;
    height: 2px;
    border-radius: 2px;
    background: var(--translation-color, #45b989);
  }
  .digest-toolbar-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .digest-interval-tabs {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--surface-low);
  }
  .digest-int-btn {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    font-size: 11.5px;
    color: var(--muted-foreground);
    white-space: nowrap;
  }
  .digest-int-btn:hover {
    color: var(--foreground);
  }
  .digest-int-btn.active {
    background: rgba(69, 185, 137, 0.16);
    color: var(--translation-color, #45b989);
    font-weight: 600;
  }
  .digest-meta-time {
    font-size: 11.5px;
    color: var(--muted-foreground);
    white-space: nowrap;
  }
  .digest-switch {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--card);
    font-size: 12px;
    color: var(--foreground);
    cursor: pointer;
  }
  .digest-switch input {
    accent-color: var(--translation-color, #45b989);
    cursor: pointer;
  }
  .digest-run-btn {
    height: 32px;
    border-color: rgba(69, 185, 137, 0.45);
    color: var(--translation-color, #45b989);
  }
  .digest-run-btn:hover:not(:disabled) {
    background: rgba(69, 185, 137, 0.14);
  }
  .digest-error-bar {
    padding: 8px 12px;
    border-radius: 8px;
    border: 1px solid rgba(255, 180, 171, 0.4);
    background: rgba(255, 180, 171, 0.08);
    color: var(--destructive);
    font-size: 12px;
  }
  .digest-history-strip {
    display: flex;
    align-items: center;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 2px;
    scrollbar-width: none;
  }
  .digest-history-strip::-webkit-scrollbar {
    display: none;
  }
  .digest-pill {
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--card);
    flex-shrink: 0;
  }
  .digest-pill.active {
    border-color: var(--translation-color, #45b989);
    background: rgba(69, 185, 137, 0.12);
  }
  .digest-pill-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    font-size: 11.5px;
    color: var(--foreground);
  }
  .digest-pill-btn small {
    color: var(--muted-foreground);
    font-size: 10.5px;
  }
  .digest-pill-del {
    padding: 2px 8px 2px 2px;
    font-size: 13px;
    color: var(--muted-foreground);
  }
  .digest-pill-del:hover {
    color: var(--destructive);
  }

  .l30d-nav-btn {
    background: rgba(59, 130, 246, 0.08);
  }
  .l30d-nav-btn:hover {
    border-color: rgba(59, 130, 246, 0.5);
    background: rgba(59, 130, 246, 0.14);
  }
  .l30d-nav-btn.active {
    border-color: #60a5fa;
    background: rgba(59, 130, 246, 0.18);
  }
  .l30d-nav-title {
    color: #60a5fa;
  }
  .l30d-days-pill {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(96, 165, 250, 0.18);
    color: #93c5fd;
  }
  .l30d-container {
    display: flex;
    flex-direction: column;
    gap: 14px;
    height: 100%;
    overflow: hidden;
  }
  .l30d-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }
  .l30d-title {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 18px;
  }
  .l30d-sub {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
  .l30d-controls {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--card);
  }
  .l30d-search-row {
    display: flex;
    gap: 8px;
  }
  .l30d-input {
    flex: 1;
    min-width: 0;
    padding: 8px 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--background);
    color: var(--foreground);
    font-size: 13px;
  }
  .l30d-run-btn,
  .l30d-summarize-btn {
    white-space: nowrap;
  }
  .l30d-filter-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }
  .l30d-days-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .l30d-filter-label {
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .l30d-day-btn {
    padding: 4px 10px;
    font-size: 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--background);
    color: var(--foreground);
    cursor: pointer;
  }
  .l30d-day-btn.active {
    border-color: #60a5fa;
    background: rgba(59, 130, 246, 0.16);
    color: #93c5fd;
  }
  .l30d-custom-days {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--muted-foreground);
    margin-left: 4px;
  }
  .l30d-custom-days input {
    width: 52px;
    padding: 3px 6px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--background);
    color: var(--foreground);
    font-size: 12px;
  }
  .l30d-error {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid rgba(239, 68, 68, 0.4);
    background: rgba(239, 68, 68, 0.1);
    color: #fca5a5;
    font-size: 12.5px;
  }
  .l30d-results {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .l30d-meta-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .l30d-lang-tip {
    color: #fbbf24;
  }
  .l30d-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .l30d-card {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--card);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .l30d-card-top {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: var(--muted-foreground);
  }
  .l30d-source-badge {
    padding: 1px 6px;
    border-radius: 4px;
    background: rgba(96, 165, 250, 0.16);
    color: #93c5fd;
    font-weight: 600;
    text-transform: uppercase;
  }
  .l30d-star-btn {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 3px;
    border: none;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
    border-radius: 4px;
  }
  .l30d-star-btn:hover {
    color: var(--foreground);
  }
  .l30d-star-btn.starred {
    color: #f59e0b;
  }
  .l30d-item-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
    color: var(--foreground);
    font-size: 13.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .l30d-item-title:hover {
    color: #60a5fa;
  }
  .l30d-item-title.static {
    cursor: default;
  }
  .l30d-snippet {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--muted-foreground);
  }
  .l30d-empty {
    padding: 28px 16px;
    text-align: center;
    font-size: 13px;
    color: var(--muted-foreground);
    border: 1px dashed var(--border);
    border-radius: var(--radius-md);
  }

  @media (max-width: 780px) {
    .ai-page {
      grid-template-columns: 1fr;
    }
    .ai-sidebar {
      display: none;
    }
    .ai-container {
      padding: 16px;
    }
  }
</style>
